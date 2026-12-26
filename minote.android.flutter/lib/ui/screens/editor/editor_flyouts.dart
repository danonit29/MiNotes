part of '../editor_screen.dart';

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
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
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
          if (c.activeTool == 'lasso')
            _FlyoutRow(
              icon: Icons.delete_outline_rounded,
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
