import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/bridge/win32_window.dart';
import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';
import '../dialogs/settings_dialog.dart';
import '../widgets/lucide_icons.dart';
import '../widgets/shapes_floating_pill.dart';
import '../widgets/window_chrome.dart';

class EditorScreen extends StatefulWidget {
  final MiNoteController controller;
  const EditorScreen({super.key, required this.controller});

  @override
  State<EditorScreen> createState() => _EditorScreenState();
}

class _EditorScreenState extends State<EditorScreen> {
  final TextEditingController _pdfSearchCtrl = TextEditingController();
  final TextEditingController _textDocCtrl = TextEditingController();
  final TextEditingController _inlineTextCtrl = TextEditingController();
  final GlobalKey _canvasViewportKey = GlobalKey();
  Offset? _inlineTextPos;
  String? _syncedTextDocId;
  bool _showPenFlyout = false;
  bool _showMoreTools = false;
  bool _showWidthFlyout = false;
  bool _showColorFlyout = false;
  bool _showShapesBar = false;
  bool _settingsModalOpen = false;
  double _lastMeasuredCanvasW = 0.0;
  double _lastMeasuredCanvasH = 0.0;

  @override
  void dispose() {
    widget.controller.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
    _pdfSearchCtrl.dispose();
    _textDocCtrl.dispose();
    _inlineTextCtrl.dispose();
    super.dispose();
  }

  void _syncHwCanvasBounds() {
    if (!mounted) return;
    final c = widget.controller;
    if (!c.inEditor ||
        c.activeIsTextDoc ||
        c.activeTool == 'text' ||
        _showPenFlyout ||
        _showMoreTools ||
        _showWidthFlyout ||
        _showColorFlyout ||
        _inlineTextPos != null ||
        _settingsModalOpen) {
      c.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
      return;
    }
    final box = _canvasViewportKey.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) {
      c.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
      return;
    }
    final topLeft = box.localToGlobal(Offset.zero);
    c.ensureHwPenAttached();
    c.updateCanvasBounds(topLeft.dx, topLeft.dy, box.size.width, box.size.height);
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    return ListenableBuilder(
      listenable: Listenable.merge([c.hudNotifier, c.shellNotifier]),
      builder: (context, _) {
        final t = c.tokens;

        if (c.activeIsTextDoc && _syncedTextDocId != c.activeDocId) {
          _syncedTextDocId = c.activeDocId;
          _textDocCtrl.text = c.textDocBody;
        }
        WidgetsBinding.instance.addPostFrameCallback((_) => _syncHwCanvasBounds());

        return Container(
          color: t.appBg,
          child: Column(
            children: [
          // ==================== ROW 1: INTEGRATED TITLE & TAB BAR ====================
          AnimatedSize(
            duration: const Duration(milliseconds: 220),
            curve: Curves.easeOutCubic,
            child: c.focusMode
                ? const SizedBox.shrink()
                : Container(
                    height: 44,
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    decoration: BoxDecoration(
                      color: t.sidebar,
                      border: Border(bottom: BorderSide(color: t.border)),
                    ),
                    child: Row(
                      children: [
                        GestureDetector(
                          behavior: HitTestBehavior.opaque,
                          onPanStart: (_) => Win32WindowControls.startDrag(),
                          onDoubleTap: Win32WindowControls.toggleMaximize,
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              MiNoteBrandMark(size: 26, tokens: t),
                              const SizedBox(width: 8),
                              Text(
                                'MiNote',
                                style: TextStyle(
                                  color: t.textPrimary,
                                  fontSize: 14,
                                  fontWeight: FontWeight.w700,
                                ),
                              ),
                            ],
                          ),
                        ),
                        const SizedBox(width: 8),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.home,
                          tokens: t,
                          tooltip: 'Back to Library',
                          onTap: () => c.dispatch({'cmd': 'go_home'}),
                        ),
                        const SizedBox(width: 6),
                        // Multi-Document Tabs + drag region in remaining empty space
                        Expanded(
                          child: Stack(
                            alignment: Alignment.centerLeft,
                            children: [
                              Positioned.fill(
                                child: GestureDetector(
                                  behavior: HitTestBehavior.opaque,
                                  onPanStart: (_) => Win32WindowControls.startDrag(),
                                  onDoubleTap: Win32WindowControls.toggleMaximize,
                                  child: const SizedBox.expand(),
                                ),
                              ),
                              SingleChildScrollView(
                                scrollDirection: Axis.horizontal,
                                child: Row(
                                  children: [
                                    for (final tab in c.openTabs)
                                      _DocumentTabChip(
                                        tab: tab,
                                        tokens: t,
                                        onTap: () =>
                                            c.dispatch({'cmd': 'switch_tab', 'id': tab.id}),
                                        onClose: () =>
                                            c.dispatch({'cmd': 'close_tab', 'id': tab.id}),
                                      ),
                                    const SizedBox(width: 4),
                                    AnimatedIconBtn(
                                      lucideIcon: MiIcon.plus,
                                      tokens: t,
                                      size: 28,
                                      tooltip: 'New Notebook Tab',
                                      onTap: () =>
                                          c.dispatch({'cmd': 'create_new', 'kind': 'notebook'}),
                                    ),
                                  ],
                                ),
                              ),
                            ],
                          ),
                        ),
                        WindowControlsBar(tokens: t),
                      ],
                    ),
                  ),
          ),

          // ==================== ROW 2: MAIN TOOLBAR ====================
          AnimatedSize(
            duration: const Duration(milliseconds: 220),
            curve: Curves.easeOutCubic,
            child: c.focusMode
                ? const SizedBox.shrink()
                : LayoutBuilder(
                    builder: (context, constraints) {
                      final toolbarItems = <Widget>[
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.panelLeft,
                          tokens: t,
                          active: c.editorDrawerOpen,
                          tooltip: 'Toggle Left Drawer',
                          onTap: c.toggleEditorDrawer,
                        ),
                        const SizedBox(width: 4),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.undo,
                          tokens: t,
                          enabled: c.canUndo,
                          tooltip: 'Undo (Ctrl+Z)',
                          onTap: () => c.dispatch({'cmd': 'undo'}),
                        ),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.redo,
                          tokens: t,
                          enabled: c.canRedo,
                          tooltip: 'Redo (Ctrl+Y)',
                          onTap: () => c.dispatch({'cmd': 'redo'}),
                        ),
                        _ToolbarDivider(tokens: t),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.hand,
                          tokens: t,
                          active: c.activeTool == 'hand',
                          tooltip: 'Hand (Pan)',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'hand'}),
                        ),
                        const SizedBox(width: 2),
                        // Active Pen Pill (opens Pen Type selector when tapped again)
                        _PrimaryPenButton(
                          activeTool: c.activeTool,
                          tokens: t,
                          onTap: () {
                            if (_isPenFamily(c.activeTool)) {
                              setState(() {
                                _showPenFlyout = !_showPenFlyout;
                                _showMoreTools = false;
                                _showWidthFlyout = false;
                                _showColorFlyout = false;
                              });
                            } else {
                              c.dispatch({'cmd': 'select_tool', 'tool': 'fountain'});
                            }
                          },
                        ),
                        const SizedBox(width: 2),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.ballpoint,
                          tokens: t,
                          active: c.activeTool == 'brush',
                          tooltip: 'Brush Pen',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'brush'}),
                        ),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.highlighter,
                          tokens: t,
                          active: c.activeTool == 'highlighter',
                          tooltip: 'Highlighter',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'highlighter'}),
                        ),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.eraser,
                          tokens: t,
                          active:
                              c.activeTool == 'partial_eraser' || c.activeTool == 'whole_eraser',
                          tooltip: 'Eraser (Partial / Whole)',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'partial_eraser'}),
                        ),
                        _ToolbarDivider(tokens: t),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.lasso,
                          tokens: t,
                          active: c.activeTool == 'lasso',
                          tooltip: 'Lasso Selection',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'lasso'}),
                        ),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.image,
                          tokens: t,
                          active: c.activeTool == 'image',
                          tooltip: 'Image Tool',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'image'}),
                        ),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.type,
                          tokens: t,
                          active: c.activeTool == 'text',
                          tooltip: 'Text Tool (IME)',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'text'}),
                        ),
                        Tooltip(
                          message: 'Shapes & Connectors',
                          child: InkWell(
                            borderRadius: BorderRadius.circular(8),
                            onTap: () {
                              setState(() {
                                if (c.activeTool != 'shape') {
                                  c.dispatch({'cmd': 'select_shape_tool', 'kind': c.activeShapeKind});
                                  _showShapesBar = true;
                                } else {
                                  _showShapesBar = !_showShapesBar;
                                }
                                _showPenFlyout = false;
                                _showMoreTools = false;
                                _showWidthFlyout = false;
                                _showColorFlyout = false;
                              });
                            },
                            child: Container(
                              width: 32,
                              height: 32,
                              alignment: Alignment.center,
                              decoration: BoxDecoration(
                                color: (c.activeTool == 'shape' || c.activeTool == 'smart_shape')
                                    ? t.selection
                                    : Colors.transparent,
                                borderRadius: BorderRadius.circular(8),
                              ),
                              child: ShapesToolbarIcon(
                                color: (c.activeTool == 'shape' || c.activeTool == 'smart_shape')
                                    ? t.accent
                                    : t.textPrimary,
                              ),
                            ),
                          ),
                        ),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.moreHorizontal,
                          tokens: t,
                          active: _showMoreTools,
                          tooltip: 'Smart Shape, Ruler, Tape, Laser & PDF',
                          onTap: () => setState(() {
                            _showMoreTools = !_showMoreTools;
                            _showPenFlyout = false;
                            _showWidthFlyout = false;
                            _showColorFlyout = false;
                          }),
                        ),
                        _ToolbarDivider(tokens: t),
                        // 6 Quick Color Swatches + "+" Custom Color
                        for (var i = 0; i < kInkPalette.length; i++)
                          _ColorSwatchDot(
                            color: i == 0 ? Colors.white : kInkPalette[i],
                            active: c.activeColorIndex == i,
                            tokens: t,
                            onTap: () => c.dispatch({'cmd': 'select_color', 'index': i}),
                          ),
                        _AddColorBtn(
                          tokens: t,
                          active: _showColorFlyout,
                          onTap: () => setState(() {
                            _showColorFlyout = !_showColorFlyout;
                            _showPenFlyout = false;
                            _showMoreTools = false;
                            _showWidthFlyout = false;
                          }),
                        ),
                        _ToolbarDivider(tokens: t),
                        // Sine-wave stroke preview pill
                        Container(
                          width: 58,
                          height: 28,
                          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 5),
                          decoration: BoxDecoration(
                            color: t.surface,
                            borderRadius: BorderRadius.circular(7),
                            border: Border.all(color: t.border),
                          ),
                          child: CustomPaint(
                            painter: _StrokePreviewWavePainter(
                              kInkPalette[c.activeColorIndex],
                              c.strokeWidthPt,
                            ),
                          ),
                        ),
                        const SizedBox(width: 6),
                        // Width dropdown pill ("3.0 px v")
                        _PillDropdown(
                          label: '${c.strokeWidthPt.toStringAsFixed(1)} px',
                          tokens: t,
                          onTap: () => setState(() {
                            _showWidthFlyout = !_showWidthFlyout;
                            _showPenFlyout = false;
                            _showMoreTools = false;
                            _showColorFlyout = false;
                          }),
                        ),
                        const SizedBox(width: 6),
                        // Pen Settings Slider button with subtle caret
                        _TuneDropdownBtn(
                          tokens: t,
                          tooltip: 'Pen Pressure, Theme & XP-Pen Settings',
                          onTap: () => _openSettings(context),
                        ),
                        if (constraints.maxWidth >= 1060)
                          const Spacer()
                        else
                          _ToolbarDivider(tokens: t),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.layers,
                          tokens: t,
                          active: c.editorSidebarTab == 'outline',
                          tooltip: 'Layers & Outline',
                          onTap: () => c.setEditorSidebarTab('outline'),
                        ),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.filePlus,
                          tokens: t,
                          tooltip: 'Insert Blank Page',
                          onTap: () => c.dispatch(
                            {'cmd': 'insert_blank_page'},
                            refreshThumbs: true,
                          ),
                        ),
                        const SizedBox(width: 6),
                        if (c.layoutMode == 'infinite') ...[
                          _PillDropdown(
                            label: 'Origin',
                            tokens: t,
                            onTap: () => c.dispatch({'cmd': 'reset_viewport_origin'}),
                          ),
                          const SizedBox(width: 4),
                        ],
                        _PillDropdown(
                          label: '${c.zoomPercent}%',
                          tokens: t,
                          onTap: () => c.dispatch({'cmd': 'zoom_fit_page'}),
                        ),
                        const SizedBox(width: 4),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.maximize,
                          tokens: t,
                          tooltip: 'Focus Mode (F11)',
                          onTap: c.toggleFocusMode,
                        ),
                      ];

                      return Container(
                        height: 46,
                        padding: const EdgeInsets.symmetric(horizontal: 10),
                        decoration: BoxDecoration(
                          color: t.sidebar,
                          border: Border(bottom: BorderSide(color: t.border)),
                        ),
                        child: constraints.maxWidth >= 1060
                            ? Row(children: toolbarItems)
                            : SingleChildScrollView(
                                scrollDirection: Axis.horizontal,
                                child: Row(children: toolbarItems),
                              ),
                      );
                    },
                  ),
          ),

          // ==================== MAIN WORKSPACE BODY ====================
          Expanded(
            child: Stack(
              children: [
                Row(
                  children: [
                    // Far-left Vertical Icon Rail (44px)
                    if (!c.focusMode && !c.activeIsTextDoc)
                      Container(
                        width: 44,
                        decoration: BoxDecoration(
                          color: t.sidebar,
                          border: Border(right: BorderSide(color: t.border)),
                        ),
                        child: Column(
                          children: [
                            const SizedBox(height: 10),
                            AnimatedIconBtn(
                              lucideIcon: MiIcon.layoutGrid,
                              tokens: t,
                              active: c.editorSidebarTab == 'pages',
                              tooltip: 'Pages',
                              onTap: () => c.setEditorSidebarTab('pages'),
                            ),
                            const SizedBox(height: 6),
                            AnimatedIconBtn(
                              lucideIcon: MiIcon.bookmark,
                              tokens: t,
                              active: c.editorSidebarTab == 'bookmarks',
                              tooltip: 'Bookmarks',
                              onTap: () => c.setEditorSidebarTab('bookmarks'),
                            ),
                            const SizedBox(height: 6),
                            AnimatedIconBtn(
                              lucideIcon: MiIcon.layers,
                              tokens: t,
                              active: c.editorSidebarTab == 'outline',
                              tooltip: 'PDF Outline / Layers',
                              onTap: () => c.setEditorSidebarTab('outline'),
                            ),
                            const SizedBox(height: 6),
                            AnimatedIconBtn(
                              lucideIcon: MiIcon.search,
                              tokens: t,
                              active: c.editorSidebarTab == 'search',
                              tooltip: 'Search PDF',
                              onTap: () => c.setEditorSidebarTab('search'),
                            ),
                          ],
                        ),
                      ),

                    // Collapsible Left Drawer (Synchronized theme color; animated width only)
                    if (!c.focusMode && !c.activeIsTextDoc)
                      AnimatedContainer(
                        duration: const Duration(milliseconds: 220),
                        curve: Curves.easeOutCubic,
                        width: c.editorDrawerOpen ? 172 : 0,
                        decoration: const BoxDecoration(),
                        clipBehavior: Clip.hardEdge,
                        child: Container(
                          decoration: BoxDecoration(
                            color: t.sidebar,
                            border: c.editorDrawerOpen
                                ? Border(right: BorderSide(color: t.border))
                                : null,
                          ),
                          child: c.editorDrawerOpen
                              ? _EditorLeftDrawer(
                                  controller: c,
                                  tokens: t,
                                  searchCtrl: _pdfSearchCtrl,
                                )
                              : const SizedBox.shrink(),
                        ),
                      ),

                    // Center Document Canvas or Text Document Editor
                    Expanded(
                      child: c.activeIsTextDoc
                          ? _buildTextDocumentView(c, t)
                          : _buildCanvasViewport(c, t),
                    ),
                  ],
                ),

                // Floating Tool Popovers (Smooth AnimatedScale + Opacity)
                if (_showPenFlyout)
                  Positioned(
                    left: 165,
                    top: 6,
                    child: _PenFamilyFlyout(
                      controller: c,
                      tokens: t,
                      onPicked: () => setState(() => _showPenFlyout = false),
                    ),
                  ),
                if (_showWidthFlyout)
                  Positioned(
                    left: 520,
                    top: 6,
                    child: _StrokeWidthFlyout(
                      controller: c,
                      tokens: t,
                      onPicked: () => setState(() => _showWidthFlyout = false),
                    ),
                  ),
                if (_showMoreTools)
                  Positioned(
                    left: 340,
                    top: 6,
                    child: _MoreToolsFlyout(
                      controller: c,
                      tokens: t,
                      onClose: () => setState(() => _showMoreTools = false),
                    ),
                  ),
                if (_showColorFlyout)
                  Positioned(
                    left: 520,
                    top: 6,
                    child: _ColorPaletteFlyout(
                      controller: c,
                      tokens: t,
                      onClose: () => setState(() => _showColorFlyout = false),
                    ),
                  ),
                if ((_showShapesBar || c.activeTool == 'shape') &&
                    !c.focusMode &&
                    !c.activeIsTextDoc)
                  Positioned(
                    left: c.editorDrawerOpen ? 236 : 70,
                    top: 8,
                    child: ShapesFloatingPill(
                      controller: c,
                      tokens: t,
                      onOpenMoreShapes: () => setState(() => _showMoreTools = true),
                    ),
                  ),

                // Floating Exit Focus Mode Pill
                if (c.focusMode)
                  Positioned(
                    right: 16,
                    top: 16,
                    child: Material(
                      color: Colors.transparent,
                      child: InkWell(
                        borderRadius: BorderRadius.circular(20),
                        onTap: c.toggleFocusMode,
                        child: Container(
                          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                          decoration: BoxDecoration(
                            color: t.accent,
                            borderRadius: BorderRadius.circular(20),
                            boxShadow: const [BoxShadow(color: Colors.black38, blurRadius: 12)],
                          ),
                          child: const Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Icon(Icons.fullscreen_exit_rounded, color: Colors.white, size: 17),
                              SizedBox(width: 6),
                              Text(
                                'Exit Focus',
                                style: TextStyle(
                                  color: Colors.white,
                                  fontSize: 12.5,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
      },
    );
  }

  Widget _buildTextDocumentView(MiNoteController c, MiNoteTokens t) {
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
            controller: _textDocCtrl,
            maxLines: null,
            expands: true,
            style: TextStyle(color: t.textPrimary, fontSize: 15, height: 1.55),
            decoration: InputDecoration(
              border: InputBorder.none,
              hintText: 'Start typing notes (Full Vietnamese IME supported)...',
              hintStyle: TextStyle(color: t.textSecondary),
            ),
            onChanged: (txt) => c.dispatch(
              {'cmd': 'update_text_doc_body', 'body': txt},
              refreshCanvas: false,
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildCanvasViewport(MiNoteController c, MiNoteTokens t) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final cw = constraints.maxWidth;
        final ch = constraints.maxHeight;
        final dpr = MediaQuery.devicePixelRatioOf(context);
        if ((_lastMeasuredCanvasW - cw).abs() >= 0.5 ||
            (_lastMeasuredCanvasH - ch).abs() >= 0.5) {
          _lastMeasuredCanvasW = cw;
          _lastMeasuredCanvasH = ch;
          WidgetsBinding.instance.addPostFrameCallback((_) {
            c.setDpiScale(dpr);
            c.resizeCanvas(cw, ch);
          });
        }

        return Stack(
          key: _canvasViewportKey,
          children: [
            MouseRegion(
              onExit: (_) => c.clearHoverCursor(),
              child: Listener(
                behavior: HitTestBehavior.opaque,
                onPointerDown: (e) {
                  if (_showPenFlyout || _showMoreTools || _showWidthFlyout || _showColorFlyout) {
                    setState(() {
                      _showPenFlyout = false;
                      _showMoreTools = false;
                      _showWidthFlyout = false;
                      _showColorFlyout = false;
                    });
                  }
                  if (c.activeTool == 'text') {
                    setState(() {
                      _inlineTextPos = e.localPosition;
                      _inlineTextCtrl.clear();
                    });
                    return;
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

            // Hybrid Native IME Text Input Overlay when using Text Tool
            if (_inlineTextPos != null)
              Positioned(
                left: (_inlineTextPos!.dx).clamp(12, constraints.maxWidth - 280),
                top: (_inlineTextPos!.dy).clamp(12, constraints.maxHeight - 56),
                child: Container(
                  width: 268,
                  padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                  decoration: BoxDecoration(
                    color: Colors.white,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: t.accent, width: 2),
                    boxShadow: const [BoxShadow(color: Colors.black26, blurRadius: 12)],
                  ),
                  child: Row(
                    children: [
                      Expanded(
                        child: TextField(
                          controller: _inlineTextCtrl,
                          autofocus: true,
                          style: const TextStyle(color: Color(0xFF161618), fontSize: 13),
                          decoration: const InputDecoration(
                            hintText: 'Type text (IME)...',
                            isDense: true,
                            border: InputBorder.none,
                          ),
                          onSubmitted: _commitInlineText,
                        ),
                      ),
                      IconButton(
                        icon: Icon(Icons.check_rounded, size: 18, color: t.accent),
                        padding: EdgeInsets.zero,
                        constraints: const BoxConstraints(minWidth: 28, minHeight: 28),
                        onPressed: () => _commitInlineText(_inlineTextCtrl.text),
                      ),
                    ],
                  ),
                ),
              ),
          ],
        );
      },
    );
  }

  void _commitInlineText(String value) {
    final pos = _inlineTextPos;
    setState(() => _inlineTextPos = null);
    if (pos != null && value.trim().isNotEmpty) {
      widget.controller.dispatch({
        'cmd': 'add_text_at',
        'x': pos.dx,
        'y': pos.dy,
        'text': value,
      });
    }
  }

  bool _isPenFamily(String t) =>
      t == 'fountain' || t == 'ballpoint' || t == 'pencil';

  void _openSettings(BuildContext context) {
    _settingsModalOpen = true;
    widget.controller.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
    showGeneralDialog(
      context: context,
      barrierDismissible: true,
      barrierLabel: 'Settings',
      barrierColor: Colors.black54,
      transitionDuration: const Duration(milliseconds: 190),
      transitionBuilder: (ctx, anim, _, child) {
        final curved = CurvedAnimation(parent: anim, curve: Curves.easeOutCubic);
        return FadeTransition(
          opacity: curved,
          child: ScaleTransition(
            scale: Tween(begin: 0.95, end: 1.0).animate(curved),
            child: child,
          ),
        );
      },
      pageBuilder: (_, _, _) => SettingsDialog(controller: widget.controller),
    ).then((_) {
      _settingsModalOpen = false;
      _syncHwCanvasBounds();
    });
  }
}

class _CanvasScenePainter extends CustomPainter {
  final ui.Image? image;
  final double devicePixelRatio;
  _CanvasScenePainter({required this.image, required this.devicePixelRatio});

  @override
  void paint(Canvas canvas, Size size) {
    if (image != null) {
      final exact1to1 = image!.width == (size.width * devicePixelRatio).round() &&
          image!.height == (size.height * devicePixelRatio).round();
      final src = Rect.fromLTWH(
        0,
        0,
        image!.width.toDouble(),
        image!.height.toDouble(),
      );
      canvas.drawImageRect(
        image!,
        src,
        Offset.zero & size,
        Paint()..filterQuality = exact1to1 ? FilterQuality.none : FilterQuality.low,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _CanvasScenePainter oldDelegate) =>
      oldDelegate.image != image || oldDelegate.devicePixelRatio != devicePixelRatio;
}

class _LiveOverlayPainter extends CustomPainter {
  final LivePreviewStroke? liveStroke;
  final List<LivePreviewStroke> pendingStrokes;
  final Offset? hoverPos;
  final double hoverRadius;
  final bool isEraser;
  final bool isLaser;
  final int version;

  _LiveOverlayPainter({
    required this.liveStroke,
    required this.pendingStrokes,
    required this.hoverPos,
    required this.hoverRadius,
    required this.isEraser,
    required this.isLaser,
    required this.version,
  });

  @override
  void paint(Canvas canvas, Size size) {
    for (final pending in pendingStrokes) {
      _paintStroke(canvas, pending);
    }
    if (liveStroke != null && liveStroke!.pointCount >= 1) {
      _paintStroke(canvas, liveStroke!);
    }

    if (hoverPos != null) {
      final ringColor = isEraser
          ? const Color(0xFFD33240)
          : (isLaser ? const Color(0xFFEF4444) : const Color(0xFF5A5F6E));
      canvas.drawCircle(
        hoverPos!,
        hoverRadius,
        Paint()
          ..color = ringColor.withValues(alpha: 0.72)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.4,
      );
    }
  }

  void _paintStroke(Canvas canvas, LivePreviewStroke stroke) {
    if (stroke.pointCount < 1) return;
    final pts = stroke.modeledPoints;
    if (pts != null && pts.length >= 3) {
      if (stroke.isHighlighter) {
        final path = Path()..moveTo(pts[0], pts[1]);
        for (var i = 3; i + 2 < pts.length; i += 3) {
          path.lineTo(pts[i], pts[i + 1]);
        }
        canvas.drawPath(
          path,
          Paint()
            ..color = stroke.color.withValues(alpha: 0.35)
            ..style = PaintingStyle.stroke
            ..strokeWidth = pts[2]
            ..strokeCap = StrokeCap.square
            ..strokeJoin = StrokeJoin.round,
        );
      } else if (pts.length < 6) {
        canvas.drawCircle(
          Offset(pts[0], pts[1]),
          pts[2] * 0.5,
          Paint()
            ..color = stroke.color
            ..style = PaintingStyle.fill,
        );
      } else {
        // Render smooth variable-width quads via GPU ui.Vertices (zero CPU Path tessellation)
        var vertices = stroke.cachedVertices;
        if (vertices == null) {
          final n = pts.length ~/ 3;
          // Pre-allocate max 6 vertices (12 floats) per segment + 6-triangle end cap per joint
          final maxFloats = (n - 1) * 12 + n * 18;
          final raw = Float32List(maxFloats);
          var ptr = 0;

          var prevX = pts[0];
          var prevY = pts[1];
          var prevR = math.max(0.25, pts[2] * 0.5);
          var prevPosX = prevX;
          var prevPosY = prevY;
          var prevNegX = prevX;
          var prevNegY = prevY;
          var hasPrevEdge = false;

          for (var i = 1; i < n; i++) {
            final idx = i * 3;
            final x = pts[idx];
            final y = pts[idx + 1];
            final r = math.max(0.25, pts[idx + 2] * 0.5);
            final dx = x - prevX;
            final dy = y - prevY;
            final len = math.sqrt(dx * dx + dy * dy);
            if (len < 0.15 && i < n - 1) {
              continue;
            }
            if (len < 1e-3) {
              continue;
            }
            final nx = -dy / len;
            final ny = dx / len;

            final p0PosX = prevX + nx * prevR;
            final p0PosY = prevY + ny * prevR;
            final p0NegX = prevX - nx * prevR;
            final p0NegY = prevY - ny * prevR;

            final p1PosX = x + nx * r;
            final p1PosY = y + ny * r;
            final p1NegX = x - nx * r;
            final p1NegY = y - ny * r;

            // Fill miter/bevel gap at joint between consecutive segments
            if (hasPrevEdge) {
              raw[ptr++] = prevX;
              raw[ptr++] = prevY;
              raw[ptr++] = prevPosX;
              raw[ptr++] = prevPosY;
              raw[ptr++] = p0PosX;
              raw[ptr++] = p0PosY;

              raw[ptr++] = prevX;
              raw[ptr++] = prevY;
              raw[ptr++] = p0NegX;
              raw[ptr++] = p0NegY;
              raw[ptr++] = prevNegX;
              raw[ptr++] = prevNegY;
            }

            // Quad = 2 triangles
            raw[ptr++] = p0PosX;
            raw[ptr++] = p0PosY;
            raw[ptr++] = p1PosX;
            raw[ptr++] = p1PosY;
            raw[ptr++] = p1NegX;
            raw[ptr++] = p1NegY;

            raw[ptr++] = p0PosX;
            raw[ptr++] = p0PosY;
            raw[ptr++] = p1NegX;
            raw[ptr++] = p1NegY;
            raw[ptr++] = p0NegX;
            raw[ptr++] = p0NegY;

            prevX = x;
            prevY = y;
            prevR = r;
            prevPosX = p1PosX;
            prevPosY = p1PosY;
            prevNegX = p1NegX;
            prevNegY = p1NegY;
            hasPrevEdge = true;
          }

          if (ptr >= 6) {
            vertices = ui.Vertices.raw(
              ui.VertexMode.triangles,
              Float32List.sublistView(raw, 0, ptr),
            );
            stroke.cachedVertices = vertices;
          }
        }

        final fillPaint = Paint()
          ..color = stroke.color
          ..style = PaintingStyle.fill
          ..isAntiAlias = true;
        if (vertices != null) {
          canvas.drawVertices(vertices, BlendMode.srcOver, fillPaint);
        }
        // Smooth round start & end caps
        canvas.drawCircle(Offset(pts[0], pts[1]), math.max(0.25, pts[2] * 0.5), fillPaint);
        final lastIdx = (pts.length ~/ 3 - 1) * 3;
        canvas.drawCircle(
          Offset(pts[lastIdx], pts[lastIdx + 1]),
          math.max(0.25, pts[lastIdx + 2] * 0.5),
          fillPaint,
        );
      }
    } else {
      final paint = Paint()
        ..color = stroke.isHighlighter
            ? stroke.color.withValues(alpha: 0.35)
            : stroke.color
        ..style = PaintingStyle.stroke
        ..strokeWidth = stroke.width
        ..strokeCap = stroke.isHighlighter ? StrokeCap.square : StrokeCap.round
        ..strokeJoin = StrokeJoin.round;
      canvas.drawPath(stroke.path, paint);
    }
  }

  @override
  bool shouldRepaint(covariant _LiveOverlayPainter oldDelegate) =>
      oldDelegate.version != version;
}

class _DocumentTabChip extends StatefulWidget {
  final TabModel tab;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  final VoidCallback onClose;
  const _DocumentTabChip({
    required this.tab,
    required this.tokens,
    required this.onTap,
    required this.onClose,
  });

  @override
  State<_DocumentTabChip> createState() => _DocumentTabChipState();
}

class _DocumentTabChipState extends State<_DocumentTabChip> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final active = widget.tab.active;
    final bg = active
        ? (t.isDark ? t.accent.withValues(alpha: 0.85) : t.selection)
        : (_hovered ? t.hover : Colors.transparent);
    final fg = active
        ? (t.isDark ? Colors.white : t.accent)
        : t.textSecondary;

    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: Container(
          height: 32,
          margin: const EdgeInsets.only(right: 6),
          padding: const EdgeInsets.symmetric(horizontal: 12),
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(8),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              LucideIcon(
                widget.tab.isPdf ? MiIcon.fileText : MiIcon.pen,
                size: 13.5,
                color: fg,
              ),
              const SizedBox(width: 6),
              ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 165),
                child: Text(
                  widget.tab.title,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    color: fg,
                    fontSize: 12.5,
                    fontWeight: active ? FontWeight.w600 : FontWeight.w500,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              GestureDetector(
                onTap: widget.onClose,
                child: LucideIcon(MiIcon.close, size: 13, color: fg),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _PrimaryPenButton extends StatelessWidget {
  final String activeTool;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _PrimaryPenButton({
    required this.activeTool,
    required this.tokens,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    final isPen = activeTool == 'fountain' || activeTool == 'ballpoint' || activeTool == 'pencil';
    final icon = switch (activeTool) {
      'ballpoint' => MiIcon.ballpoint,
      'pencil' => MiIcon.pencil,
      _ => MiIcon.pen,
    };
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        onTap: onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 150),
          width: 36,
          height: 32,
          decoration: BoxDecoration(
            color: isPen ? tokens.accent : Colors.transparent,
            borderRadius: BorderRadius.circular(8),
          ),
          alignment: Alignment.center,
          child: LucideIcon(
            icon,
            size: 17,
            color: isPen ? Colors.white : tokens.textPrimary,
          ),
        ),
      ),
    );
  }
}

class _ColorSwatchDot extends StatelessWidget {
  final Color color;
  final bool active;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _ColorSwatchDot({
    required this.color,
    required this.active,
    required this.tokens,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        onTap: onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 150),
          width: 24,
          height: 24,
          margin: const EdgeInsets.symmetric(horizontal: 3),
          padding: const EdgeInsets.all(2.5),
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            border: Border.all(
              color: active ? tokens.textPrimary : Colors.transparent,
              width: 1.6,
            ),
          ),
          child: DecoratedBox(
            decoration: BoxDecoration(
              color: color,
              shape: BoxShape.circle,
              border: Border.all(color: tokens.border, width: 0.8),
            ),
          ),
        ),
      ),
    );
  }
}

class _StrokePreviewWavePainter extends CustomPainter {
  final Color color;
  final double width;
  _StrokePreviewWavePainter(this.color, this.width);

  @override
  void paint(Canvas canvas, Size size) {
    final path = Path()
      ..moveTo(0, size.height * 0.65)
      ..cubicTo(
        size.width * 0.30,
        0,
        size.width * 0.65,
        size.height,
        size.width,
        size.height * 0.35,
      );
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = (width * 0.55).clamp(1.2, 4.2)
        ..strokeCap = StrokeCap.round,
    );
  }

  @override
  bool shouldRepaint(covariant _StrokePreviewWavePainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.width != width;
}

class _PillDropdown extends StatelessWidget {
  final String label;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _PillDropdown({required this.label, required this.tokens, required this.onTap});

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        onTap: onTap,
        child: Container(
          height: 28,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          decoration: BoxDecoration(
            color: tokens.surface,
            borderRadius: BorderRadius.circular(7),
            border: Border.all(color: tokens.border),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                label,
                style: TextStyle(
                  color: tokens.textPrimary,
                  fontSize: 12,
                  fontWeight: FontWeight.w500,
                ),
              ),
              const SizedBox(width: 4),
              LucideIcon(MiIcon.chevronDown, size: 14, color: tokens.textSecondary),
            ],
          ),
        ),
      ),
    );
  }
}

class _ToolbarDivider extends StatelessWidget {
  final MiNoteTokens tokens;
  const _ToolbarDivider({required this.tokens});

  @override
  Widget build(BuildContext context) {
    return Container(
      width: 1,
      height: 22,
      margin: const EdgeInsets.symmetric(horizontal: 8),
      color: tokens.border,
    );
  }
}

class _EditorLeftDrawer extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final TextEditingController searchCtrl;
  const _EditorLeftDrawer({
    required this.controller,
    required this.tokens,
    required this.searchCtrl,
  });

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    return Column(
      children: [
        // Drawer Header
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 10, 8, 8),
          child: Row(
            children: [
              Text(
                switch (c.editorSidebarTab) {
                  'bookmarks' => 'Bookmarks',
                  'outline' => 'Outline',
                  'search' => 'Search PDF',
                  _ => 'Pages',
                },
                style: TextStyle(
                  color: t.textPrimary,
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                ),
              ),
              const Spacer(),
              if (c.editorSidebarTab == 'pages') ...[
                AnimatedIconBtn(
                  lucideIcon: MiIcon.plusCircle,
                  tokens: t,
                  size: 24,
                  tooltip: 'Add Bookmark',
                  onTap: () => c.dispatch({'cmd': 'toggle_bookmark', 'index': c.currentPage}),
                ),
                AnimatedIconBtn(
                  lucideIcon: MiIcon.plus,
                  tokens: t,
                  size: 24,
                  tooltip: 'Insert Blank Page',
                  onTap: () => c.dispatch({'cmd': 'insert_blank_page'}, refreshThumbs: true),
                ),
              ],
            ],
          ),
        ),
        Expanded(
          child: ListenableBuilder(
            listenable: c.thumbsNotifier,
            builder: (context, _) => AnimatedSwitcher(
              duration: const Duration(milliseconds: 160),
              child: switch (c.editorSidebarTab) {
                'outline' => _buildOutline(c, t),
                'search' => _buildSearch(c, t),
                _ => _buildPagesList(c, t, onlyBookmarks: c.editorSidebarTab == 'bookmarks'),
              },
            ),
          ),
        ),
        // Bottom Page Stepper "< 1 / N >"
        Container(
          height: 36,
          decoration: BoxDecoration(border: Border(top: BorderSide(color: t.border))),
          child: Row(
            mainAxisAlignment: MainAxisAlignment.spaceEvenly,
            children: [
              AnimatedIconBtn(
                lucideIcon: MiIcon.chevronLeft,
                tokens: t,
                size: 28,
                enabled: c.currentPage > 0,
                onTap: () => c.dispatch({'cmd': 'go_to_page', 'index': c.currentPage - 1}),
              ),
              Text(
                '${c.currentPage + 1} / ${c.pageCount}',
                style: TextStyle(
                  color: t.textPrimary,
                  fontSize: 12,
                  fontWeight: FontWeight.w500,
                ),
              ),
              AnimatedIconBtn(
                lucideIcon: MiIcon.chevronRight,
                tokens: t,
                size: 28,
                enabled: c.currentPage + 1 < c.pageCount,
                onTap: () => c.dispatch({'cmd': 'go_to_page', 'index': c.currentPage + 1}),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _buildPagesList(MiNoteController c, MiNoteTokens t, {required bool onlyBookmarks}) {
    final list = onlyBookmarks
        ? c.pagesMeta.where((p) => p.bookmarked).toList()
        : c.pagesMeta;
    if (list.isEmpty) {
      return Center(
        child: Text(
          'No bookmarked pages',
          style: TextStyle(color: t.textSecondary, fontSize: 12),
        ),
      );
    }
    return ListView.builder(
      key: ValueKey('pages_$onlyBookmarks'),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 4),
      itemCount: list.length,
      itemBuilder: (context, idx) {
        final p = list[idx];
        final active = p.index == c.currentPage;
        final thumb = c.pageThumbs[p.index];
        return Padding(
          padding: const EdgeInsets.only(bottom: 12),
          child: GestureDetector(
            onTap: () => c.dispatch({'cmd': 'go_to_page', 'index': p.index}),
            child: Column(
              children: [
                Container(
                  height: 86,
                  width: 132,
                  decoration: BoxDecoration(
                    color: Colors.white,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(
                      color: active ? t.accent : t.border,
                      width: active ? 2.2 : 1,
                    ),
                    boxShadow: [
                      BoxShadow(
                        color: Colors.black.withValues(alpha: t.isDark ? 0.25 : 0.06),
                        blurRadius: 6,
                        offset: const Offset(0, 2),
                      ),
                    ],
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: Stack(
                    children: [
                      Positioned.fill(
                        child: thumb != null
                            ? RawImage(image: thumb, fit: BoxFit.contain)
                            : Container(color: Colors.white),
                      ),
                      if (p.bookmarked)
                        Positioned(
                          right: 4,
                          top: 4,
                          child: GestureDetector(
                            onTap: () => c.dispatch({'cmd': 'toggle_bookmark', 'index': p.index}),
                            child: Icon(
                              Icons.bookmark_rounded,
                              size: 14,
                              color: t.accent,
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
                const SizedBox(height: 4),
                Text(
                  p.label,
                  style: TextStyle(
                    color: active ? t.accent : t.textSecondary,
                    fontSize: 11.5,
                    fontWeight: active ? FontWeight.w700 : FontWeight.w500,
                  ),
                ),
              ],
            ),
          ),
        );
      },
    );
  }

  Widget _buildOutline(MiNoteController c, MiNoteTokens t) {
    if (c.outline.isEmpty) {
      return Center(
        child: Text('No outline entries', style: TextStyle(color: t.textSecondary, fontSize: 12)),
      );
    }
    return ListView.builder(
      key: const ValueKey('outline'),
      padding: const EdgeInsets.symmetric(horizontal: 8),
      itemCount: c.outline.length,
      itemBuilder: (context, idx) {
        final item = c.outline[idx];
        return ListTile(
          dense: true,
          contentPadding: EdgeInsets.only(left: 8.0 + item.indent * 12.0, right: 8),
          title: Text(
            item.title,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(color: t.textPrimary, fontSize: 12),
          ),
          onTap: item.pageIndex >= 0
              ? () => c.dispatch({'cmd': 'go_to_page', 'index': item.pageIndex})
              : null,
        );
      },
    );
  }

  Widget _buildSearch(MiNoteController c, MiNoteTokens t) {
    return Padding(
      key: const ValueKey('search'),
      padding: const EdgeInsets.all(10),
      child: Column(
        children: [
          TextField(
            controller: searchCtrl,
            style: TextStyle(color: t.textPrimary, fontSize: 12.5),
            decoration: InputDecoration(
              hintText: 'Find text in PDF...',
              hintStyle: TextStyle(color: t.textSecondary, fontSize: 12.5),
              filled: true,
              fillColor: t.surface,
              isDense: true,
              border: OutlineInputBorder(
                borderRadius: BorderRadius.circular(8),
                borderSide: BorderSide(color: t.border),
              ),
              suffixIcon: IconButton(
                icon: Icon(Icons.search_rounded, size: 17, color: t.accent),
                onPressed: () => c.dispatch({'cmd': 'search_pdf', 'query': searchCtrl.text}),
              ),
            ),
            onSubmitted: (q) => c.dispatch({'cmd': 'search_pdf', 'query': q}),
          ),
          const SizedBox(height: 8),
          if (c.activeIsPdf)
            Row(
              children: [
                Expanded(
                  child: OutlinedButton(
                    onPressed: () => c.dispatch({'cmd': 'merge_pdf'}),
                    child: Text('Merge', style: TextStyle(color: t.textPrimary, fontSize: 11.5)),
                  ),
                ),
                const SizedBox(width: 6),
                Expanded(
                  child: OutlinedButton(
                    onPressed: () => c.dispatch({'cmd': 'split_pdf'}),
                    child: Text('Split', style: TextStyle(color: t.textPrimary, fontSize: 11.5)),
                  ),
                ),
              ],
            ),
          const SizedBox(height: 8),
          Expanded(
            child: ListView.builder(
              itemCount: c.searchHits.length,
              itemBuilder: (context, idx) {
                final hit = c.searchHits[idx];
                return InkWell(
                  onTap: () => c.dispatch({'cmd': 'go_to_page', 'index': hit.pageIndex}),
                  child: Container(
                    margin: const EdgeInsets.only(bottom: 6),
                    padding: const EdgeInsets.all(8),
                    decoration: BoxDecoration(
                      color: t.surface,
                      borderRadius: BorderRadius.circular(8),
                      border: Border.all(color: t.border),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          'Page ${hit.pageIndex + 1}',
                          style: TextStyle(
                            color: t.accent,
                            fontSize: 11,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                        const SizedBox(height: 2),
                        Text(
                          hit.snippet,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(color: t.textPrimary, fontSize: 11.5),
                        ),
                      ],
                    ),
                  ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }
}

class _PenFamilyFlyout extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final VoidCallback onPicked;
  const _PenFamilyFlyout({
    required this.controller,
    required this.tokens,
    required this.onPicked,
  });

  @override
  Widget build(BuildContext context) {
    final t = tokens;
    return _FlyoutCard(
      tokens: t,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final item in [
            ('fountain', 'Fountain Pen (Pressure)'),
            ('ballpoint', 'Ballpoint Pen'),
            ('pencil', 'Pencil (Tilt Texture)'),
          ])
            _FlyoutRow(
              label: item.$2,
              active: controller.activeTool == item.$1,
              tokens: t,
              onTap: () {
                controller.dispatch({'cmd': 'select_tool', 'tool': item.$1});
                onPicked();
              },
            ),
        ],
      ),
    );
  }
}

class _StrokeWidthFlyout extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final VoidCallback onPicked;
  const _StrokeWidthFlyout({
    required this.controller,
    required this.tokens,
    required this.onPicked,
  });

  @override
  Widget build(BuildContext context) {
    return _FlyoutCard(
      tokens: tokens,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final w in [1.5, 3.0, 5.5, 9.0, 12.0])
            _FlyoutRow(
              label: '${w.toStringAsFixed(1)} px',
              active: (controller.strokeWidthPt - w).abs() < 0.2,
              tokens: tokens,
              onTap: () {
                controller.dispatch({'cmd': 'set_stroke_width', 'width': w});
                onPicked();
              },
            ),
        ],
      ),
    );
  }
}

class _MoreToolsFlyout extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final VoidCallback onClose;
  const _MoreToolsFlyout({
    required this.controller,
    required this.tokens,
    required this.onClose,
  });

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    return _FlyoutCard(
      tokens: t,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxHeight: 460),
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              _FlyoutRow(
                label: c.rulerVisible ? 'Hide Ruler' : 'Show Ruler',
                active: c.rulerVisible,
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'select_tool', 'tool': 'ruler'});
                  onClose();
                },
              ),
              _FlyoutRow(
                label: 'Tape Tool (Study Recall)',
                active: c.activeTool == 'tape',
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'select_tool', 'tool': 'tape'});
                  onClose();
                },
              ),
              _FlyoutRow(
                label: 'Laser Pointer',
                active: c.activeTool == 'laser',
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'select_tool', 'tool': 'laser'});
                  onClose();
                },
              ),
              _FlyoutRow(
                label: 'Whole Stroke Eraser',
                active: c.activeTool == 'whole_eraser',
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'select_tool', 'tool': 'whole_eraser'});
                  onClose();
                },
              ),
              if (c.activeTool == 'lasso')
                _FlyoutRow(
                  label: 'Delete Selected (Del)',
                  active: false,
                  tokens: t,
                  onTap: () {
                    c.dispatch({'cmd': 'delete_selection'});
                    onClose();
                  },
                ),
              Divider(color: t.border, height: 8),
              _FlyoutRow(
                label: 'Draw 2D Axes (Drag)',
                active: c.activeTool == 'shape' && c.activeShapeKind == 'coord_2d',
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'select_shape_tool', 'kind': 'coord_2d'});
                  onClose();
                },
              ),
              _FlyoutRow(
                label: 'Draw Math Grid (Drag)',
                active: c.activeTool == 'shape' && c.activeShapeKind == 'grid',
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'select_shape_tool', 'kind': 'grid'});
                  onClose();
                },
              ),
              for (final sh in const [
                ('rectangle', 'Draw Rectangle (Drag)'),
                ('rounded_rect', 'Draw Rounded Rect (Drag)'),
                ('ellipse', 'Draw Ellipse (Drag)'),
                ('triangle', 'Draw Triangle (Drag)'),
                ('diamond', 'Draw Diamond (Drag)'),
                ('elbow_arrow', 'Draw Elbow Connector (Drag)'),
                ('curved_arrow', 'Draw Curved Connector (Drag)'),
                ('line', 'Draw Line (Drag)'),
                ('arrow', 'Draw Arrow (Drag)'),
              ])
                _FlyoutRow(
                  label: sh.$2,
                  active: c.activeTool == 'shape' && c.activeShapeKind == sh.$1,
                  tokens: t,
                  onTap: () {
                    c.dispatch({'cmd': 'select_shape_tool', 'kind': sh.$1});
                    onClose();
                  },
                ),
              _FlyoutRow(
                label: 'Auto Smart Shape',
                active: c.activeTool == 'smart_shape',
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'select_tool', 'tool': 'smart_shape'});
                  onClose();
                },
              ),
              Divider(color: t.border, height: 8),
              _FlyoutRow(
                label: 'Layout: ${c.layoutMode}',
                active: false,
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'cycle_layout'});
                  onClose();
                },
              ),
              _FlyoutRow(
                label: c.showGaps ? 'Gaps: Shown (Click to Join)' : 'Gaps: Joined',
                active: !c.showGaps,
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'toggle_gaps'});
                  onClose();
                },
              ),
              if (c.activeIsPdf)
                _FlyoutRow(
                  label: 'PDF Reading Mode: ${c.readingMode}',
                  active: c.readingMode != 'original',
                  tokens: t,
                  onTap: () {
                    c.dispatch({'cmd': 'cycle_reading_mode'});
                    onClose();
                  },
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class _AddColorBtn extends StatefulWidget {
  final MiNoteTokens tokens;
  final bool active;
  final VoidCallback onTap;
  const _AddColorBtn({required this.tokens, required this.active, required this.onTap});

  @override
  State<_AddColorBtn> createState() => _AddColorBtnState();
}

class _AddColorBtnState extends State<_AddColorBtn> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: Container(
          width: 24,
          height: 24,
          margin: const EdgeInsets.only(left: 4),
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: widget.active ? t.selection : (_hovered ? t.hover : Colors.transparent),
            border: Border.all(color: widget.active ? t.accent : t.border),
          ),
          alignment: Alignment.center,
          child: LucideIcon(MiIcon.plus, size: 14, color: t.textSecondary),
        ),
      ),
    );
  }
}

class _TuneDropdownBtn extends StatefulWidget {
  final MiNoteTokens tokens;
  final String tooltip;
  final VoidCallback onTap;
  const _TuneDropdownBtn({
    required this.tokens,
    required this.tooltip,
    required this.onTap,
  });

  @override
  State<_TuneDropdownBtn> createState() => _TuneDropdownBtnState();
}

class _TuneDropdownBtnState extends State<_TuneDropdownBtn> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    return Tooltip(
      message: widget.tooltip,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: Container(
            height: 28,
            padding: const EdgeInsets.symmetric(horizontal: 8),
            decoration: BoxDecoration(
              color: _hovered ? t.hover : t.surface,
              borderRadius: BorderRadius.circular(7),
              border: Border.all(color: t.border),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                LucideIcon(MiIcon.sliders, size: 14, color: t.textSecondary),
                const SizedBox(width: 4),
                LucideIcon(MiIcon.chevronDown, size: 13, color: t.textSecondary),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _ColorPaletteFlyout extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final VoidCallback onClose;
  const _ColorPaletteFlyout({
    required this.controller,
    required this.tokens,
    required this.onClose,
  });

  @override
  Widget build(BuildContext context) {
    return _FlyoutCard(
      tokens: tokens,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
            child: Text(
              'Ink Color Presets',
              style: TextStyle(
                color: tokens.textSecondary,
                fontSize: 11.5,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          const SizedBox(height: 4),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              for (var i = 0; i < kInkPalette.length; i++)
                _ColorSwatchDot(
                  color: i == 0 ? const Color(0xFF161618) : kInkPalette[i],
                  active: controller.activeColorIndex == i,
                  tokens: tokens,
                  onTap: () {
                    controller.dispatch({'cmd': 'select_color', 'index': i});
                    onClose();
                  },
                ),
            ],
          ),
        ],
      ),
    );
  }
}

class _FlyoutCard extends StatelessWidget {
  final MiNoteTokens tokens;
  final Widget child;
  const _FlyoutCard({required this.tokens, required this.child});

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: Container(
        width: 220,
        padding: const EdgeInsets.all(6),
        decoration: BoxDecoration(
          color: tokens.surface,
          borderRadius: BorderRadius.circular(12),
          border: Border.all(color: tokens.border),
          boxShadow: [
            BoxShadow(
              color: Colors.black.withValues(alpha: tokens.isDark ? 0.45 : 0.14),
              blurRadius: 18,
              offset: const Offset(0, 8),
            ),
          ],
        ),
        child: child,
      ),
    );
  }
}

class _FlyoutRow extends StatelessWidget {
  final String label;
  final bool active;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _FlyoutRow({
    required this.label,
    required this.active,
    required this.tokens,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return InkWell(
      borderRadius: BorderRadius.circular(8),
      onTap: onTap,
      child: Container(
        width: double.infinity,
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
        decoration: BoxDecoration(
          color: active ? tokens.selection : Colors.transparent,
          borderRadius: BorderRadius.circular(8),
        ),
        child: Text(
          label,
          style: TextStyle(
            color: active ? tokens.accent : tokens.textPrimary,
            fontSize: 12.5,
            fontWeight: active ? FontWeight.w600 : FontWeight.w400,
          ),
        ),
      ),
    );
  }
}
