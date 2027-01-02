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
            (_pendingZoomFactor - 1.0).abs() > 1e-4 ||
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
    final hasZoom = (_pendingZoomFactor - 1.0).abs() > 1e-4;
    if (!_hasPendingPan && !hasZoom) return;
    final doPan = _hasPendingPan;
    final panDx = _pendingPanDx;
    final panDy = _pendingPanDy;
    final zoomFactor = _pendingZoomFactor;
    final pos = _pendingScrollPos;
    _hasPendingPan = false;
    _pendingPanDx = 0.0;
    _pendingPanDy = 0.0;
    _pendingZoomFactor = 1.0;
    if (_disposed || !inEditor || activeIsTextDoc) return;

    var panChanged = false;
    var zoomChanged = false;
    if (doPan && (panDx != 0.0 || panDy != 0.0)) {
      if (_ffi.scroll(dx: panDx, dy: panDy, ctrl: false, x: pos.dx, y: pos.dy)) {
        panChanged = true;
      }
    }
    if (hasZoom) {
      if (_ffi.scrollZoomFactor(factor: zoomFactor, x: pos.dx, y: pos.dy)) {
        zoomChanged = true;
      }
      _pendingZoomWatch ??= Stopwatch()..start();
      _pendingZoomWatch!.reset();
      _pendingZoomWatch!.start();
    }
    if (panChanged || zoomChanged) {
      _armPdfWatch();
      _applyHud(_ffi.getHud());
      _updateGpuPreviewTransform();
      canvasNotifier.emit();
      if (zoomChanged) {
        // GPU preview handles 60-144 FPS scaling immediately; settle crisp CPU render after wheel bursts.
        _zoomSettleTimer?.cancel();
        _zoomSettleTimer = Timer(const Duration(milliseconds: 165), () {
          if (_disposed || !inEditor || activeIsTextDoc) return;
          requestCanvasRender();
        });
      }
      if (panChanged && !zoomChanged) {
        requestCanvasRender();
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
      final isZoomSettling = _zoomSettleTimer?.isActive ?? false;
      if (_ffi.pollPdf()) {
        _armPdfWatch();
        if (!isZoomSettling) {
          requestCanvasRender();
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
    final clamped = dpr.clamp(1.0, 3.0);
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

    // Coalesce intermediate frames during 220ms drawer/window animations so slides stay 60-144 FPS
    _resizeDebounceTimer?.cancel();
    _resizeDebounceTimer = Timer(const Duration(milliseconds: 36), () {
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
    if (_disposed || _rendering || liveStroke != null) return;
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
