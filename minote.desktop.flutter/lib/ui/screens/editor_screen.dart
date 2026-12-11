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

part 'editor/editor_painters.dart';
part 'editor/editor_drawer.dart';
part 'editor/editor_toolbar_items.dart';
part 'editor/editor_flyouts.dart';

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
                                'MiNotes',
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
