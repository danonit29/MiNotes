part of '../editor_screen.dart';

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
