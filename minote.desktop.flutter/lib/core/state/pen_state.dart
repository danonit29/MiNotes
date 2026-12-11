part of 'app_state.dart';

class LivePreviewStroke {
  final ui.Path path = ui.Path();
  final Color color;
  final double width;
  final bool isHighlighter;
  Offset? _lastPoint;
  int pointCount = 0;
  Float32List? modeledPoints;
  ui.Vertices? cachedVertices;
  int? committedAtGen;

  LivePreviewStroke({
    required Offset start,
    required this.color,
    required this.width,
    required this.isHighlighter,
  }) {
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

  void dispose() {
    cachedVertices?.dispose();
    cachedVertices = null;
  }

  /// Appends a stylus point incrementally with sub-pixel jitter filtering and midpoint Bezier fallback.
  bool addPoint(Offset p) {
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
    if (hoverCursorPos != null) {
      hoverCursorPos = null;
      _scheduleOverlayEmit();
    }
  }

  void handlePointer(int kindCode, PointerEvent event) {
    final pRange = (event.pressureMax - event.pressureMin).abs();
    final normPressure = event.kind == PointerDeviceKind.mouse
        ? 0.68
        : (pRange > 1e-4 ? ((event.pressure - event.pressureMin) / pRange).clamp(0.05, 1.0) : 0.7);
    final tiltX = math.sin(event.tilt) * math.cos(event.orientation);
    final tiltY = math.sin(event.tilt) * math.sin(event.orientation);
    final isPen = event.kind == PointerDeviceKind.stylus ||
        event.kind == PointerDeviceKind.invertedStylus;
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
        ? 12.0
        : (strokeWidthPt * (zoomPercent / 100.0) * 0.65).clamp(3.0, 26.0);

    if (kindCode == 3) {
      livePenHover = isPen;
      livePenTiltX = tiltX;
      livePenTiltY = tiltY;
      _scheduleOverlayEmit();
      return;
    }

    if (kindCode == 0) {
      if (_activePointerId != null && _activePointerId != event.pointer) {
        // Force-close previous unclosed stroke so multi-pointer / missed-up never bridges strokes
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
      final barrelOverridesInk = barrel && barrelAction != 'none';
      if (_isInkTool(activeTool) && !eraser && !barrelOverridesInk) {
        liveStroke = LivePreviewStroke(
          start: event.localPosition,
          color: kInkPalette[activeColorIndex],
          width: strokeWidthPt * (zoomPercent / 100.0) * (activeTool == 'highlighter' ? 4.2 : 1.0),
          isHighlighter: activeTool == 'highlighter',
        );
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
      if (liveStroke != null) {
        final moved = liveStroke!.addPoint(event.localPosition);
        if (!moved && !isPen && (normPressure - prevP).abs() < 0.01) {
          return;
        }
        _scheduleOverlayEmit();
      }
    } else if (kindCode == 2) {
      if (_activePointerId != null && _activePointerId != event.pointer) {
        return;
      }
      _activePointerId = null;
      // Keep finished stroke in GPU overlay until the decoded canvasImage includes it.
      if (liveStroke != null) {
        pendingCommittedStrokes.add(liveStroke!);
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
      liveStroke!.updateFromModeled(_ffi.getLiveStrokePoints());
      _scheduleOverlayEmit();
    }

    if (kindCode == 2) {
      _applyHud(_ffi.getHud());
      requestCanvasRender();
      final pageToRefresh = currentPage;
      _thumbSingleTimer?.cancel();
      _thumbSingleTimer = Timer(const Duration(milliseconds: 1500), () {
        if (!_disposed && inEditor && !activeIsTextDoc && liveStroke == null) {
          _refreshPageThumb(pageToRefresh);
        }
      });
    } else if (dirty && liveStroke == null) {
      requestCanvasRender();
    }
  }

  void handleScroll(double dx, double dy, bool ctrl, Offset pos) {
    if (_ffi.scroll(dx: dx, dy: dy, ctrl: ctrl, x: pos.dx, y: pos.dy)) {
      _applyHud(_ffi.getHud());
      requestCanvasRender();
    }
  }

  bool _isInkTool(String t) =>
      t == 'fountain' ||
      t == 'ballpoint' ||
      t == 'pencil' ||
      t == 'brush' ||
      t == 'highlighter';

  void ensureHwPenAttached() {
    if (_hwndAttached || !Platform.isWindows) return;
    final hwnd = Win32WindowControls.activeHwnd();
    if (hwnd != 0) {
      _ffi.attachHwnd(hwnd);
      _hwndAttached = true;
    }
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
