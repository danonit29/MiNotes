part of '../editor_screen.dart';

class _PrimaryPenButton extends StatefulWidget {
  final String activeTool;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _PrimaryPenButton({
    required this.activeTool,
    required this.tokens,
    required this.onTap,
  });

  @override
  State<_PrimaryPenButton> createState() => _PrimaryPenButtonState();
}

class _PrimaryPenButtonState extends State<_PrimaryPenButton> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final activeTool = widget.activeTool;
    final isPen = activeTool == 'fountain' ||
        activeTool == 'ballpoint' ||
        activeTool == 'pencil' ||
        activeTool == 'brush' ||
        activeTool == 'highlighter';
    final icon = switch (activeTool) {
      'ballpoint' => MiIcon.ballpoint,
      'pencil' => MiIcon.pencil,
      'highlighter' => MiIcon.highlighter,
      _ => MiIcon.pen,
    };
    final hoverBg = t.isDark ? t.accent.withValues(alpha: 0.22) : t.accent.withValues(alpha: 0.14);
    final iconColor = isPen ? Colors.white : (_hovered ? t.accent : t.textPrimary);
    return Tooltip(
      message: 'Pen & Highlighter (Click again to toggle sub-bar)',
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 150),
            width: 38,
            height: 38,
            decoration: BoxDecoration(
              color: isPen ? t.accent : (_hovered ? hoverBg : Colors.transparent),
              borderRadius: BorderRadius.circular(10),
              border: isPen ? Border.all(color: t.accent) : null,
            ),
            alignment: Alignment.center,
            child: activeTool == 'brush'
                ? Icon(Icons.brush_rounded, size: 22, color: iconColor)
                : LucideIcon(icon, size: 22, color: iconColor),
          ),
        ),
      ),
    );
  }
}

class _ShapesToolButton extends StatefulWidget {
  final bool active;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _ShapesToolButton({
    required this.active,
    required this.tokens,
    required this.onTap,
  });

  @override
  State<_ShapesToolButton> createState() => _ShapesToolButtonState();
}

class _ShapesToolButtonState extends State<_ShapesToolButton> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final hoverBg = t.isDark ? t.accent.withValues(alpha: 0.22) : t.accent.withValues(alpha: 0.14);
    final fg = widget.active ? Colors.white : (_hovered ? t.accent : t.textPrimary);
    return Tooltip(
      message: 'Shapes & Connectors (Click again to toggle sub-bar)',
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 150),
            width: 38,
            height: 38,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: widget.active ? t.accent : (_hovered ? hoverBg : Colors.transparent),
              borderRadius: BorderRadius.circular(10),
              border: widget.active ? Border.all(color: t.accent) : null,
            ),
            child: ShapesToolbarIcon(color: fg),
          ),
        ),
      ),
    );
  }
}

class _MoreCircleButton extends StatefulWidget {
  final MiNoteTokens tokens;
  final bool active;
  final VoidCallback onTap;
  const _MoreCircleButton({
    required this.tokens,
    required this.active,
    required this.onTap,
  });

  @override
  State<_MoreCircleButton> createState() => _MoreCircleButtonState();
}

class _MoreCircleButtonState extends State<_MoreCircleButton> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final hoverBg = t.isDark ? t.accent.withValues(alpha: 0.22) : t.accent.withValues(alpha: 0.14);
    return Tooltip(
      message: 'Page Tools, Ruler, Duplicate & Layout',
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 140),
            width: 36,
            height: 36,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: widget.active ? t.accent : (_hovered ? hoverBg : Colors.transparent),
              border: Border.all(
                color: widget.active || _hovered ? t.accent : t.border,
                width: 1.3,
              ),
            ),
            alignment: Alignment.center,
            child: LucideIcon(
              MiIcon.moreHorizontal,
              size: 20,
              color: widget.active ? Colors.white : (_hovered ? t.accent : t.textPrimary),
            ),
          ),
        ),
      ),
    );
  }
}

class _ActiveColorButton extends StatefulWidget {
  final Color color;
  final bool open;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _ActiveColorButton({
    required this.color,
    required this.open,
    required this.tokens,
    required this.onTap,
  });

  @override
  State<_ActiveColorButton> createState() => _ActiveColorButtonState();
}

class _ActiveColorButtonState extends State<_ActiveColorButton> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    return Tooltip(
      message: 'Ink Color Presets',
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 150),
            width: 30,
            height: 30,
            padding: const EdgeInsets.all(3),
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: widget.open ? t.selection : (_hovered ? t.hover : Colors.transparent),
              border: Border.all(
                color: widget.open ? t.accent : t.textSecondary.withValues(alpha: 0.45),
                width: widget.open ? 1.8 : 1.2,
              ),
            ),
            child: DecoratedBox(
              decoration: BoxDecoration(
                color: widget.color,
                shape: BoxShape.circle,
                border: Border.all(
                  color: t.isDark ? Colors.white24 : Colors.black12,
                  width: 0.8,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

enum _ExtraToolGlyph { tape, laser }

class _ExtraToolIconBtn extends StatefulWidget {
  final _ExtraToolGlyph glyph;
  final bool active;
  final MiNoteTokens tokens;
  final String tooltip;
  final VoidCallback onTap;
  const _ExtraToolIconBtn({
    required this.glyph,
    required this.active,
    required this.tokens,
    required this.tooltip,
    required this.onTap,
  });

  @override
  State<_ExtraToolIconBtn> createState() => _ExtraToolIconBtnState();
}

class _ExtraToolIconBtnState extends State<_ExtraToolIconBtn> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final hoverBg = t.isDark ? t.accent.withValues(alpha: 0.22) : t.accent.withValues(alpha: 0.14);
    final fg = widget.active ? Colors.white : (_hovered ? t.accent : t.textPrimary);
    return Tooltip(
      message: widget.tooltip,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 150),
            width: 38,
            height: 38,
            decoration: BoxDecoration(
              color: widget.active
                  ? t.accent
                  : (_hovered ? hoverBg : Colors.transparent),
              borderRadius: BorderRadius.circular(10),
              border: widget.active ? Border.all(color: t.accent) : null,
            ),
            alignment: Alignment.center,
            child: CustomPaint(
              size: const Size(21, 21),
              painter: _ExtraToolGlyphPainter(widget.glyph, fg),
            ),
          ),
        ),
      ),
    );
  }
}

class _ExtraToolGlyphPainter extends CustomPainter {
  final _ExtraToolGlyph glyph;
  final Color color;
  const _ExtraToolGlyphPainter(this.glyph, this.color);

  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final w = size.width;
    final h = size.height;

    if (glyph == _ExtraToolGlyph.tape) {
      canvas.drawOval(Rect.fromLTWH(w * 0.14, h * 0.34, w * 0.42, h * 0.52), p);
      canvas.drawCircle(Offset(w * 0.35, h * 0.60), w * 0.08, p);
      final tail = Path()
        ..moveTo(w * 0.25, h * 0.38)
        ..lineTo(w * 0.66, h * 0.14)
        ..lineTo(w * 0.88, h * 0.32)
        ..lineTo(w * 0.48, h * 0.78);
      canvas.drawPath(tail, p);
    } else {
      final wand = Path()
        ..moveTo(w * 0.16, h * 0.84)
        ..lineTo(w * 0.62, h * 0.38);
      canvas.drawPath(wand, p);
      canvas.drawLine(Offset(w * 0.68, h * 0.14), Offset(w * 0.68, h * 0.26), p);
      canvas.drawLine(Offset(w * 0.86, h * 0.32), Offset(w * 0.74, h * 0.32), p);
      canvas.drawLine(Offset(w * 0.52, h * 0.18), Offset(w * 0.58, h * 0.24), p);
      canvas.drawLine(Offset(w * 0.82, h * 0.48), Offset(w * 0.76, h * 0.42), p);
    }
  }

  @override
  bool shouldRepaint(covariant _ExtraToolGlyphPainter old) =>
      old.glyph != glyph || old.color != color;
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
