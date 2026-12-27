part of '../editor_screen.dart';

class _EditorTextDocumentView extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final TextEditingController textDocCtrl;

  const _EditorTextDocumentView({
    required this.controller,
    required this.tokens,
    required this.textDocCtrl,
  });

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    final kbInset = MediaQuery.viewInsetsOf(context).bottom;
    return Container(
      color: t.appBg,
      padding: EdgeInsets.fromLTRB(16, 16, 16, 16 + kbInset),
      child: Center(
        child: Container(
          constraints: const BoxConstraints(maxWidth: 820),
          padding: const EdgeInsets.all(20),
          decoration: BoxDecoration(
            color: t.surface,
            borderRadius: BorderRadius.circular(14),
            border: Border.all(color: t.border),
          ),
          child: TextField(
            key: ValueKey('text_${c.activeDocId}'),
            controller: textDocCtrl,
            undoController: c.textDocUndoController,
            maxLines: null,
            expands: true,
            style: TextStyle(color: t.textPrimary, fontSize: 15, height: 1.55),
            decoration: InputDecoration(
              border: InputBorder.none,
              hintText: 'Start typing notes (Full Vietnamese IME supported)...',
              hintStyle: TextStyle(color: t.textSecondary),
            ),
            onChanged: c.updateTextDocBody,
          ),
        ),
      ),
    );
  }
}

class _EditorCanvasViewport extends StatefulWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final GlobalKey canvasViewportKey;
  final void Function(double width, double height, double dpr) onMeasure;
  final VoidCallback onDismissFlyouts;
  final bool Function(Offset localPos) onCheckDoubleTap;

  const _EditorCanvasViewport({
    required this.controller,
    required this.tokens,
    required this.canvasViewportKey,
    required this.onMeasure,
    required this.onDismissFlyouts,
    required this.onCheckDoubleTap,
  });

  @override
  State<_EditorCanvasViewport> createState() => _EditorCanvasViewportState();
}

class _EditorCanvasViewportState extends State<_EditorCanvasViewport>
    with SingleTickerProviderStateMixin {
  final Map<int, Offset> _touchPointers = <int, Offset>{};
  final Map<int, Offset> _touchStartPositions = <int, Offset>{};
  VelocityTracker? _panVelocityTracker;
  Ticker? _flingTicker;
  Duration _lastFlingElapsed = Duration.zero;
  Offset _flingVelocity = Offset.zero;
  Offset _flingFocalPos = Offset.zero;
  int? _panPointerId;
  Offset? _lastPanPos;
  Offset? _lastPinchMid;
  double? _lastPinchDist;
  bool _pinchActive = false;
  int _maxTouchCountInSeq = 0;
  int _touchSeqStartMs = 0;
  bool _touchSeqMoved = false;
  Timer? _tapeLongPressTimer;
  int? _tapeLongPressPointer;
  Offset? _tapeLongPressStart;
  bool _tapeLongPressFired = false;

  void _cancelTapeLongPress() {
    _tapeLongPressTimer?.cancel();
    _tapeLongPressTimer = null;
    _tapeLongPressPointer = null;
    _tapeLongPressStart = null;
  }

  void _armTapeLongPress(PointerDownEvent e) {
    _cancelTapeLongPress();
    _tapeLongPressFired = false;
    final c = widget.controller;
    if (c.readOnly || c.activeIsTextDoc || c.activeTool == 'hand' || c.activeTool == 'lasso') {
      return;
    }
    _tapeLongPressPointer = e.pointer;
    _tapeLongPressStart = e.localPosition;
    final targetPos = e.localPosition;
    _tapeLongPressTimer = Timer(const Duration(milliseconds: 350), () {
      if (!mounted || c.readOnly) return;
      _tapeLongPressTimer = null;
      // Only auto-select on long-press when the pointer is truly resting on an existing tape
      // so Draw-and-Hold on strokes is never interrupted!
      final hit = c.selectObjectAtScreen(targetPos, onlyTapes: true);
      if (hit) {
        _tapeLongPressFired = true;
        c.cancelActiveStrokeForGesture();
      }
    });
  }

  void _checkTapeLongPressMove(PointerEvent e) {
    if (_tapeLongPressPointer == e.pointer && _tapeLongPressStart != null) {
      if ((e.localPosition - _tapeLongPressStart!).distance > 10.0) {
        _cancelTapeLongPress();
      }
    }
  }

  @override
  void initState() {
    super.initState();
    _flingTicker = createTicker(_onFlingTick);
  }

  @override
  void dispose() {
    _cancelTapeLongPress();
    _flingTicker?.dispose();
    super.dispose();
  }

  void _stopFling({bool settle = false}) {
    final ticker = _flingTicker;
    if (ticker != null && ticker.isActive) {
      ticker.stop();
      _flingVelocity = Offset.zero;
      if (settle) {
        widget.controller.endTouchGesture();
      }
    }
  }

  void _onFlingTick(Duration elapsed) {
    final dtRaw = (elapsed - _lastFlingElapsed).inMicroseconds / 1e6;
    _lastFlingElapsed = elapsed;
    if (dtRaw <= 0.0) return;
    final dt = dtRaw.clamp(0.001, 0.05);
    final decay = math.exp(-4.6 * dt);
    final vx = _flingVelocity.dx;
    final vy = _flingVelocity.dy;
    final dx = vx * dt;
    final dy = vy * dt;
    _flingVelocity = Offset(vx * decay, vy * decay);
    if (dx.abs() > 0.1 || dy.abs() > 0.1) {
      widget.controller.handleScroll(-dx, -dy, false, _flingFocalPos);
    }
    if (_flingVelocity.distance < 28.0) {
      _stopFling(settle: true);
    }
  }

  void _startFlingIfNeeded(Offset velocity, Offset focal) {
    final speed = velocity.distance;
    if (speed < 95.0) {
      widget.controller.endTouchGesture();
      return;
    }
    // Clamp absurd touch spikes so fling always feels controlled and natural.
    final scale = speed > 4200.0 ? 4200.0 / speed : 1.0;
    _flingVelocity = velocity * scale;
    _flingFocalPos = focal;
    _lastFlingElapsed = Duration.zero;
    widget.controller.beginTouchGesture(isPinch: false);
    final ticker = _flingTicker;
    if (ticker != null && !ticker.isActive) {
      ticker.start();
    }
  }

  bool _isStylus(PointerEvent e) =>
      e.kind == PointerDeviceKind.stylus || e.kind == PointerDeviceKind.invertedStylus;

  bool _isTouchLike(PointerEvent e) =>
      e.kind == PointerDeviceKind.touch || e.kind == PointerDeviceKind.unknown;

  void _resetTouchGesture() {
    _panPointerId = null;
    _lastPanPos = null;
    _lastPinchMid = null;
    _lastPinchDist = null;
    _pinchActive = false;
  }

  void _seedPinchMetrics() {
    if (_touchPointers.length < 2) return;
    final pts = _touchPointers.values.take(2).toList();
    _lastPinchMid = (pts[0] + pts[1]) * 0.5;
    _lastPinchDist = (pts[0] - pts[1]).distance;
    _pinchActive = true;
    _panPointerId = null;
    _lastPanPos = null;
  }

  void _handleTouchDown(PointerDownEvent e) {
    final c = widget.controller;
    if (c.isTouchBlockedByPalmRejection) {
      return;
    }
    if (_touchPointers.isEmpty) {
      _maxTouchCountInSeq = 0;
      _touchSeqStartMs = DateTime.now().millisecondsSinceEpoch;
      _touchSeqMoved = false;
      _touchStartPositions.clear();
    }
    _touchPointers[e.pointer] = e.localPosition;
    _touchStartPositions[e.pointer] = e.localPosition;
    if (_touchPointers.length > _maxTouchCountInSeq) {
      _maxTouchCountInSeq = _touchPointers.length;
    }
    if (_touchPointers.length >= 2) {
      // Second finger cancels any active stroke and starts smooth continuous pinch-zoom + pan.
      _stopFling();
      _panVelocityTracker = null;
      c.cancelActiveStrokeForGesture();
      c.beginTouchGesture(isPinch: true);
      _seedPinchMetrics();
      return;
    }
    final handSelDrag = c.activeTool == 'hand' && c.hasSelection && !c.readOnly;
    final fingerTapeActive = c.activeTool == 'tape' && !c.readOnly;
    if (!fingerTapeActive && !handSelDrag && (!c.fingerDrawEnabled || c.readOnly)) {
      _stopFling();
      c.beginTouchGesture(isPinch: false);
      _panPointerId = e.pointer;
      _lastPanPos = e.localPosition;
      _panVelocityTracker = VelocityTracker.withKind(e.kind)
        ..addPosition(e.timeStamp, e.localPosition);
      return;
    }
    _stopFling();
    _routeDirectDrawingDown(e);
  }

  void _handleTouchMove(PointerMoveEvent e) {
    final c = widget.controller;
    if (!_touchPointers.containsKey(e.pointer)) return;
    if (c.isTouchBlockedByPalmRejection && !_pinchActive) {
      _touchPointers.remove(e.pointer);
      _touchStartPositions.remove(e.pointer);
      _resetTouchGesture();
      c.endTouchGesture();
      return;
    }
    _touchPointers[e.pointer] = e.localPosition;
    final startPos = _touchStartPositions[e.pointer];
    if (startPos != null && (e.localPosition - startPos).distance > 20.0) {
      _touchSeqMoved = true;
    }

    if (_touchPointers.length >= 2) {
      final pts = _touchPointers.values.take(2).toList();
      final mid = (pts[0] + pts[1]) * 0.5;
      final dist = (pts[0] - pts[1]).distance;
      final prevMid = _lastPinchMid;
      final prevDist = _lastPinchDist;
      if (prevMid != null && prevDist != null && prevDist > 4.0) {
        final dx = mid.dx - prevMid.dx;
        final dy = mid.dy - prevMid.dy;
        if (dx.abs() > 0.25 || dy.abs() > 0.25) {
          // Negate delta so canvas content follows fingertips 1:1 (scroll_by moves viewport offset).
          c.handleScroll(-dx, -dy, false, mid);
        }
        final ratio = dist / prevDist;
        if ((ratio - 1.0).abs() > 0.004) {
          c.handlePinchZoom(ratio, mid);
        }
      }
      _lastPinchMid = mid;
      _lastPinchDist = dist;
      return;
    }

    if (_pinchActive) {
      return;
    }
    final handSelDrag = c.activeTool == 'hand' && c.hasSelection && !c.readOnly;
    final fingerTapeActive = c.activeTool == 'tape' && !c.readOnly;
    if (!fingerTapeActive && !handSelDrag && (!c.fingerDrawEnabled || c.readOnly)) {
      if (_panPointerId == e.pointer && _lastPanPos != null) {
        final dx = e.localPosition.dx - _lastPanPos!.dx;
        final dy = e.localPosition.dy - _lastPanPos!.dy;
        _lastPanPos = e.localPosition;
        _panVelocityTracker?.addPosition(e.timeStamp, e.localPosition);
        if (dx.abs() > 0.1 || dy.abs() > 0.1) {
          c.handleScroll(-dx, -dy, false, e.localPosition);
        }
      }
      return;
    }
    c.handlePointer(1, e);
  }

  void _handleTouchUpOrCancel(PointerEvent e) {
    final c = widget.controller;
    final wasPinch = _pinchActive;
    final hadTouch = _touchPointers.remove(e.pointer) != null;
    if (_touchPointers.isEmpty) {
      final elapsedMs = DateTime.now().millisecondsSinceEpoch - _touchSeqStartMs;
      final isQuickMultiTap = hadTouch &&
          e is PointerUpEvent &&
          !_touchSeqMoved &&
          elapsedMs <= 320 &&
          (_maxTouchCountInSeq == 2 || _maxTouchCountInSeq == 3);
      final tapCount = _maxTouchCountInSeq;
      final firstStart = _touchStartPositions[e.pointer];
      _maxTouchCountInSeq = 0;
      _touchSeqMoved = false;
      _touchStartPositions.clear();
      final handSelDrag = c.activeTool == 'hand' && c.hasSelection && !c.readOnly;
      final fingerTapeActive = c.activeTool == 'tape' && !c.readOnly;
      final isTightTap = !handSelDrag ||
          (firstStart != null && (e.localPosition - firstStart).distance <= 12.0);
      final isQuickSingleTap = hadTouch &&
          e is PointerUpEvent &&
          !_touchSeqMoved &&
          isTightTap &&
          elapsedMs <= 320 &&
          tapCount == 1;
      final wasPanning = !wasPinch && !fingerTapeActive && !handSelDrag && (!c.fingerDrawEnabled || c.readOnly);
      final flingVel = (wasPanning && e is PointerUpEvent)
          ? (_panVelocityTracker?.getVelocity().pixelsPerSecond ?? Offset.zero)
          : Offset.zero;
      _panVelocityTracker = null;
      _resetTouchGesture();
      if (hadTouch && (wasPinch || wasPanning)) {
        if (wasPanning && flingVel.distance >= 95.0 && !isQuickMultiTap) {
          _startFlingIfNeeded(flingVel, e.localPosition);
        } else {
          c.endTouchGesture();
        }
      }
      if (isQuickSingleTap && !wasPinch) {
        if (c.readOnly) {
          c.toggleTapeAtScreen(e.localPosition);
          return;
        }
        if (handSelDrag) {
          c.handlePointer(2, e);
          c.selectObjectAtScreen(e.localPosition);
          return;
        }
        if (wasPanning) {
          c.selectObjectAtScreen(e.localPosition);
          return;
        }
      }
      if (isQuickMultiTap && !c.readOnly) {
        if (tapCount == 2 && c.effectiveCanUndo) {
          AndroidPlatformBridge.hapticUndoRedo();
          c.undo();
        } else if (tapCount == 3 && c.effectiveCanRedo) {
          AndroidPlatformBridge.hapticUndoRedo();
          c.redo();
        }
        return;
      }
    } else if (_touchPointers.length == 1 &&
        !wasPinch &&
        !c.fingerDrawEnabled &&
        c.activeTool != 'tape' &&
        !(c.activeTool == 'hand' && c.hasSelection)) {
      final entry = _touchPointers.entries.first;
      _panPointerId = entry.key;
      _lastPanPos = entry.value;
    }
    if (hadTouch &&
        !wasPinch &&
        (c.fingerDrawEnabled ||
            c.activeTool == 'tape' ||
            (c.activeTool == 'hand' && c.hasSelection)) &&
        !c.readOnly) {
      c.handlePointer(2, e);
    }
  }

  void _routeDirectDrawingDown(PointerDownEvent e) {
    _stopFling();
    final c = widget.controller;
    final hadEditingText = c.editingText != null;
    if (hadEditingText) {
      c.commitEditingText();
    } else if (FocusManager.instance.primaryFocus?.context?.widget is EditableText) {
      FocusManager.instance.primaryFocus?.unfocus();
    }
    if (!c.readOnly && c.activeTool == 'text') {
      c.openTextAt(e.localPosition);
      return;
    }
    if (!hadEditingText &&
        !c.readOnly &&
        (c.activeTool == 'hand' || c.activeTool == 'lasso') &&
        c.selectedTapeCount == 0) {
      if (widget.onCheckDoubleTap(e.localPosition)) {
        c.openTextAt(e.localPosition, onlyExisting: true);
        if (c.editingText != null) return;
      }
    }
    c.handlePointer(0, e);
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    final t = widget.tokens;
    return LayoutBuilder(
      builder: (context, constraints) {
        final cw = constraints.maxWidth;
        final ch = constraints.maxHeight;
        final dpr = MediaQuery.devicePixelRatioOf(context).clamp(1.0, 2.0);
        widget.onMeasure(cw, ch, dpr);

        return Stack(
          key: widget.canvasViewportKey,
          children: [
            MouseRegion(
              onExit: (_) => c.clearHoverCursor(),
              child: Listener(
                behavior: HitTestBehavior.opaque,
                onPointerDown: (e) {
                  widget.onDismissFlyouts();
                  _armTapeLongPress(e);
                  if (_isTouchLike(e)) {
                    _handleTouchDown(e);
                  } else {
                    _routeDirectDrawingDown(e);
                  }
                },
                onPointerMove: (e) {
                  _checkTapeLongPressMove(e);
                  if (_tapeLongPressFired && _tapeLongPressPointer == e.pointer) {
                    return;
                  }
                  if (_isTouchLike(e)) {
                    _handleTouchMove(e);
                  } else {
                    c.handlePointer(1, e);
                  }
                },
                onPointerUp: (e) {
                  final wasLongPressSelect =
                      _tapeLongPressFired && _tapeLongPressPointer == e.pointer;
                  _cancelTapeLongPress();
                  if (wasLongPressSelect) {
                    _tapeLongPressFired = false;
                    _touchPointers.remove(e.pointer);
                    _touchStartPositions.remove(e.pointer);
                    _resetTouchGesture();
                    return;
                  }
                  if (_isTouchLike(e)) {
                    _handleTouchUpOrCancel(e);
                  } else {
                    c.handlePointer(2, e);
                  }
                },
                onPointerCancel: (e) {
                  if (_tapeLongPressPointer == e.pointer) {
                    _cancelTapeLongPress();
                    _tapeLongPressFired = false;
                  }
                  if (_isTouchLike(e)) {
                    _handleTouchUpOrCancel(e);
                  } else {
                    c.handlePointer(2, e);
                  }
                },
                onPointerHover: (e) {
                  if (_isStylus(e) || e.kind == PointerDeviceKind.mouse) {
                    c.handlePointer(3, e);
                  }
                },
                onPointerSignal: (signal) {
                  if (signal is PointerScrollEvent) {
                    final keys = HardwareKeyboard.instance.logicalKeysPressed;
                    final ctrl = keys.contains(LogicalKeyboardKey.controlLeft) ||
                        keys.contains(LogicalKeyboardKey.controlRight);
                    c.handleScroll(
                      signal.scrollDelta.dx,
                      signal.scrollDelta.dy,
                      ctrl,
                      signal.localPosition,
                    );
                  }
                },
                child: Stack(
                  fit: StackFit.expand,
                  children: [
                    // Layer 1: Cached document raster from Rust core
                    RepaintBoundary(
                      child: ListenableBuilder(
                        listenable: c.canvasNotifier,
                        builder: (context, _) => CustomPaint(
                          size: Size(cw, ch),
                          isComplex: true,
                          willChange: false,
                          painter: _CanvasScenePainter(
                            image: c.canvasImage,
                            devicePixelRatio: dpr,
                            previewDx: c.gpuPreviewDx,
                            previewDy: c.gpuPreviewDy,
                            previewScale: c.gpuPreviewScale,
                            overscanX: c.gpuPreviewOverscanX,
                            overscanY: c.gpuPreviewOverscanY,
                          ),
                        ),
                      ),
                    ),
                    // Layer 2: GPU Live Stroke + Hover/Eraser/Laser Cursor Overlay
                    RepaintBoundary(
                      child: ListenableBuilder(
                        listenable: c.overlayNotifier,
                        builder: (context, _) => CustomPaint(
                          size: Size(cw, ch),
                          isComplex: false,
                          willChange: true,
                          painter: _LiveOverlayPainter(
                            liveStroke: c.liveStroke,
                            pendingStrokes: c.pendingCommittedStrokes,
                            hoverPos: c.hoverCursorPos,
                            hoverRadius: c.hoverCursorRadius,
                            isEraser: c.hoverIsEraser,
                            isLaser: c.hoverIsLaser,
                            liveTapeStart: c.liveTapeStart,
                            liveTapeEnd: c.liveTapeEnd,
                            tapeHeightPx: c.tapeHeightPt * (c.zoomPercent / 100.0) * (96.0 / 72.0),
                            tapeColor: c.tapeColor,
                            version: c.overlayVersion,
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),

            // Contextual Interactive Text Box + Floating Style Pill
            if (!c.readOnly)
              TextBoxOverlay(
                controller: c,
                tokens: t,
                viewportSize: Size(cw, ch),
              ),
          ],
        );
      },
    );
  }
}

Widget _buildEditorContextualPill({
  required MiNoteController controller,
  required MiNoteTokens tokens,
  required VoidCallback onToggleColorFlyout,
  required VoidCallback onOpenMoreShapes,
}) {
  if (controller.hasSelection) {
    return SelectionFloatingPill(controller: controller, tokens: tokens);
  }
  if (_isPenToolFamily(controller.activeTool)) {
    return PenFloatingPill(
      controller: controller,
      tokens: tokens,
      onOpenFullColors: onToggleColorFlyout,
    );
  }
  if (controller.activeTool == 'partial_eraser' || controller.activeTool == 'whole_eraser') {
    return EraserFloatingPill(controller: controller, tokens: tokens);
  }
  if (controller.activeTool == 'tape') {
    return TapeFloatingPill(controller: controller, tokens: tokens);
  }
  if (controller.activeTool == 'shape') {
    return ShapesFloatingPill(
      controller: controller,
      tokens: tokens,
      onOpenMoreShapes: onOpenMoreShapes,
    );
  }
  return const SizedBox.shrink();
}
