part of '../editor_screen.dart';

class _MoreToolsFlyout extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final VoidCallback onClose;
  final VoidCallback onOpenSettings;
  const _MoreToolsFlyout({
    required this.controller,
    required this.tokens,
    required this.onClose,
    required this.onOpenSettings,
  });

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    final maxH = (MediaQuery.sizeOf(context).height * 0.68).clamp(240.0, 520.0);
    return _FlyoutCard(
      tokens: t,
      width: 248,
      child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: maxH),
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(10, 4, 10, 4),
                child: Text(
                  'Tools & View',
                  style: TextStyle(
                    color: t.textSecondary,
                    fontSize: 11,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              _FlyoutRow(
                icon: Icons.edit_road_rounded,
                label: 'Tape Tool (Study Recall)',
                active: c.activeTool == 'tape',
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'select_tool', 'tool': 'tape'});
                  onClose();
                },
              ),
              _FlyoutRow(
                icon: Icons.flare_rounded,
                label: 'Laser Pointer',
                active: c.activeTool == 'laser',
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'select_tool', 'tool': 'laser'});
                  onClose();
                },
              ),
              _FlyoutRow(
                icon: Icons.straighten_rounded,
                label: c.rulerVisible ? 'Hide Ruler' : 'Show Ruler',
                active: c.rulerVisible,
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'select_tool', 'tool': 'ruler'});
                  onClose();
                },
              ),
              if (c.activeTool == 'lasso')
                _FlyoutRow(
                  icon: Icons.delete_outline_rounded,
                  label: 'Delete Selected',
                  active: false,
                  tokens: t,
                  onTap: () {
                    c.dispatch({'cmd': 'delete_selection'});
                    onClose();
                  },
                ),
              Divider(color: t.border, height: 8),
              _FlyoutRow(
                icon: Icons.note_add_outlined,
                label: 'Insert Blank Page',
                active: false,
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'insert_blank_page'}, refreshThumbs: true);
                  onClose();
                },
              ),
              _FlyoutRow(
                icon: Icons.content_copy_rounded,
                label: 'Duplicate Page',
                active: false,
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'duplicate_page'}, refreshThumbs: true);
                  onClose();
                },
              ),
              if (c.layoutMode != 'infinite')
                _FlyoutRow(
                  icon: Icons.search_rounded,
                  label: 'Search Document',
                  active: c.editorDrawerOpen && c.editorSidebarTab == 'search',
                  tokens: t,
                  onTap: () {
                    c.setEditorSidebarTab('search');
                    onClose();
                  },
                ),
              _FlyoutRow(
                icon: Icons.fit_screen_rounded,
                label: 'Zoom: ${c.zoomPercent}% (Fit Page)',
                active: false,
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'zoom_fit_page'});
                  onClose();
                },
              ),
              if (c.layoutMode == 'infinite')
                _FlyoutRow(
                  icon: Icons.center_focus_strong_rounded,
                  label: 'Reset Origin',
                  active: false,
                  tokens: t,
                  onTap: () {
                    c.dispatch({'cmd': 'reset_viewport_origin'});
                    onClose();
                  },
                ),
              _FlyoutRow(
                icon: Icons.view_agenda_outlined,
                label: 'Layout: ${c.layoutMode}',
                active: false,
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'cycle_layout'});
                  onClose();
                },
              ),
              _FlyoutRow(
                icon: Icons.view_day_outlined,
                label: c.showGaps ? 'Gaps: Shown (Join)' : 'Gaps: Joined',
                active: !c.showGaps,
                tokens: t,
                onTap: () {
                  c.dispatch({'cmd': 'toggle_gaps'});
                  onClose();
                },
              ),
              Divider(color: t.border, height: 8),
              _FlyoutRow(
                icon: Icons.gesture_rounded,
                label: c.fingerDrawEnabled ? 'Finger Draw: ON' : 'Finger Draw: OFF',
                subtitle: c.fingerDrawEnabled
                    ? '2 fingers pan & zoom'
                    : '1 finger pans, stylus draws',
                active: c.fingerDrawEnabled,
                tokens: t,
                onTap: () {
                  c.toggleFingerDraw();
                  onClose();
                },
              ),
              _FlyoutRow(
                icon: c.readOnly ? Icons.lock_rounded : Icons.menu_book_rounded,
                label: c.readOnly ? 'Read-Only: ON' : 'Read-Only Mode',
                active: c.readOnly,
                tokens: t,
                onTap: () {
                  c.toggleReadOnly();
                  onClose();
                },
              ),
              _FlyoutRow(
                icon: c.orientationLocked
                    ? Icons.screen_lock_rotation_rounded
                    : Icons.screen_rotation_rounded,
                label: c.orientationLocked ? 'Unlock Rotation' : 'Lock Rotation',
                active: c.orientationLocked,
                tokens: t,
                onTap: () {
                  c.toggleOrientationLock(MediaQuery.orientationOf(context));
                  onClose();
                },
              ),
              _FlyoutRow(
                icon: Icons.fullscreen_rounded,
                label: 'Focus Mode',
                active: c.focusMode,
                tokens: t,
                onTap: () {
                  c.toggleFocusMode();
                  onClose();
                },
              ),
              Divider(color: t.border, height: 8),
              _FlyoutRow(
                icon: Icons.tune_rounded,
                label: 'Stylus & Theme Settings',
                active: false,
                tokens: t,
                onTap: () {
                  onClose();
                  onOpenSettings();
                },
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _TabsDropdownFlyout extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final VoidCallback onClose;
  const _TabsDropdownFlyout({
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
      width: 268,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 6, 6, 4),
            child: Row(
              children: [
                Text(
                  'Open Documents (${c.openTabs.length})',
                  style: TextStyle(
                    color: t.textSecondary,
                    fontSize: 11,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const Spacer(),
                InkWell(
                  borderRadius: BorderRadius.circular(8),
                  onTap: () {
                    c.dispatch({'cmd': 'create_new', 'kind': 'notebook'});
                    onClose();
                  },
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(Icons.add_rounded, size: 15, color: t.accent),
                        const SizedBox(width: 2),
                        Text(
                          'New',
                          style: TextStyle(
                            color: t.accent,
                            fontSize: 11.5,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ],
            ),
          ),
          ConstrainedBox(
            constraints: const BoxConstraints(maxHeight: 280),
            child: SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (final tab in c.openTabs)
                    InkWell(
                      borderRadius: BorderRadius.circular(8),
                      onTap: () {
                        c.dispatch({'cmd': 'switch_tab', 'id': tab.id});
                        onClose();
                      },
                      child: Container(
                        width: double.infinity,
                        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
                        decoration: BoxDecoration(
                          color: tab.active ? t.selection : Colors.transparent,
                          borderRadius: BorderRadius.circular(8),
                        ),
                        child: Row(
                          children: [
                            Icon(
                              tab.isPdf
                                  ? Icons.picture_as_pdf_rounded
                                  : Icons.description_outlined,
                              size: 16,
                              color: tab.active ? t.accent : t.textSecondary,
                            ),
                            const SizedBox(width: 9),
                            Expanded(
                              child: Text(
                                tab.title,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  color: tab.active ? t.accent : t.textPrimary,
                                  fontSize: 12.5,
                                  fontWeight: tab.active ? FontWeight.w600 : FontWeight.w500,
                                ),
                              ),
                            ),
                            const SizedBox(width: 4),
                            InkWell(
                              borderRadius: BorderRadius.circular(6),
                              onTap: () {
                                c.dispatch({'cmd': 'close_tab', 'id': tab.id});
                                if (c.openTabs.length <= 1) onClose();
                              },
                              child: Padding(
                                padding: const EdgeInsets.all(3),
                                child: Icon(
                                  Icons.close_rounded,
                                  size: 14,
                                  color: t.textSecondary,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ),
        ],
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

class _ExportFlyout extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final VoidCallback onExportPdf;
  final VoidCallback onSavePdfDownloads;
  final VoidCallback onExportImage;
  final VoidCallback onExportMinote;
  final VoidCallback onSaveMinoteDownloads;
  const _ExportFlyout({
    required this.controller,
    required this.tokens,
    required this.onExportPdf,
    required this.onSavePdfDownloads,
    required this.onExportImage,
    required this.onExportMinote,
    required this.onSaveMinoteDownloads,
  });

  @override
  Widget build(BuildContext context) {
    final t = tokens;
    final canExportImage = !controller.activeIsTextDoc;
    return _FlyoutCard(
      tokens: t,
      width: 260,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 6, 10, 4),
            child: Text(
              'Export & Save',
              style: TextStyle(
                color: t.textSecondary,
                fontSize: 11,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          _FlyoutRow(
            icon: Icons.picture_as_pdf_rounded,
            label: 'Share as PDF',
            subtitle: 'Vector ink, shapes, images & text',
            active: false,
            tokens: t,
            onTap: onExportPdf,
          ),
          _FlyoutRow(
            icon: Icons.download_rounded,
            label: 'Save PDF to Downloads',
            subtitle: 'Downloads/MiNotes/',
            active: false,
            tokens: t,
            onTap: onSavePdfDownloads,
          ),
          _FlyoutRow(
            icon: Icons.image_outlined,
            label: 'Share as Image...',
            subtitle: canExportImage
                ? 'PNG or JPEG (current or all pages)'
                : 'Not available for text notes',
            active: false,
            enabled: canExportImage,
            tokens: t,
            onTap: onExportImage,
          ),
          Divider(color: t.border, height: 8),
          _FlyoutRow(
            icon: Icons.inventory_2_outlined,
            label: 'Share MiNotes (.minote)',
            subtitle: 'Full editable backup archive',
            active: false,
            tokens: t,
            onTap: onExportMinote,
          ),
          _FlyoutRow(
            icon: Icons.save_alt_rounded,
            label: 'Save .minote to Downloads',
            subtitle: 'Transfer easily to Windows MiNotes',
            active: false,
            tokens: t,
            onTap: onSaveMinoteDownloads,
          ),
        ],
      ),
    );
  }
}

class _FlyoutCard extends StatelessWidget {
  final MiNoteTokens tokens;
  final Widget child;
  final double width;
  const _FlyoutCard({required this.tokens, required this.child, this.width = 220});

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: Container(
        width: width,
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
  final IconData icon;
  final String label;
  final String? subtitle;
  final bool active;
  final bool enabled;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _FlyoutRow({
    required this.icon,
    required this.label,
    this.subtitle,
    required this.active,
    this.enabled = true,
    required this.tokens,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    final fg = !enabled
        ? tokens.textSecondary.withValues(alpha: 0.45)
        : (active ? tokens.accent : tokens.textPrimary);
    final subFg = tokens.textSecondary.withValues(alpha: enabled ? 0.9 : 0.4);
    return InkWell(
      borderRadius: BorderRadius.circular(8),
      onTap: enabled ? onTap : null,
      child: Container(
        width: double.infinity,
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
        decoration: BoxDecoration(
          color: active ? tokens.selection : Colors.transparent,
          borderRadius: BorderRadius.circular(8),
        ),
        child: Row(
          children: [
            Icon(icon, size: 17, color: fg),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    label,
                    style: TextStyle(
                      color: fg,
                      fontSize: 12.5,
                      fontWeight: active ? FontWeight.w600 : FontWeight.w500,
                    ),
                  ),
                  if (subtitle != null)
                    Padding(
                      padding: const EdgeInsets.only(top: 1),
                      child: Text(
                        subtitle!,
                        style: TextStyle(
                          color: subFg,
                          fontSize: 10.5,
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
