part of '../editor_screen.dart';

bool _isPenToolFamily(String t) =>
    t == 'fountain' ||
    t == 'ballpoint' ||
    t == 'pencil' ||
    t == 'brush' ||
    t == 'highlighter';

class _EditorMainToolbar extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final LayerLink moreLink;
  final LayerLink exportLink;
  final bool showMoreTools;
  final bool showExportFlyout;
  final VoidCallback onCloseFlyouts;
  final VoidCallback onToggleMoreTools;
  final VoidCallback onToggleExportFlyout;
  final VoidCallback onOpenSettings;

  const _EditorMainToolbar({
    required this.controller,
    required this.tokens,
    required this.moreLink,
    required this.exportLink,
    required this.showMoreTools,
    required this.showExportFlyout,
    required this.onCloseFlyouts,
    required this.onToggleMoreTools,
    required this.onToggleExportFlyout,
    required this.onOpenSettings,
  });

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    return LayoutBuilder(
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
                ? 'Read-Only Mode: ON (Tap to Edit)'
                : 'Read-Only Mode (Hide Tools)',
            onTap: () {
              onCloseFlyouts();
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
            tooltip: 'Undo',
            onTap: c.undo,
          ),
          const SizedBox(width: 2),
          AnimatedIconBtn(
            lucideIcon: MiIcon.redo,
            tokens: t,
            size: 38,
            iconSize: 22,
            enabled: c.effectiveCanRedo && !c.readOnly,
            tooltip: 'Redo',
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
                    onCloseFlyouts();
                    if (_isPenToolFamily(c.activeTool)) {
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
                  active: c.activeTool == 'partial_eraser' || c.activeTool == 'whole_eraser',
                  tooltip: 'Eraser (Tap again to toggle sub-bar)',
                  onTap: () {
                    if (c.activeTool == 'partial_eraser' || c.activeTool == 'whole_eraser') {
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
                    onCloseFlyouts();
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
                  link: moreLink,
                  child: _MoreCircleButton(
                    tokens: t,
                    active: showMoreTools,
                    onTap: onToggleMoreTools,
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
          AnimatedIconBtn(
            icon: Icons.gesture_rounded,
            tokens: t,
            size: 38,
            iconSize: 20,
            active: c.fingerDrawEnabled,
            tooltip: c.fingerDrawEnabled
                ? 'Finger drawing ON (2 fingers pan & zoom)'
                : 'Stylus-only draw (1 finger pans, tap to draw with finger)',
            onTap: c.toggleFingerDraw,
          ),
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
            icon: c.orientationLocked
                ? Icons.screen_lock_rotation_rounded
                : Icons.screen_rotation_rounded,
            tokens: t,
            size: 38,
            iconSize: 20,
            active: c.orientationLocked,
            tooltip: c.orientationLocked ? 'Unlock rotation' : 'Lock rotation',
            onTap: () => c.toggleOrientationLock(MediaQuery.orientationOf(context)),
          ),
          const SizedBox(width: 2),
          AnimatedIconBtn(
            lucideIcon: MiIcon.maximize,
            tokens: t,
            size: 38,
            iconSize: 22,
            tooltip: 'Focus Mode',
            onTap: c.toggleFocusMode,
          ),
          const SizedBox(width: 4),
          CompositedTransformTarget(
            link: exportLink,
            child: AnimatedIconBtn(
              lucideIcon: MiIcon.exportDoc,
              tokens: t,
              size: 38,
              iconSize: 20,
              active: showExportFlyout,
              tooltip: 'Export',
              onTap: onToggleExportFlyout,
            ),
          ),
          const SizedBox(width: 4),
          _TuneDropdownBtn(
            tokens: t,
            tooltip: 'Stylus Pressure & Theme Settings',
            onTap: onOpenSettings,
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
    );
  }
}
