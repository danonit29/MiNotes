import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';
import '../dialogs/export_image_dialog.dart';
import '../dialogs/settings_dialog.dart';
import '../widgets/contextual_pills.dart';
import '../widgets/lucide_icons.dart';
import '../widgets/shapes_floating_pill.dart';
import '../widgets/text_box_overlay.dart';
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
  final GlobalKey _canvasViewportKey = GlobalKey();
  final LayerLink _moreLink = LayerLink();
  final LayerLink _exportLink = LayerLink();
  DateTime? _lastCanvasTapAt;
  Offset? _lastCanvasTapPos;
  String? _syncedTextDocId;
  bool _showMoreTools = false;
  bool _showColorFlyout = false;
  bool _showExportFlyout = false;
  bool _exportDialogOpen = false;
  bool _settingsModalOpen = false;
  bool _toastVisible = false;
  String _toastMessage = '';
  bool _toastIsError = false;
  Timer? _toastTimer;
  double _lastMeasuredCanvasW = 0.0;
  double _lastMeasuredCanvasH = 0.0;

  @override
  void initState() {
    super.initState();
    widget.controller.toastNotifier.addListener(_onToastEvent);
    widget.controller.exportMenuNotifier.addListener(_onToggleExportMenu);
  }

  void _onToastEvent() {
    if (!mounted) return;
    final c = widget.controller;
    _toastTimer?.cancel();
    setState(() {
      _toastMessage = c.statusMessage;
      _toastIsError = c.statusIsError;
      _toastVisible = true;
    });
    _toastTimer = Timer(Duration(milliseconds: c.statusIsError ? 4200 : 2800), () {
      if (!mounted) return;
      setState(() => _toastVisible = false);
    });
  }

  void _onToggleExportMenu() {
    if (!mounted) return;
    final c = widget.controller;
    if (c.focusMode || _settingsModalOpen || _exportDialogOpen) return;
    setState(() {
      _showExportFlyout = !_showExportFlyout;
      if (_showExportFlyout) {
        _showMoreTools = false;
        _showColorFlyout = false;
      }
    });
  }

  @override
  void dispose() {
    _toastTimer?.cancel();
    widget.controller.toastNotifier.removeListener(_onToastEvent);
    widget.controller.exportMenuNotifier.removeListener(_onToggleExportMenu);
    widget.controller.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
    _pdfSearchCtrl.dispose();
    _textDocCtrl.dispose();
    super.dispose();
  }

  void _syncHwCanvasBounds() {
    if (!mounted) return;
    final c = widget.controller;
    if (!c.inEditor ||
        c.activeIsTextDoc ||
        c.readOnly ||
        c.activeTool == 'text' ||
        _showMoreTools ||
        _showColorFlyout ||
        _showExportFlyout ||
        _exportDialogOpen ||
        c.editingText != null ||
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
                          size: 38,
                          iconSize: 22,
                          active: c.editorDrawerOpen,
                          tooltip: 'Toggle Left Drawer',
                          onTap: c.toggleEditorDrawer,
                        ),
                        const SizedBox(width: 4),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.search,
                          tokens: t,
                          size: 38,
                          iconSize: 22,
                          active: c.editorDrawerOpen && c.editorSidebarTab == 'search',
                          tooltip: 'Search Document',
                          onTap: () => c.setEditorSidebarTab('search'),
                        ),
                        const SizedBox(width: 4),
                        AnimatedIconBtn(
                          icon: c.readOnly ? Icons.lock_rounded : Icons.menu_book_rounded,
                          tokens: t,
                          size: 38,
                          iconSize: 22,
                          active: c.readOnly,
                          tooltip: c.readOnly
                              ? 'Read-Only Mode: ON (Click to Edit)'
                              : 'Read-Only Mode (Hide Tools)',
                              onTap: () {
                                setState(() {
                                  _showMoreTools = false;
                                  _showColorFlyout = false;
                                  _showExportFlyout = false;
                                });
                                c.toggleReadOnly();
                              },
                        ),
                        const SizedBox(width: 8),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.undo,
                          tokens: t,
                          size: 38,
                          iconSize: 22,
                          enabled: c.effectiveCanUndo && !c.readOnly,
                          tooltip: 'Undo (Ctrl+Z)',
                          onTap: c.undo,
                        ),
                        const SizedBox(width: 2),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.redo,
                          tokens: t,
                          size: 38,
                          iconSize: 22,
                          enabled: c.effectiveCanRedo && !c.readOnly,
                          tooltip: 'Redo (Ctrl+Y)',
                          onTap: c.redo,
                        ),
                      ];

                      final centerItems = c.readOnly
                          ? const <Widget>[]
                          : <Widget>[
                              AnimatedIconBtn(
                                lucideIcon: MiIcon.hand,
                                tokens: t,
                                size: 38,
                                iconSize: 22,
                                active: c.activeTool == 'hand',
                                tooltip: 'Hand (Pan)',
                                onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'hand'}),
                              ),
                              const SizedBox(width: 4),
                              AnimatedIconBtn(
                                lucideIcon: MiIcon.lasso,
                                tokens: t,
                                size: 38,
                                iconSize: 22,
                                active: c.activeTool == 'lasso',
                                tooltip: 'Lasso Selection',
                                onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'lasso'}),
                              ),
                              const SizedBox(width: 4),
                              _PrimaryPenButton(
                                activeTool: c.activeTool,
                                tokens: t,
                                onTap: () {
                                  setState(() {
                                    _showMoreTools = false;
                                    _showColorFlyout = false;
                                  });
                                  if (_isPenFamily(c.activeTool)) {
                                    c.toggleSubBarCollapsed();
                                  } else {
                                    c.setSubBarCollapsed(false);
                                    c.dispatch({'cmd': 'select_tool', 'tool': 'ballpoint'});
                                  }
                                },
                              ),
                              const SizedBox(width: 4),
                              AnimatedIconBtn(
                                lucideIcon: MiIcon.eraser,
                                tokens: t,
                                size: 38,
                                iconSize: 22,
                                active: c.activeTool == 'partial_eraser' ||
                                    c.activeTool == 'whole_eraser',
                                tooltip: 'Eraser (Click again to toggle sub-bar)',
                                onTap: () {
                                  if (c.activeTool == 'partial_eraser' ||
                                      c.activeTool == 'whole_eraser') {
                                    c.toggleSubBarCollapsed();
                                  } else {
                                    c.setSubBarCollapsed(false);
                                    c.dispatch({'cmd': 'select_tool', 'tool': 'partial_eraser'});
                                  }
                                },
                              ),
                              const SizedBox(width: 4),
                              AnimatedIconBtn(
                                lucideIcon: MiIcon.type,
                                tokens: t,
                                size: 38,
                                iconSize: 22,
                                active: c.activeTool == 'text',
                                tooltip: 'Text Tool',
                                onTap: () {
                                  c.commitEditingText();
                                  c.dispatch({'cmd': 'select_tool', 'tool': 'text'});
                                },
                              ),
                              const SizedBox(width: 4),
                              AnimatedIconBtn(
                                lucideIcon: MiIcon.image,
                                tokens: t,
                                size: 38,
                                iconSize: 22,
                                active: c.activeTool == 'image',
                                tooltip: 'Insert Image / SVG',
                                onTap: () => c.dispatch({'cmd': 'insert_image'}),
                              ),
                              const SizedBox(width: 4),
                              _ShapesToolButton(
                                active: c.activeTool == 'shape',
                                tokens: t,
                                onTap: () {
                                  setState(() {
                                    _showMoreTools = false;
                                    _showColorFlyout = false;
                                  });
                                  if (c.activeTool != 'shape') {
                                    c.setSubBarCollapsed(false);
                                    c.dispatch({
                                      'cmd': 'select_shape_tool',
                                      'kind': c.activeShapeKind,
                                    });
                                  } else {
                                    c.toggleSubBarCollapsed();
                                  }
                                },
                              ),
                              const SizedBox(width: 4),
                              _ExtraToolIconBtn(
                                glyph: _ExtraToolGlyph.tape,
                                active: c.activeTool == 'tape',
                                tokens: t,
                                tooltip: 'Tape Tool (Study Recall)',
                                onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'tape'}),
                              ),
                              const SizedBox(width: 4),
                              _ExtraToolIconBtn(
                                glyph: _ExtraToolGlyph.laser,
                                active: c.activeTool == 'laser',
                                tokens: t,
                                tooltip: 'Laser Pointer',
                                onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'laser'}),
                              ),
                              _ToolbarDivider(tokens: t),
                              CompositedTransformTarget(
                                link: _moreLink,
                                child: _MoreCircleButton(
                                  tokens: t,
                                  active: _showMoreTools,
                                  onTap: () => setState(() {
                                    _showMoreTools = !_showMoreTools;
                                    _showColorFlyout = false;
                                    _showExportFlyout = false;
                                  }),
                                ),
                              ),
                            ];

                      final rightItems = <Widget>[
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.filePlus,
                          tokens: t,
                          size: 38,
                          iconSize: 22,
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
                        const SizedBox(width: 6),
                        _PillDropdown(
                          label: '${c.zoomPercent}%',
                          tokens: t,
                          onTap: () => c.dispatch({'cmd': 'zoom_fit_page'}),
                        ),
                        const SizedBox(width: 6),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.layers,
                          tokens: t,
                          size: 38,
                          iconSize: 22,
                          active: c.editorSidebarTab == 'outline',
                          tooltip: 'Layers & Outline',
                          onTap: () => c.setEditorSidebarTab('outline'),
                        ),
                        const SizedBox(width: 2),
                        AnimatedIconBtn(
                          lucideIcon: MiIcon.maximize,
                          tokens: t,
                          size: 38,
                          iconSize: 22,
                          tooltip: 'Focus Mode (F11)',
                          onTap: c.toggleFocusMode,
                        ),
                        const SizedBox(width: 4),
                        CompositedTransformTarget(
                          link: _exportLink,
                          child: AnimatedIconBtn(
                            lucideIcon: MiIcon.exportDoc,
                            tokens: t,
                            size: 38,
                            iconSize: 20,
                            active: _showExportFlyout,
                            tooltip: 'Export (Ctrl+E)',
                            onTap: () => setState(() {
                              _showExportFlyout = !_showExportFlyout;
                              _showMoreTools = false;
                              _showColorFlyout = false;
                            }),
                          ),
                        ),
                        const SizedBox(width: 4),
                        _TuneDropdownBtn(
                          tokens: t,
                          tooltip: 'Pen Pressure, Theme & XP-Pen Settings',
                          onTap: () => _openSettings(context),
                        ),
                      ];

                      return Container(
                        height: 52,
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

                // Floating Tool Popovers & Contextual Floating Sub-bars
                if (_showMoreTools && !c.readOnly)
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
                if (!c.readOnly && !c.focusMode && !c.activeIsTextDoc && !c.subBarCollapsed)
                  Positioned(
                    left: 0,
                    right: 0,
                    top: 10,
                    child: Align(
                      alignment: Alignment.topCenter,
                      child: _buildContextualPill(c, t),
                    ),
                  ),
                if (_showExportFlyout && !c.focusMode)
                  Positioned.fill(
                    child: GestureDetector(
                      behavior: HitTestBehavior.translucent,
                      onTap: () => setState(() => _showExportFlyout = false),
                    ),
                  ),
                if (_showExportFlyout && !c.focusMode)
                  Positioned(
                    left: 0,
                    top: 0,
                    child: CompositedTransformFollower(
                      link: _exportLink,
                      targetAnchor: Alignment.bottomRight,
                      followerAnchor: Alignment.topRight,
                      offset: const Offset(0, 6),
                      showWhenUnlinked: false,
                      child: _ExportFlyout(
                        controller: c,
                        tokens: t,
                        onExportPdf: () {
                          setState(() => _showExportFlyout = false);
                          c.exportActiveDocument(kind: 'pdf');
                        },
                        onExportImage: () {
                          setState(() => _showExportFlyout = false);
                          _openExportImageDialog(context);
                        },
                        onExportMinote: () {
                          setState(() => _showExportFlyout = false);
                          c.exportActiveDocument(kind: 'minote');
                        },
                      ),
                    ),
                  ),
                if (_showColorFlyout && !c.readOnly)
                  Positioned(
                    left: 0,
                    right: 0,
                    top: 62,
                    child: Align(
                      alignment: Alignment.topCenter,
                      child: _ColorPaletteFlyout(
                        controller: c,
                        tokens: t,
                        onClose: () => setState(() => _showColorFlyout = false),
                      ),
                    ),
                  ),

                // Floating Export / Status Toast Pill
                Positioned(
                  right: 18,
                  bottom: 18,
                  child: IgnorePointer(
                    ignoring: !_toastVisible,
                    child: AnimatedOpacity(
                      opacity: _toastVisible ? 1.0 : 0.0,
                      duration: const Duration(milliseconds: 180),
                      curve: Curves.easeOutCubic,
                      child: AnimatedSlide(
                        offset: _toastVisible ? Offset.zero : const Offset(0, 0.25),
                        duration: const Duration(milliseconds: 180),
                        curve: Curves.easeOutCubic,
                        child: Container(
                          constraints: const BoxConstraints(maxWidth: 420),
                          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                          decoration: BoxDecoration(
                            color: _toastIsError ? const Color(0xFF991B1B) : t.surface,
                            borderRadius: BorderRadius.circular(10),
                            border: Border.all(
                              color: _toastIsError ? const Color(0xFFEF4444) : t.border,
                            ),
                            boxShadow: [
                              BoxShadow(
                                color: Colors.black.withValues(alpha: t.isDark ? 0.45 : 0.16),
                                blurRadius: 16,
                                offset: const Offset(0, 6),
                              ),
                            ],
                          ),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              LucideIcon(
                                _toastIsError ? MiIcon.alertCircle : MiIcon.check,
                                size: 16,
                                color: _toastIsError ? Colors.white : t.accent,
                              ),
                              const SizedBox(width: 8),
                              Flexible(
                                child: Text(
                                  _toastMessage,
                                  maxLines: 2,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    color: _toastIsError ? Colors.white : t.textPrimary,
                                    fontSize: 12.5,
                                    fontWeight: FontWeight.w500,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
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
            key: ValueKey('text_${c.activeDocId}'),
            controller: _textDocCtrl,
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
                  if (_showMoreTools || _showColorFlyout || _showExportFlyout) {
                    setState(() {
                      _showMoreTools = false;
                      _showColorFlyout = false;
                      _showExportFlyout = false;
                    });
                  }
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
                  if (!hadEditingText && !c.readOnly && (c.activeTool == 'hand' || c.activeTool == 'lasso')) {
                    final now = DateTime.now();
                    final isDblTap = _lastCanvasTapAt != null &&
                        _lastCanvasTapPos != null &&
                        now.difference(_lastCanvasTapAt!).inMilliseconds <= 320 &&
                        (e.localPosition - _lastCanvasTapPos!).distance <= 14.0;
                    _lastCanvasTapAt = now;
                    _lastCanvasTapPos = e.localPosition;
                    if (isDblTap) {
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

  Widget _buildContextualPill(MiNoteController c, MiNoteTokens t) {
    if (_isPenFamily(c.activeTool)) {
      return PenFloatingPill(
        controller: c,
        tokens: t,
        onOpenFullColors: () => setState(() => _showColorFlyout = !_showColorFlyout),
      );
    }
    if (c.activeTool == 'partial_eraser' || c.activeTool == 'whole_eraser') {
      return EraserFloatingPill(controller: c, tokens: t);
    }
    if (c.activeTool == 'shape') {
      return ShapesFloatingPill(
        controller: c,
        tokens: t,
        onOpenMoreShapes: () => setState(() => _showMoreTools = true),
      );
    }
    return const SizedBox.shrink();
  }

  bool _isPenFamily(String t) =>
      t == 'fountain' ||
      t == 'ballpoint' ||
      t == 'pencil' ||
      t == 'brush' ||
      t == 'highlighter';

  void _openExportImageDialog(BuildContext context) {
    final c = widget.controller;
    _exportDialogOpen = true;
    c.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
    showGeneralDialog<ExportImageOptions>(
      context: context,
      barrierDismissible: true,
      barrierLabel: 'Export Image',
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
      pageBuilder: (_, _, _) => ExportImageDialog(
        tokens: c.tokens,
        currentPage: c.currentPage,
        pageCount: c.pageCount,
        showReadingColorsOption: c.activeIsPdf && c.readingMode != 'original',
        readingModeLabel: c.readingMode,
      ),
    ).then((opts) {
      _exportDialogOpen = false;
      _syncHwCanvasBounds();
      if (opts != null && mounted) {
        c.exportActiveDocument(
          kind: 'image',
          scope: opts.scope,
          format: opts.format,
          dpi: opts.dpi,
          useReadingColors: opts.useReadingColors,
        );
      }
    });
  }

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
