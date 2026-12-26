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
    return Container(
      color: t.appBg,
      padding: const EdgeInsets.all(28),
      child: Center(
        child: Container(
          constraints: const BoxConstraints(maxWidth: 820),
          padding: const EdgeInsets.all(24),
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

class _EditorCanvasViewport extends StatelessWidget {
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
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    return LayoutBuilder(
      builder: (context, constraints) {
        final cw = constraints.maxWidth;
        final ch = constraints.maxHeight;
        final dpr = MediaQuery.devicePixelRatioOf(context);
        onMeasure(cw, ch, dpr);

        return Stack(
          key: canvasViewportKey,
          children: [
            MouseRegion(
              onExit: (_) => c.clearHoverCursor(),
              child: Listener(
                behavior: HitTestBehavior.opaque,
                onPointerDown: (e) {
                  onDismissFlyouts();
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
                      (c.activeTool == 'hand' || c.activeTool == 'lasso')) {
                    if (onCheckDoubleTap(e.localPosition)) {
                      c.openTextAt(e.localPosition, onlyExisting: true);
                      if (c.editingText != null) return;
                    }
                  }
                  c.handlePointer(0, e);
                },
                onPointerMove: (e) => c.handlePointer(1, e),
                onPointerUp: (e) => c.handlePointer(2, e),
                onPointerCancel: (e) => c.handlePointer(2, e),
                onPointerHover: (e) => c.handlePointer(3, e),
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
                    // Layer 2: 144-FPS GPU Live Stroke + Hover/Eraser/Laser Cursor Overlay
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
  if (controller.activeTool == 'shape') {
    return ShapesFloatingPill(
      controller: controller,
      tokens: tokens,
      onOpenMoreShapes: onOpenMoreShapes,
    );
  }
  return const SizedBox.shrink();
}
