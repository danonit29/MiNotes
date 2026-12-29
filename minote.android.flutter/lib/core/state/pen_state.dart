part of 'app_state.dart';

class LivePreviewStroke {
  final ui.Path path = ui.Path();
  final Color color;
  final double width;
  final bool isHighlighter;
  final Offset startPoint;
  Offset? _lastPoint;
  int pointCount = 0;
  Float32List? modeledPoints;
  ui.Vertices? cachedVertices;
  int? committedAtGen;
  bool isStraightLocked = false;
  bool isShapeLocked = false;
  String? snappedLabel;
  int? snappedAtMs;

  LivePreviewStroke({
    required Offset start,
    required this.color,
    required this.width,
    required this.isHighlighter,
  }) : startPoint = start {
    path.moveTo(start.dx, start.dy);
    path.lineTo(start.dx + 0.1, start.dy + 0.1);
    _lastPoint = start;
    pointCount = 1;
  }

  void updateFromModeled(Float32List? pts) {
    modeledPoints = pts;
    cachedVertices?.dispose();
    cachedVertices = null;
    if (pts != null && pts.length >= 3) {
      pointCount = pts.length ~/ 3;
    }
  }

  void snapLineTo(Offset end) {
    isStraightLocked = true;
    path.reset();
    path.moveTo(startPoint.dx, startPoint.dy);
    path.lineTo(end.dx, end.dy);
    _lastPoint = end;
    cachedVertices?.dispose();
    cachedVertices = null;
    const steps = 8;
    final buf = Float32List((steps + 1) * 3);
    for (var i = 0; i <= steps; i++) {
      final t = i / steps;
      buf[i * 3] = startPoint.dx + (end.dx - startPoint.dx) * t;
      buf[i * 3 + 1] = startPoint.dy + (end.dy - startPoint.dy) * t;
      buf[i * 3 + 2] = width;
    }
    modeledPoints = buf;
    pointCount = steps + 1;
  }

  void dispose() {
    cachedVertices?.dispose();
    cachedVertices = null;
  }

  /// Appends a stylus point incrementally with sub-pixel jitter filtering and midpoint Bezier fallback.
  bool addPoint(Offset p) {
    if (isShapeLocked) {
      return false;
    }
    if (isStraightLocked) {
      snapLineTo(p);
      return true;
    }
    final prev = _lastPoint;
    if (prev == null) {
      path.moveTo(p.dx, p.dy);
      _lastPoint = p;
      pointCount = 1;
      return true;
    }
    final dx = p.dx - prev.dx;
    final dy = p.dy - prev.dy;
    if (dx * dx + dy * dy < 0.25) {
      return false;
    }
    final midX = (prev.dx + p.dx) * 0.5;
    final midY = (prev.dy + p.dy) * 0.5;
    path.quadraticBezierTo(prev.dx, prev.dy, midX, midY);
    _lastPoint = p;
    pointCount++;
    return true;
  }
}

extension MiNotePenHandlers on MiNoteController {
  void clearHoverCursor() {
    livePenHover = false;
    _lastStylusHoverAtMs = 0;
    if (hoverCursorPos != null) {
      hoverCursorPos = null;
      _scheduleOverlayEmit();
    }
  }

  void _armSnapPulseRefresh() {
    _snapPulseTimer?.cancel();
    _snapPulseTimer = Timer(const Duration(milliseconds: 240), () {
      if (!_disposed) {
        _scheduleOverlayEmit();
      }
    });
  }

  void _armHoldSnapTimer() {
    _holdSnapTimer?.cancel();
    if (!drawAndHoldEnabled) return;
    _holdSnapTimer = Timer(Duration(milliseconds: drawAndHoldMs.clamp(500, 1000)), () {
      if (_disposed || liveStroke == null || _straightSnapped) return;
      final end = _lastHoldCheckPos;
      if (end == null || _totalTravelPx < 12.0) return;
      final snapRes = _ffi.dispatch({'cmd': 'snap_live_stroke_to_line'});
      final snapLabel = snapRes['live_snap_label'] as String?;
      final pts = _ffi.getLiveStrokePoints();
      if (pts != null && pts.length >= 6) {
        _straightSnapped = true;
        final isLine = snapLabel == null || snapLabel == 'Line';
        liveStroke!.isStraightLocked = isLine;
        liveStroke!.isShapeLocked = !isLine;
        liveStroke!.snappedLabel = snapLabel ?? 'Line';
        liveStroke!.snappedAtMs = DateTime.now().millisecondsSinceEpoch;
        liveStroke!.updateFromModeled(pts);
        _armSnapPulseRefresh();
        _scheduleOverlayEmit();
      } else if (_strokeStartPos != null && (end - _strokeStartPos!).distance >= 12.0) {
        _straightSnapped = true;
        liveStroke!.isStraightLocked = true;
        liveStroke!.snappedLabel = 'Line';
        liveStroke!.snappedAtMs = DateTime.now().millisecondsSinceEpoch;
        liveStroke!.snapLineTo(end);
        _armSnapPulseRefresh();
        _scheduleOverlayEmit();
      }
    });
  }

  void handlePointer(int kindCode, PointerEvent event) {
    if (readOnly) {
      if (kindCode == 3) {
        clearHoverCursor();
        return;
      }
      if (kindCode == 0) {
        _readOnlyPanPos = event.localPosition;
      } else if (kindCode == 1 && _readOnlyPanPos != null && event.buttons != 0) {
        final dx = event.localPosition.dx - _readOnlyPanPos!.dx;
        final dy = event.localPosition.dy - _readOnlyPanPos!.dy;
        _readOnlyPanPos = event.localPosition;
        handleScroll(dx, dy, false, event.localPosition);
      } else if (kindCode == 2) {
        _readOnlyPanPos = null;
      }
      return;
    }

    final pRange = (event.pressureMax - event.pressureMin).abs();
    final normPressure = event.kind == PointerDeviceKind.mouse
        ? 0.68
        : (pRange > 1e-4 ? ((event.pressure - event.pressureMin) / pRange).clamp(0.05, 1.0) : 0.7);
    final tiltX = math.sin(event.tilt) * math.cos(event.orientation);
    final tiltY = math.sin(event.tilt) * math.sin(event.orientation);
    final isPen = event.kind == PointerDeviceKind.stylus ||
        event.kind == PointerDeviceKind.invertedStylus;
    if (isPen) {
      _lastStylusEventAtMs = DateTime.now().millisecondsSinceEpoch;
    }
    final ptrKind = isPen ? 1 : (event.kind == PointerDeviceKind.touch ? 2 : 0);
    final barrel = (event.buttons & kSecondaryStylusButton) != 0;
    final eraser = event.kind == PointerDeviceKind.invertedStylus ||
        activeTool == 'partial_eraser' ||
        activeTool == 'whole_eraser';

    // Update GPU hover/cursor overlay without triggering CPU canvas render
    hoverCursorPos = event.localPosition;
    hoverIsEraser = eraser || (barrel && barrelAction == 'eraser');
    hoverIsLaser = activeTool == 'laser';
    hoverCursorRadius = hoverIsEraser
        ? (eraserRadiusPt * (zoomPercent / 100.0)).clamp(5.0, 48.0)
        : (strokeWidthPt * (zoomPercent / 100.0) * 0.65).clamp(3.0, 26.0);

    if (kindCode == 3) {
      livePenHover = isPen;
      if (isPen) {
        _lastStylusHoverAtMs = DateTime.now().millisecondsSinceEpoch;
      } else {
        _lastStylusHoverAtMs = 0;
      }
      livePenTiltX = tiltX;
      livePenTiltY = tiltY;
      _scheduleOverlayEmit();
      if (activeTool == 'lasso' &&
          _ffi.penInput(
            kindCode: 3,
            x: event.localPosition.dx,
            y: event.localPosition.dy,
            pressure: normPressure,
            tiltX: tiltX,
            tiltY: tiltY,
            hover: true,
            barrel: barrel,
            eraser: eraser,
            pointerKind: ptrKind,
            timestampUs: event.timeStamp.inMicroseconds,
          )) {
        requestCanvasRender();
      }
      return;
    }

    final prevSel = hasSelection;
    final prevTool = activeTool;
    Offset? tapStart;

    if (kindCode == 0) {
      if (_activePointerId != null && _activePointerId != event.pointer) {
        // Force-close previous unclosed stroke so multi-pointer / missed-up never bridges strokes
        _holdSnapTimer?.cancel();
        if (liveStroke != null) {
          pendingCommittedStrokes.add(liveStroke!);
          liveStroke = null;
          _scheduleOverlayEmit();
        }
        _ffi.penInput(
          kindCode: 2,
          x: event.localPosition.dx,
          y: event.localPosition.dy,
          pressure: normPressure,
          tiltX: tiltX,
          tiltY: tiltY,
          hover: false,
          barrel: barrel,
          eraser: eraser,
          pointerKind: ptrKind,
          timestampUs: event.timeStamp.inMicroseconds,
        );
      }
      _activePointerId = event.pointer;
      livePenPressure = normPressure;
      livePenTiltX = tiltX;
      livePenTiltY = tiltY;
      livePenHover = false;
      _strokeStartPos = event.localPosition;
      _lastHoldCheckPos = event.localPosition;
      _totalTravelPx = 0.0;
      final barrelOverridesInk = barrel && barrelAction != 'none';
      _straightSnapped = false;
      if (_isInkTool(activeTool) && !eraser && !barrelOverridesInk) {
        liveStroke = LivePreviewStroke(
          start: event.localPosition,
          color: kInkPalette[activeColorIndex],
          width: strokeWidthPt * (zoomPercent / 100.0) * (activeTool == 'highlighter' ? 4.2 : 1.0),
          isHighlighter: activeTool == 'highlighter',
        );
        _armHoldSnapTimer();
        _scheduleOverlayEmit();
      } else if (activeTool == 'tape' && !eraser && !barrelOverridesInk) {
        liveTapeStart = event.localPosition;
        liveTapeEnd = event.localPosition;
        _scheduleOverlayEmit();
      } else if (hoverIsEraser || hoverIsLaser) {
        _scheduleOverlayEmit();
      }
    } else if (kindCode == 1) {
      if (_activePointerId != event.pointer || event.buttons == 0) {
        return;
      }
      final prevP = livePenPressure;
      livePenPressure = normPressure;
      livePenTiltX = tiltX;
      livePenTiltY = tiltY;
      if (liveTapeStart != null) {
        liveTapeEnd = event.localPosition;
        _scheduleOverlayEmit();
      }
      if (liveStroke != null) {
        if (_lastHoldCheckPos != null) {
          final step = (event.localPosition - _lastHoldCheckPos!).distance;
          _totalTravelPx += step;
          if (!_straightSnapped && step > 9.0) {
            _lastHoldCheckPos = event.localPosition;
            _armHoldSnapTimer();
          } else if (_straightSnapped) {
            _lastHoldCheckPos = event.localPosition;
          }
        }
        if (!_straightSnapped) {
          final moved = liveStroke!.addPoint(event.localPosition);
          if (!moved && !isPen && (normPressure - prevP).abs() < 0.01) {
            return;
          }
        }
        _scheduleOverlayEmit();
      } else if (hoverIsEraser || hoverIsLaser) {
        _scheduleOverlayEmit();
      }
    } else if (kindCode == 2) {
      if (_activePointerId != null && _activePointerId != event.pointer) {
        return;
      }
      final wasSnapped = _straightSnapped;
      tapStart = _strokeStartPos;
      _holdSnapTimer?.cancel();
      _straightSnapped = false;
      _totalTravelPx = 0.0;
      _strokeStartPos = null;
      _lastHoldCheckPos = null;
      _activePointerId = null;
      // Keep finished stroke in GPU overlay until the decoded canvasImage includes it.
      if (liveTapeStart != null) {
        liveTapeStart = null;
        liveTapeEnd = null;
        _scheduleOverlayEmit();
      }
      if (liveStroke != null) {
        if (wasSnapped) {
          final snappedPts = _ffi.getLiveStrokePoints();
          if (snappedPts != null && snappedPts.length >= 6) {
            liveStroke!.updateFromModeled(snappedPts);
          }
        }
        liveStroke!.snappedLabel = null;
        liveStroke!.snappedAtMs = null;
        if (!autoFixShapesOnLift || wasSnapped) {
          pendingCommittedStrokes.add(liveStroke!);
        } else {
          liveStroke!.dispose();
        }
        liveStroke = null;
        _scheduleOverlayEmit();
      }
    }

    final dirty = _ffi.penInput(
      kindCode: kindCode,
      x: event.localPosition.dx,
      y: event.localPosition.dy,
      pressure: normPressure,
      tiltX: tiltX,
      tiltY: tiltY,
      hover: false,
      barrel: barrel,
      eraser: eraser,
      pointerKind: ptrKind,
      timestampUs: event.timeStamp.inMicroseconds,
    );

    if (kindCode == 0 && barrel && barrelAction == 'color_cycle') {
      _applyHud(_ffi.getHud());
    }

    if ((kindCode == 0 || kindCode == 1) && liveStroke != null) {
      _overlayNeedsLivePoints = true;
      _scheduleOverlayEmit();
    }

    if (kindCode == 2) {
      if (activeTool == 'laser') {
        _armPdfWatch(const Duration(seconds: 3));
      }
      _applyHud(_ffi.getHud());
      final isTouchEvent = event.kind == PointerDeviceKind.touch ||
          event.kind == PointerDeviceKind.unknown;
      if (hasSelection && !prevSel && prevTool == 'tape') {
        _toolBeforeAutoSelect = 'tape';
        _ffi.dispatch({'cmd': 'select_tool', 'tool': 'hand'});
        _applyHud(_ffi.getHud());
        AndroidPlatformBridge.hapticSelection();
      } else if (!isTouchEvent &&
          prevTool == 'hand' &&
          tapStart != null &&
          (event.localPosition - tapStart).distance <= 10.0) {
        selectObjectAtScreen(event.localPosition);
      }
      requestCanvasRender();
      final pageToRefresh = currentPage;
      _thumbSingleTimer?.cancel();
      _thumbSingleTimer = Timer(const Duration(milliseconds: 1500), () {
        if (!_disposed && inEditor && !activeIsTextDoc && liveStroke == null) {
          _refreshPageThumb(pageToRefresh);
        }
      });
    } else if (dirty && liveStroke == null) {
      if (activeTool == 'laser') {
        _armPdfWatch(const Duration(seconds: 3));
      }
      if (activeTool == 'hand' && kindCode == 1) {
        _updateGpuPreviewTransform();
        canvasNotifier.emit();
      }
      requestCanvasRender();
    }
  }

  bool get isTouchBlockedByPalmRejection {
    if (!palmRejection) return false;
    final now = DateTime.now().millisecondsSinceEpoch;
    if (livePenHover && _lastStylusHoverAtMs > 0) {
      final hoverAge = now - _lastStylusHoverAtMs;
      if (hoverAge >= 0 && hoverAge < 350) return true;
      // Auto-clear stale hover flag if Android did not deliver ACTION_HOVER_EXIT.
      livePenHover = false;
    }
    final elapsed = now - _lastStylusEventAtMs;
    return _lastStylusEventAtMs > 0 && elapsed >= 0 && elapsed < 300;
  }

  void handleScroll(double dx, double dy, bool ctrl, Offset pos) {
    if (_disposed || !inEditor || activeIsTextDoc) return;
    _pendingScrollPos = pos;
    if (ctrl) {
      if (dy != 0.0) {
        _pendingZoomSteps += dy < 0.0 ? 1 : -1;
      }
    } else {
      _pendingPanDx += dx;
      _pendingPanDy += dy;
      _hasPendingPan = true;
    }
    _syncVsyncTicker();
  }

  void handlePinchZoom(double ratio, Offset focal) {
    if (_disposed || !inEditor || activeIsTextDoc) return;
    if ((ratio - 1.0).abs() <= 0.002) return;
    _pendingScrollPos = focal;
    _pendingZoomFactor = (_pendingZoomFactor * ratio).clamp(0.5, 2.0);
    _syncVsyncTicker();
  }

  void beginTouchGesture({bool isPinch = false}) {
    _touchSettleTimer?.cancel();
    _touchGestureActive = true;
    _touchPinchActive = isPinch;
  }

  void endTouchGesture() {
    final wasPinch = _touchPinchActive;
    _touchPinchActive = false;
    _touchSettleTimer?.cancel();
    if (!wasPinch) {
      _touchGestureActive = false;
      if (!_disposed && inEditor && !activeIsTextDoc) {
        _applyHud(_ffi.getHud());
        requestCanvasRender();
        _syncVsyncTicker();
      }
      return;
    }
    _touchSettleTimer = Timer(const Duration(milliseconds: 36), () {
      if (_disposed) return;
      _touchGestureActive = false;
      if (inEditor && !activeIsTextDoc) {
        _applyHud(_ffi.getHud());
      }
      requestCanvasRender();
      _syncVsyncTicker();
    });
  }

  void toggleTapeAtScreen(Offset pos) {
    if (_disposed || !inEditor || activeIsTextDoc) {
      return;
    }
    _ffi.dispatch({'cmd': 'toggle_tape_at_screen', 'x': pos.dx, 'y': pos.dy});
    _applyHud(_ffi.getHud());
    requestCanvasRender();
  }

  bool selectObjectAtScreen(Offset pos, {bool onlyTapes = false}) {
    if (_disposed || !inEditor || activeIsTextDoc) {
      return false;
    }
    final prevSel = hasSelection;
    final prevTool = activeTool;
    _ffi.dispatch({
      'cmd': 'select_object_at_screen',
      'x': pos.dx,
      'y': pos.dy,
      'only_tapes': onlyTapes,
    });
    _applyHud(_ffi.getHud());
    if (hasSelection && !prevSel) {
      AndroidPlatformBridge.hapticSelection();
      if (prevTool != 'hand' && prevTool != 'lasso') {
        _toolBeforeAutoSelect = prevTool;
        _ffi.dispatch({'cmd': 'select_tool', 'tool': 'hand'});
        _applyHud(_ffi.getHud());
      }
    } else if (!hasSelection && prevSel && _toolBeforeAutoSelect != null) {
      final restore = _toolBeforeAutoSelect!;
      _toolBeforeAutoSelect = null;
      _ffi.dispatch({'cmd': 'select_tool', 'tool': restore});
      _applyHud(_ffi.getHud());
    }
    requestCanvasRender();
    return hasSelection;
  }

  void clearSelectionAndRestoreTool() {
    if (_disposed) return;
    _ffi.dispatch({'cmd': 'clear_selection'});
    final restore = _toolBeforeAutoSelect;
    _toolBeforeAutoSelect = null;
    if (restore != null) {
      _ffi.dispatch({'cmd': 'select_tool', 'tool': restore});
    }
    _applyHud(_ffi.getHud());
    requestCanvasRender();
  }

  bool _isInkTool(String t) =>
      t == 'fountain' ||
      t == 'ballpoint' ||
      t == 'pencil' ||
      t == 'brush' ||
      t == 'highlighter';

  void ensureHwPenAttached() {
    // Hardware pen input on Android comes directly via PointerEvent / MotionEvent.
  }

  void updateCanvasBounds(double x, double y, double w, double h) {
    if ((_boundX - x).abs() < 0.5 &&
        (_boundY - y).abs() < 0.5 &&
        (_boundW - w).abs() < 0.5 &&
        (_boundH - h).abs() < 0.5) {
      return;
    }
    _boundX = x;
    _boundY = y;
    _boundW = w;
    _boundH = h;
    _ffi.setCanvasBounds(x, y, w, h);
  }
}
