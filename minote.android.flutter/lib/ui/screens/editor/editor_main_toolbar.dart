part of '../editor_screen.dart';

bool _isPenToolFamily(String t) =>
    t == 'fountain' ||
    t == 'ballpoint' ||
    t == 'pencil' ||
    t == 'brush' ||
    t == 'highlighter';

/// 3-capsule floating top bar inspired by minimalist tablet note editors:
/// [Left: Back + Brand M + Doc Title/Saved + Drawer]  [Center: 7 Core Tools]  [Right: Undo/Redo/Share/More]
class _EditorFloatingTopBar extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final LayerLink tabsLink;
  final LayerLink moreLink;
  final LayerLink exportLink;
  final bool showTabsFlyout;
  final bool showMoreTools;
  final bool showExportFlyout;
  final VoidCallback onCloseFlyouts;
  final VoidCallback onToggleTabsFlyout;
  final VoidCallback onToggleMoreTools;
  final VoidCallback onToggleExportFlyout;

  const _EditorFloatingTopBar({
    required this.controller,
    required this.tokens,
    required this.tabsLink,
    required this.moreLink,
    required this.exportLink,
    required this.showTabsFlyout,
    required this.showMoreTools,
    required this.showExportFlyout,
    required this.onCloseFlyouts,
    required this.onToggleTabsFlyout,
    required this.onToggleMoreTools,
    required this.onToggleExportFlyout,
  });

  Widget _capsule({required Widget child, EdgeInsetsGeometry padding = const EdgeInsets.symmetric(horizontal: 8)}) {
    final t = tokens;
    final bg = t.isDark ? const Color(0xEE222227) : const Color(0xF8FFFFFF);
    final border = t.isDark ? Colors.white12 : t.border;
    final shadow = t.isDark
        ? Colors.black.withValues(alpha: 0.42)
        : Colors.black.withValues(alpha: 0.08);
    return Container(
      height: 50,
      padding: padding,
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(25),
        border: Border.all(color: border),
        boxShadow: [
          BoxShadow(color: shadow, blurRadius: 14, offset: const Offset(0, 4)),
        ],
      ),
      child: child,
    );
  }

  Widget _buildLeftCapsule({required double maxTitleWidth}) {
    final c = controller;
    final t = tokens;
    final docTitle = c.activeDocTitle.isNotEmpty ? c.activeDocTitle : 'MiNotes';
    final tabBadge = c.openTabs.length > 1 ? ' (${c.openTabs.length})' : '';
    return _capsule(
      padding: const EdgeInsets.symmetric(horizontal: 6),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          AnimatedIconBtn(
            lucideIcon: MiIcon.chevronLeft,
            tokens: t,
            size: 36,
            iconSize: 20,
            tooltip: 'Back to Library',
            onTap: () {
              onCloseFlyouts();
              c.dispatch({'cmd': 'go_home'});
            },
          ),
          const SizedBox(width: 2),
          MiNoteBrandMark(size: 24, tokens: t),
          const SizedBox(width: 8),
          CompositedTransformTarget(
            link: tabsLink,
            child: InkWell(
              borderRadius: BorderRadius.circular(10),
              onTap: onToggleTabsFlyout,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
                child: ConstrainedBox(
                  constraints: BoxConstraints(maxWidth: maxTitleWidth),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Flexible(
                            child: Text(
                              '$docTitle$tabBadge',
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                color: t.textPrimary,
                                fontSize: 13.5,
                                fontWeight: FontWeight.w600,
                                height: 1.15,
                              ),
                            ),
                          ),
                          const SizedBox(width: 2),
                          Icon(
                            showTabsFlyout
                                ? Icons.keyboard_arrow_up_rounded
                                : Icons.keyboard_arrow_down_rounded,
                            size: 16,
                            color: t.textSecondary,
                          ),
                        ],
                      ),
                      Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Container(
                            width: 6,
                            height: 6,
                            decoration: BoxDecoration(
                              color: c.readOnly ? t.textSecondary : const Color(0xFF22C55E),
                              shape: BoxShape.circle,
                            ),
                          ),
                          const SizedBox(width: 4),
                          Text(
                            c.readOnly ? 'Read-Only' : 'Đã lưu',
                            style: TextStyle(
                              color: t.textSecondary,
                              fontSize: 10.5,
                              fontWeight: FontWeight.w500,
                              height: 1.1,
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
          if (!c.activeIsTextDoc && c.layoutMode != 'infinite') ...[
            const SizedBox(width: 4),
            AnimatedIconBtn(
              lucideIcon: MiIcon.panelLeft,
              tokens: t,
              size: 36,
              iconSize: 19,
              active: c.editorDrawerOpen,
              tooltip: 'Pages & Outline',
              onTap: () {
                onCloseFlyouts();
                c.toggleEditorDrawer();
              },
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildToolsCapsule() {
    final c = controller;
    final t = tokens;
    if (c.readOnly) {
      return _capsule(
        padding: const EdgeInsets.symmetric(horizontal: 14),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(Icons.menu_book_rounded, size: 17, color: t.accent),
            const SizedBox(width: 6),
            Text(
              'Reading',
              style: TextStyle(
                color: t.textPrimary,
                fontSize: 12.5,
                fontWeight: FontWeight.w600,
              ),
            ),
            const SizedBox(width: 8),
            InkWell(
              borderRadius: BorderRadius.circular(12),
              onTap: c.toggleReadOnly,
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
                decoration: BoxDecoration(
                  color: t.accent.withValues(alpha: t.isDark ? 0.25 : 0.12),
                  borderRadius: BorderRadius.circular(12),
                ),
                child: Text(
                  'Edit',
                  style: TextStyle(
                    color: t.accent,
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
            ),
          ],
        ),
      );
    }

    final penActive = _isPenToolFamily(c.activeTool);
    final eraserActive =
        c.activeTool == 'partial_eraser' || c.activeTool == 'whole_eraser';
    return _capsule(
      padding: const EdgeInsets.symmetric(horizontal: 8),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          AnimatedIconBtn(
            lucideIcon: MiIcon.hand,
            tokens: t,
            size: 38,
            iconSize: 20,
            active: c.activeTool == 'hand',
            tooltip: 'Hand (Pan)',
            onTap: () {
              onCloseFlyouts();
              c.dispatch({'cmd': 'select_tool', 'tool': 'hand'});
            },
          ),
          const SizedBox(width: 2),
          AnimatedIconBtn(
            lucideIcon: MiIcon.pen,
            tokens: t,
            size: 38,
            iconSize: 20,
            active: penActive,
            tooltip: 'Pen (Tap again to hide/show bottom bar)',
            onTap: () {
              onCloseFlyouts();
              if (penActive) {
                c.toggleSubBarCollapsed();
              } else {
                c.setSubBarCollapsed(false);
                c.dispatch({'cmd': 'select_tool', 'tool': 'ballpoint'});
              }
            },
          ),
          const SizedBox(width: 2),
          AnimatedIconBtn(
            lucideIcon: MiIcon.eraser,
            tokens: t,
            size: 38,
            iconSize: 20,
            active: eraserActive,
            tooltip: 'Eraser',
            onTap: () {
              onCloseFlyouts();
              if (eraserActive) {
                c.toggleSubBarCollapsed();
              } else {
                c.setSubBarCollapsed(false);
                c.dispatch({'cmd': 'select_tool', 'tool': 'partial_eraser'});
              }
            },
          ),
          const SizedBox(width: 2),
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
          const SizedBox(width: 2),
          AnimatedIconBtn(
            lucideIcon: MiIcon.lasso,
            tokens: t,
            size: 38,
            iconSize: 20,
            active: c.activeTool == 'lasso',
            tooltip: 'Lasso Selection',
            onTap: () {
              onCloseFlyouts();
              c.dispatch({'cmd': 'select_tool', 'tool': 'lasso'});
            },
          ),
          const SizedBox(width: 2),
          AnimatedIconBtn(
            lucideIcon: MiIcon.type,
            tokens: t,
            size: 38,
            iconSize: 20,
            active: c.activeTool == 'text',
            tooltip: 'Text Box',
            onTap: () {
              onCloseFlyouts();
              c.commitEditingText();
              c.dispatch({'cmd': 'select_tool', 'tool': 'text'});
            },
          ),
          const SizedBox(width: 2),
          AnimatedIconBtn(
            lucideIcon: MiIcon.image,
            tokens: t,
            size: 38,
            iconSize: 20,
            active: c.activeTool == 'image',
            tooltip: 'Insert Image / SVG',
            onTap: () {
              onCloseFlyouts();
              c.dispatch({'cmd': 'insert_image'});
            },
          ),
          const SizedBox(width: 2),
          AnimatedIconBtn(
            icon: Icons.flare_rounded,
            tokens: t,
            size: 38,
            iconSize: 20,
            active: c.activeTool == 'laser',
            tooltip: 'Laser Pointer',
            onTap: () {
              onCloseFlyouts();
              c.dispatch({'cmd': 'select_tool', 'tool': 'laser'});
            },
          ),
        ],
      ),
    );
  }

  Widget _buildRightCapsule() {
    final c = controller;
    final t = tokens;
    return _capsule(
      padding: const EdgeInsets.symmetric(horizontal: 6),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          AnimatedIconBtn(
            lucideIcon: MiIcon.undo,
            tokens: t,
            size: 36,
            iconSize: 19,
            enabled: c.effectiveCanUndo && !c.readOnly,
            tooltip: 'Undo',
            onTap: c.undo,
          ),
          AnimatedIconBtn(
            lucideIcon: MiIcon.redo,
            tokens: t,
            size: 36,
            iconSize: 19,
            enabled: c.effectiveCanRedo && !c.readOnly,
            tooltip: 'Redo',
            onTap: c.redo,
          ),
          const SizedBox(width: 2),
          CompositedTransformTarget(
            link: exportLink,
            child: AnimatedIconBtn(
              lucideIcon: MiIcon.exportDoc,
              tokens: t,
              size: 36,
              iconSize: 19,
              active: showExportFlyout,
              tooltip: 'Export & Share',
              onTap: onToggleExportFlyout,
            ),
          ),
          CompositedTransformTarget(
            link: moreLink,
            child: AnimatedIconBtn(
              icon: Icons.more_horiz_rounded,
              tokens: t,
              size: 36,
              iconSize: 21,
              active: showMoreTools,
              tooltip: 'More Tools & Settings',
              onTap: onToggleMoreTools,
            ),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final wide = constraints.maxWidth >= 820;
        if (wide) {
          final maxTitleW = ((constraints.maxWidth - 660.0) * 0.48).clamp(110.0, 220.0);
          return Padding(
            padding: const EdgeInsets.fromLTRB(14, 10, 14, 8),
            child: Row(
              children: [
                _buildLeftCapsule(maxTitleWidth: maxTitleW),
                const Spacer(),
                if (!controller.activeIsTextDoc) _buildToolsCapsule(),
                const Spacer(),
                _buildRightCapsule(),
              ],
            ),
          );
        }

        // Compact phone / narrow split-screen layout: 2 tidy scrollable rows, 0 overflow.
        final maxTitleW = (constraints.maxWidth - 220.0).clamp(72.0, 180.0);
        return Padding(
          padding: const EdgeInsets.fromLTRB(10, 8, 10, 6),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: Row(
                  children: [
                    _buildLeftCapsule(maxTitleWidth: maxTitleW),
                    const SizedBox(width: 8),
                    _buildRightCapsule(),
                  ],
                ),
              ),
              if (!controller.activeIsTextDoc) ...[
                const SizedBox(height: 8),
                SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  child: _buildToolsCapsule(),
                ),
              ],
            ],
          ),
        );
      },
    );
  }
}
