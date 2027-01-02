part of 'app_state.dart';

extension MiNoteRenderSync on MiNoteController {
  void _armPdfWatch([Duration duration = const Duration(milliseconds: 1600)]) {
    final target = DateTime.now().add(duration);
    if (target.isAfter(_pdfWatchUntil)) {
      _pdfWatchUntil = target;
    }
    _syncVsyncTicker();
  }

  void _syncVsyncTicker() {
    final ticker = _vsyncTicker;
    if (ticker == null || _disposed) return;
    final hasWork = _windowFocused &&
        (_activeAsyncRenderGen > 0 ||
            _rendering ||
            _hasPendingPan ||
            _pendingZoomSteps != 0 ||
            (_pendingZoomFactor - 1.0).abs() > 0.002 ||
            DateTime.now().isBefore(_pdfWatchUntil));
    if (hasWork) {
      if (!ticker.isActive) {
        ticker.start();
      }
    } else if (ticker.isActive) {
      ticker.stop();
    }
  }

  void _flushPendingScroll() {
    final hasContinuousZoom = (_pendingZoomFactor - 1.0).abs() > 0.002;
    if (!_hasPendingPan && _pendingZoomSteps == 0 && !hasContinuousZoom) return;
    final doPan = _hasPendingPan;
    final panDx = _pendingPanDx;
    final panDy = _pendingPanDy;
    final zoomSteps = _pendingZoomSteps;
    final zoomFactor = _pendingZoomFactor;
    final pos = _pendingScrollPos;
    _hasPendingPan = false;
    _pendingPanDx = 0.0;
    _pendingPanDy = 0.0;
    _pendingZoomSteps = 0;
    _pendingZoomFactor = 1.0;
    if (_disposed || !inEditor || activeIsTextDoc) return;

    var anyChanged = false;
    if (doPan && (panDx != 0.0 || panDy != 0.0)) {
      if (_ffi.scroll(dx: panDx, dy: panDy, ctrl: false, x: pos.dx, y: pos.dy)) {
        anyChanged = true;
      }
    }
    if (hasContinuousZoom) {
      if (_ffi.zoomAt(factor: zoomFactor, x: pos.dx, y: pos.dy)) {
        anyChanged = true;
      }
      _pendingZoomWatch ??= Stopwatch()..start();
      _pendingZoomWatch!.reset();
      _pendingZoomWatch!.start();
    } else if (zoomSteps != 0) {
      final dy = zoomSteps > 0 ? -120.0 : 120.0;
      final steps = zoomSteps.abs().clamp(1, 8);
      for (var i = 0; i < steps; i++) {
        if (_ffi.scroll(dx: 0.0, dy: dy, ctrl: true, x: pos.dx, y: pos.dy)) {
          anyChanged = true;
        }
      }
      _pendingZoomWatch ??= Stopwatch()..start();
      _pendingZoomWatch!.reset();
      _pendingZoomWatch!.start();
    }
    if (anyChanged) {
      _armPdfWatch();
      final nowMs = DateTime.now().millisecondsSinceEpoch;
      if (!_touchGestureActive || (nowMs - _lastHudScrollSyncMs) >= 120) {
        _lastHudScrollSyncMs = nowMs;
        _applyHud(_ffi.getHud());
      }
      _updateGpuPreviewTransform();
      canvasNotifier.emit();
      if (!_touchGestureActive) {
        requestCanvasRender();
      } else if (!_touchPinchActive) {
        final ovX = gpuPreviewOverscanX > 0.0 ? gpuPreviewOverscanX : 96.0;
        final ovY = gpuPreviewOverscanY > 0.0 ? gpuPreviewOverscanY : 200.0;
        if (gpuPreviewDx.abs() >= ovX * 0.45 ||
            gpuPreviewDy.abs() >= ovY * 0.45) {
          if (_activeAsyncRenderGen == 0) {
            requestCanvasRender();
          }
        }
      }
    }
  }

  void _updateGpuPreviewTransform() {
    final anchor = _snapAnchor;
    if (canvasImage == null ||
        anchor == null ||
        !inEditor ||
        activeIsTextDoc ||
        anchor.scale <= 1e-4) {
      gpuPreviewDx = 0.0;
      gpuPreviewDy = 0.0;
      gpuPreviewScale = 1.0;
      return;
    }
    final nowXform = _ffi.getPageScreenXform(anchor.pageIndex);
    if (nowXform == null) {
      gpuPreviewDx = 0.0;
      gpuPreviewDy = 0.0;
      gpuPreviewScale = 1.0;
      return;
    }
    final ratio = nowXform.scale / anchor.scale;
    gpuPreviewScale = ratio;
    gpuPreviewDx = nowXform.originX - anchor.originX * ratio;
    gpuPreviewDy = nowXform.originY - anchor.originY * ratio;
  }

  void _onVsyncTick(Duration _) {
    if (_disposed || !_windowFocused) {
      _syncVsyncTicker();
      return;
    }
    _flushPendingScroll();
    if (activeDocId != null && !activeIsTextDoc && liveStroke == null) {
      if (_ffi.pollPdf()) {
        _armPdfWatch();
        requestCanvasRender();
        if (inEditor) {
          _scheduleThumbnails(immediate: false, forceRefresh: true);
        }
      }
      _pollAsyncRenderedFrame();
    } else if (activeDocId == null && _ffi.pollPdf()) {
      _armPdfWatch(const Duration(seconds: 3));
      _applySnapshot(_ffi.dispatch({'cmd': 'get_state'}));
      libraryNotifier.emit();
    }
    _syncVsyncTicker();
  }

  void setDpiScale(double dpr) {
    if (_disposed || !inEditor || activeIsTextDoc) return;
    // Cap raster DPR at 2.0 on Android to balance crispness with mobile RAM/battery.
    final clamped = dpr.clamp(1.0, 2.0);
    if ((_lastDpiScale - clamped).abs() < 0.01) return;
    _lastDpiScale = clamped;
    _ffi.dispatch({'cmd': 'set_dpi_scale', 'dpi_scale': clamped});
    requestCanvasRender();
  }

  void resizeCanvas(double w, double h) {
    if (_disposed || !inEditor || activeIsTextDoc) return;
    if ((_lastCanvasW - w).abs() < 0.5 && (_lastCanvasH - h).abs() < 0.5) return;

    final firstMeasure = _lastCanvasW <= 0.0;
    _lastCanvasW = w;
    _lastCanvasH = h;

    if (firstMeasure) {
      if (_ffi.resizeCanvas(w, h)) {
        _applyHud(_ffi.getHud());
        requestCanvasRender();
      }
      return;
    }

    // Coalesce intermediate frames during 190-220ms focus/window transitions.
    _resizeDebounceTimer?.cancel();
    _resizeDebounceTimer = Timer(const Duration(milliseconds: 120), () {
      if (_disposed || !inEditor || activeIsTextDoc) return;
      if (_ffi.resizeCanvas(_lastCanvasW, _lastCanvasH)) {
        _applyHud(_ffi.getHud());
        requestCanvasRender();
      }
    });
  }

  void _scheduleOverlayEmit() {
    overlayVersion++;
    if (_overlayScheduled || _disposed) return;
    _overlayScheduled = true;
    SchedulerBinding.instance.scheduleFrameCallback((_) {
      _overlayScheduled = false;
      if (_disposed) return;
      if (_overlayNeedsLivePoints && liveStroke != null) {
        _overlayNeedsLivePoints = false;
        liveStroke!.updateFromModeled(_ffi.getLiveStrokePoints());
      } else {
        _overlayNeedsLivePoints = false;
      }
      overlayNotifier.emit();
    });
  }

  void requestCanvasRender() {
    if (_disposed) return;
    final gen = _ffi.requestRenderAsync();
    if (gen > 0) {
      _activeAsyncRenderGen = gen;
      if (editingText != null && _latestHudEditRect != null) {
        _pendingEditRects[gen] = _latestHudEditRect!;
      }
      if (pendingCommittedStrokes.isNotEmpty) {
        for (final s in pendingCommittedStrokes) {
          s.committedAtGen ??= gen;
        }
      }
    }
    _syncVsyncTicker();
    _pollAsyncRenderedFrame();
    SchedulerBinding.instance.scheduleFrameCallback((_) {
      if (!_disposed) {
        _pollAsyncRenderedFrame();
      }
    });
  }

  void _pollAsyncRenderedFrame() {
    if (_disposed || _rendering || liveStroke != null || _touchPinchActive) {
      return;
    }
    final buf = _ffi.pollRenderedFrame();
    if (buf == null) return;
    _rendering = true;
    ui.decodeImageFromPixels(
      buf.rgba,
      buf.width,
      buf.height,
      ui.PixelFormat.rgba8888,
      (img) {
        if (_disposed) {
          img.dispose();
          return;
        }
        final old = canvasImage;
        canvasImage = img;
        _snapAnchor = buf.anchor;
        gpuPreviewOverscanX = buf.anchor?.overscanX ?? 0.0;
        gpuPreviewOverscanY = buf.anchor?.overscanY ?? 0.0;
        old?.dispose();
        _rendering = false;
        _updateGpuPreviewTransform();
        final syncedEditRect = _pendingEditRects.remove(buf.generation);
        _pendingEditRects.removeWhere((k, _) => k < buf.generation);
        if (editingText != null && syncedEditRect != null) {
          editingText = editingText!.copyWith(screenRect: syncedEditRect);
          textEditorNotifier.emit();
        }
        if (buf.generation >= _activeAsyncRenderGen) {
          _activeAsyncRenderGen = 0;
        }
        if (_pendingZoomWatch != null) {
          metrics.recordZoomSettle(_pendingZoomWatch!.elapsedMicroseconds / 1000.0);
          _pendingZoomWatch = null;
        }
        if (pendingCommittedStrokes.isNotEmpty) {
          final before = pendingCommittedStrokes.length;
          pendingCommittedStrokes.removeWhere((s) {
            final done = s.committedAtGen != null && s.committedAtGen! <= buf.generation;
            if (done) {
              s.dispose();
            }
            return done;
          });
          if (pendingCommittedStrokes.length != before) {
            overlayVersion++;
            overlayNotifier.emit();
          }
        }
        canvasNotifier.emit();
        _pollAsyncRenderedFrame();
        _syncVsyncTicker();
      },
    );
  }
}
