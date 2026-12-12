import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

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
  final LayerLink _penLink = LayerLink();
  final LayerLink _widthLink = LayerLink();
  final LayerLink _colorLink = LayerLink();
  final LayerLink _moreLink = LayerLink();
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
                : MiNoteBrowserTabStrip(
                    tokens: t,
                    tabs: c.openTabs,
                    homeActive: false,
                    onHomeTap: () => c.dispatch({'cmd': 'go_home'}),
                    onSwitchTab: (id) => c.dispatch({'cmd': 'switch_tab', 'id': id}),
                    onCloseTab: (id) => c.dispatch({'cmd': 'close_tab', 'id': id}),
                    onNewTab: () => c.dispatch({'cmd': 'create_new', 'kind': 'notebook'}),
                    onRenameTab: (id, title) => c.dispatch({
                      'cmd': 'rename_document',
                      'id': id,
                      'title': title,
                    }),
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
                      final leftItems = <Widget>[
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.panelLeft,
                          tokens: t,
                          active: c.editorDrawerOpen,
                          tooltip: 'Toggle Left Drawer',
                          onTap: c.toggleEditorDrawer,
                        ),
                        const SizedBox(width: 2),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.search,
                          tokens: t,
                          active: c.editorDrawerOpen && c.editorSidebarTab == 'search',
                          tooltip: 'Search Document',
                          onTap: () => c.setEditorSidebarTab('search'),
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
                      ];

                      final centerItems = <Widget>[
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.hand,
                          tokens: t,
                          active: c.activeTool == 'hand',
                          tooltip: 'Hand (Pan)',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'hand'}),
                        ),
                        const SizedBox(width: 2),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.lasso,
                          tokens: t,
                          active: c.activeTool == 'lasso',
                          tooltip: 'Lasso Selection',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'lasso'}),
                        ),
                        const SizedBox(width: 2),
                        CompositedTransformTarget(
                          link: _penLink,
                          child: _PrimaryPenButton(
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
                        ),
                        const SizedBox(width: 2),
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
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.type,
                          tokens: t,
                          active: c.activeTool == 'text',
                          tooltip: 'Text Tool (IME)',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'text'}),
                        ),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.image,
                          tokens: t,
                          active: c.activeTool == 'image',
                          tooltip: 'Image Tool',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'image'}),
                        ),
                        Tooltip(
                          message: 'Shapes & Connectors',
                          child: InkWell(
                            borderRadius: BorderRadius.circular(10),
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
                                borderRadius: BorderRadius.circular(10),
                              ),
                              child: ShapesToolbarIcon(
                                color: (c.activeTool == 'shape' || c.activeTool == 'smart_shape')
                                    ? t.accent
                                    : t.textPrimary,
                              ),
                            ),
                          ),
                        ),
                        _ExtraToolIconBtn(
                          glyph: _ExtraToolGlyph.tape,
                          active: c.activeTool == 'tape',
                          tokens: t,
                          tooltip: 'Tape Tool (Study Recall)',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'tape'}),
                        ),
                        _ExtraToolIconBtn(
                          glyph: _ExtraToolGlyph.laser,
                          active: c.activeTool == 'laser',
                          tokens: t,
                          tooltip: 'Laser Pointer',
                          onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'laser'}),
                        ),
                        _ToolbarDivider(tokens: t),
                        CompositedTransformTarget(
                          link: _colorLink,
                          child: _ActiveColorButton(
                            color: kInkPalette[c.activeColorIndex],
                            open: _showColorFlyout,
                            tokens: t,
                            onTap: () => setState(() {
                              _showColorFlyout = !_showColorFlyout;
                              _showPenFlyout = false;
                              _showMoreTools = false;
                              _showWidthFlyout = false;
                            }),
                          ),
                        ),
                        const SizedBox(width: 6),
                        CompositedTransformTarget(
                          link: _widthLink,
                          child: _PillDropdown(
                            label: '${c.strokeWidthPt.toStringAsFixed(1)} px',
                            tokens: t,
                            onTap: () => setState(() {
                              _showWidthFlyout = !_showWidthFlyout;
                              _showPenFlyout = false;
                              _showMoreTools = false;
                              _showColorFlyout = false;
                            }),
                          ),
                        ),
                        const SizedBox(width: 2),
                        CompositedTransformTarget(
                          link: _moreLink,
                          child: AnimatedIconBtn(
                            lucideIcon: MiIcon.moreHorizontal,
                            tokens: t,
                            active: _showMoreTools,
                            tooltip: 'Smart Shape, Ruler, Layout & Reading Mode',
                            onTap: () => setState(() {
                              _showMoreTools = !_showMoreTools;
                              _showPenFlyout = false;
                              _showWidthFlyout = false;
                              _showColorFlyout = false;
                            }),
                          ),
                        ),
                      ];

                      final rightItems = <Widget>[
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.filePlus,
                          tokens: t,
                          tooltip: 'Insert Blank Page',
                          onTap: () => c.dispatch(
                            {'cmd': 'insert_blank_page'},
                            refreshThumbs: true,
                          ),
                        ),
                        if (c.layoutMode == 'infinite') ...[
                          const SizedBox(width: 4),
                          _PillDropdown(
                            label: 'Origin',
                            tokens: t,
                            onTap: () => c.dispatch({'cmd': 'reset_viewport_origin'}),
                          ),
                        ],
                        const SizedBox(width: 4),
                        _PillDropdown(
                          label: '${c.zoomPercent}%',
                          tokens: t,
                          onTap: () => c.dispatch({'cmd': 'zoom_fit_page'}),
                        ),
                        const SizedBox(width: 4),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.layers,
                          tokens: t,
                          active: c.editorSidebarTab == 'outline',
                          tooltip: 'Layers & Outline',
                          onTap: () => c.setEditorSidebarTab('outline'),
                        ),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.maximize,
                          tokens: t,
                          tooltip: 'Focus Mode (F11)',
                          onTap: c.toggleFocusMode,
                        ),
                        const SizedBox(width: 4),
                        _TuneDropdownBtn(
                          tokens: t,
                          tooltip: 'Pen Pressure, Theme & XP-Pen Settings',
                          onTap: () => _openSettings(context),
                        ),
                      ];

                      return Container(
                        height: 46,
                        padding: const EdgeInsets.symmetric(horizontal: 10),
                        decoration: BoxDecoration(
                          color: t.sidebar,
                          border: Border(bottom: BorderSide(color: t.border)),
                        ),
                        child: constraints.maxWidth >= 1120
                            ? Row(
                                children: [
                                  Expanded(
                                    child: Align(
                                      alignment: Alignment.centerLeft,
                                      child: Row(
                                        mainAxisSize: MainAxisSize.min,
                                        children: leftItems,
                                      ),
                                    ),
                                  ),
                                  Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: centerItems,
                                  ),
                                  Expanded(
                                    child: Align(
                                      alignment: Alignment.centerRight,
                                      child: Row(
                                        mainAxisSize: MainAxisSize.min,
                                        children: rightItems,
                                      ),
                                    ),
                                  ),
                                ],
                              )
                            : SingleChildScrollView(
                                scrollDirection: Axis.horizontal,
                                child: Row(
                                  children: [
                                    ...leftItems,
                                    _ToolbarDivider(tokens: t),
                                    ...centerItems,
                                    _ToolbarDivider(tokens: t),
                                    ...rightItems,
                                  ],
                                ),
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

                // Floating Tool Popovers anchored accurately to their toolbar triggers
                if (_showPenFlyout)
                  Positioned(
                    left: 0,
                    top: 0,
                    child: CompositedTransformFollower(
                      link: _penLink,
                      targetAnchor: Alignment.bottomCenter,
                      followerAnchor: Alignment.topCenter,
                      offset: const Offset(0, 6),
                      showWhenUnlinked: false,
                      child: _PenFamilyFlyout(
                        controller: c,
                        tokens: t,
                        onPicked: () => setState(() => _showPenFlyout = false),
                      ),
                    ),
                  ),
                if (_showWidthFlyout)
                  Positioned(
                    left: 0,
                    top: 0,
                    child: CompositedTransformFollower(
                      link: _widthLink,
                      targetAnchor: Alignment.bottomCenter,
                      followerAnchor: Alignment.topCenter,
                      offset: const Offset(0, 6),
                      showWhenUnlinked: false,
                      child: _StrokeWidthFlyout(
                        controller: c,
                        tokens: t,
                        onPicked: () => setState(() => _showWidthFlyout = false),
                      ),
                    ),
                  ),
                if (_showMoreTools)
                  Positioned(
                    left: 0,
                    top: 0,
                    child: CompositedTransformFollower(
                      link: _moreLink,
                      targetAnchor: Alignment.bottomCenter,
                      followerAnchor: Alignment.topCenter,
                      offset: const Offset(0, 6),
                      showWhenUnlinked: false,
                      child: _MoreToolsFlyout(
                        controller: c,
                        tokens: t,
                        onClose: () => setState(() => _showMoreTools = false),
                      ),
                    ),
                  ),
                if (_showColorFlyout)
                  Positioned(
                    left: 0,
                    top: 0,
                    child: CompositedTransformFollower(
                      link: _colorLink,
                      targetAnchor: Alignment.bottomCenter,
                      followerAnchor: Alignment.topCenter,
                      offset: const Offset(0, 6),
                      showWhenUnlinked: false,
                      child: _ColorPaletteFlyout(
                        controller: c,
                        tokens: t,
                        onClose: () => setState(() => _showColorFlyout = false),
                      ),
                    ),
                  ),
                if ((_showShapesBar || c.activeTool == 'shape') &&
                    !c.focusMode &&
                    !c.activeIsTextDoc)
                  Positioned(
                    left: 0,
                    right: 0,
                    top: 8,
                    child: Align(
                      alignment: Alignment.topCenter,
                      child: ShapesFloatingPill(
                        controller: c,
                        tokens: t,
                        onOpenMoreShapes: () => setState(() => _showMoreTools = true),
                      ),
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
      t == 'fountain' || t == 'ballpoint' || t == 'pencil' || t == 'brush';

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
