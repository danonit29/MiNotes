import 'package:material_ui/material_ui.dart';

import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';

/// Floating horizontal pill bar for quick geometry tools (inspired by Goodnotes Shapes bar).
class ShapesFloatingPill extends StatefulWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final VoidCallback onOpenMoreShapes;

  const ShapesFloatingPill({
    super.key,
    required this.controller,
    required this.tokens,
    required this.onOpenMoreShapes,
  });

  @override
  State<ShapesFloatingPill> createState() => _ShapesFloatingPillState();
}

class _ShapesFloatingPillState extends State<ShapesFloatingPill> {
  bool _showExtra = false;

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    final t = widget.tokens;
    final bg = t.isDark ? const Color(0xEE222227) : const Color(0xF6FFFFFF);
    final fg = t.isDark ? Colors.white : const Color(0xFF18181B);
    final muted = t.isDark ? Colors.white54 : const Color(0xFF71717A);
    final borderColor = t.isDark ? Colors.white12 : t.border;
    final shadowColor = t.isDark
        ? Colors.black.withValues(alpha: 0.45)
        : Colors.black.withValues(alpha: 0.13);
    final isShape = c.activeTool == 'shape';

    return Material(
      color: Colors.transparent,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.end,
        mainAxisSize: MainAxisSize.min,
        children: [
          if (_showExtra)
            Container(
              width: 268,
              margin: const EdgeInsets.only(bottom: 8),
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(
                color: bg,
                borderRadius: BorderRadius.circular(16),
                border: Border.all(color: borderColor),
                boxShadow: [
                  BoxShadow(color: shadowColor, blurRadius: 16, offset: const Offset(0, -4)),
                ],
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    mainAxisAlignment: MainAxisAlignment.spaceBetween,
                    children: [
                      Text(
                        'Stroke Settings',
                        style: TextStyle(
                          color: fg,
                          fontSize: 13.5,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      Text(
                        '${c.strokeWidthPt.toStringAsFixed(1)} pt',
                        style: TextStyle(color: muted, fontSize: 12),
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      for (final st in const [
                        ('solid', 'Solid'),
                        ('dashed', 'Dashed'),
                        ('dotted', 'Dotted'),
                      ])
                        Expanded(
                          child: Padding(
                            padding: const EdgeInsets.symmetric(horizontal: 3),
                            child: InkWell(
                              borderRadius: BorderRadius.circular(10),
                              onTap: () => c.dispatch({
                                'cmd': 'set_shape_stroke_style',
                                'style': st.$1,
                              }),
                              child: Container(
                                padding: const EdgeInsets.symmetric(vertical: 10),
                                decoration: BoxDecoration(
                                  color: c.activeShapeStyle == st.$1
                                      ? t.accent.withValues(alpha: t.isDark ? 0.22 : 0.12)
                                      : (t.isDark
                                          ? Colors.white10
                                          : Colors.black.withValues(alpha: 0.05)),
                                  borderRadius: BorderRadius.circular(10),
                                  border: Border.all(
                                    color: c.activeShapeStyle == st.$1
                                        ? t.accent
                                        : Colors.transparent,
                                    width: 1.2,
                                  ),
                                ),
                                child: Column(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    Text(
                                      st.$1 == 'solid'
                                          ? '———'
                                          : (st.$1 == 'dashed' ? '- - -' : '•••••'),
                                      style: TextStyle(
                                        color: fg,
                                        fontSize: 12,
                                        letterSpacing: 1.2,
                                        fontWeight: FontWeight.w700,
                                      ),
                                    ),
                                    const SizedBox(height: 4),
                                    Text(
                                      st.$2,
                                      style: TextStyle(color: muted, fontSize: 11.5),
                                    ),
                                  ],
                                ),
                              ),
                            ),
                          ),
                        ),
                    ],
                  ),
                  const SizedBox(height: 12),
                  Text(
                    'Pen Thickness',
                    style: TextStyle(color: muted, fontSize: 11.5),
                  ),
                  SliderTheme(
                    data: SliderTheme.of(context).copyWith(
                      activeTrackColor: t.accent,
                      inactiveTrackColor: t.isDark ? Colors.white24 : Colors.black12,
                      thumbColor: t.accent,
                      trackHeight: 3,
                    ),
                    child: Slider(
                      min: 1.0,
                      max: 8.0,
                      divisions: 14,
                      value: c.strokeWidthPt.clamp(1.0, 8.0),
                      onChanged: (v) => c.dispatch({'cmd': 'set_stroke_width', 'width': v}),
                    ),
                  ),
                  const SizedBox(height: 4),
                  Row(
                    children: [
                      for (final ex in const [('line', 'Line'), ('arrow', 'Arrow')])
                        Padding(
                          padding: const EdgeInsets.only(right: 6),
                          child: InkWell(
                            borderRadius: BorderRadius.circular(8),
                            onTap: () => c.dispatch({'cmd': 'select_shape_tool', 'kind': ex.$1}),
                            child: Container(
                              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
                              decoration: BoxDecoration(
                                color: isShape && c.activeShapeKind == ex.$1
                                    ? t.accent
                                    : (t.isDark
                                        ? Colors.white10
                                        : Colors.black.withValues(alpha: 0.06)),
                                borderRadius: BorderRadius.circular(8),
                              ),
                              child: Text(
                                ex.$2,
                                style: TextStyle(
                                  color: isShape && c.activeShapeKind == ex.$1 ? Colors.white : fg,
                                  fontSize: 11.5,
                                  fontWeight: FontWeight.w500,
                                ),
                              ),
                            ),
                          ),
                        ),
                    ],
                  ),
                ],
              ),
            ),
          Container(
            height: 48,
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: BoxDecoration(
              color: bg,
              borderRadius: BorderRadius.circular(24),
              border: Border.all(color: borderColor),
              boxShadow: [
                BoxShadow(color: shadowColor, blurRadius: 18, offset: const Offset(0, 6)),
              ],
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                _PillIconButton(
                  tooltip: c.shapeFillEnabled ? 'Fill Shape: ON' : 'Fill Shape: OFF',
                  active: c.shapeFillEnabled,
                  accent: t.accent,
                  onTap: () => c.dispatch({'cmd': 'toggle_shape_fill'}),
                  child: CustomPaint(
                    size: const Size(20, 20),
                    painter: _ShapeGlyphPainter('fill_toggle', c.shapeFillEnabled ? fg : muted, c.shapeFillEnabled),
                  ),
                ),
                const SizedBox(width: 2),
                _PillIconButton(
                  tooltip: 'Elbow Connector (Drag)',
                  active: isShape && c.activeShapeKind == 'elbow_arrow',
                  accent: t.accent,
                  onTap: () => c.dispatch({'cmd': 'select_shape_tool', 'kind': 'elbow_arrow'}),
                  child: CustomPaint(
                    size: const Size(20, 20),
                    painter: _ShapeGlyphPainter('elbow_arrow', fg, false),
                  ),
                ),
                _PillIconButton(
                  tooltip: 'Curved Connector (Drag)',
                  active: isShape && c.activeShapeKind == 'curved_arrow',
                  accent: t.accent,
                  onTap: () => c.dispatch({'cmd': 'select_shape_tool', 'kind': 'curved_arrow'}),
                  child: CustomPaint(
                    size: const Size(20, 20),
                    painter: _ShapeGlyphPainter('curved_arrow', fg, false),
                  ),
                ),
                Container(
                  width: 1,
                  height: 22,
                  margin: const EdgeInsets.symmetric(horizontal: 6),
                  color: t.isDark ? Colors.white24 : t.border,
                ),
                for (final item in const [
                  ('rectangle', 'Rectangle (Drag)'),
                  ('ellipse', 'Circle / Ellipse (Drag)'),
                  ('triangle', 'Triangle (Drag)'),
                  ('diamond', 'Diamond (Drag)'),
                  ('rounded_rect', 'Rounded Rectangle (Drag)'),
                ])
                  _PillIconButton(
                    tooltip: item.$2,
                    active: isShape && c.activeShapeKind == item.$1,
                    accent: t.accent,
                    onTap: () => c.dispatch({'cmd': 'select_shape_tool', 'kind': item.$1}),
                    child: CustomPaint(
                      size: const Size(20, 20),
                      painter: _ShapeGlyphPainter(item.$1, fg, c.shapeFillEnabled),
                    ),
                  ),
                Container(
                  width: 1,
                  height: 22,
                  margin: const EdgeInsets.symmetric(horizontal: 6),
                  color: t.isDark ? Colors.white24 : t.border,
                ),
                _PillIconButton(
                  tooltip: 'Stroke Settings (${c.activeShapeStyle}, ${c.strokeWidthPt.toStringAsFixed(1)} pt)',
                  active: _showExtra,
                  accent: t.accent,
                  onTap: () => setState(() => _showExtra = !_showExtra),
                  child: CustomPaint(
                    size: const Size(20, 20),
                    painter: _WidthGlyphPainter(c.strokeWidthPt, fg),
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _PillIconButton extends StatefulWidget {
  final String tooltip;
  final bool active;
  final Color accent;
  final VoidCallback onTap;
  final Widget child;

  const _PillIconButton({
    required this.tooltip,
    required this.active,
    required this.accent,
    required this.onTap,
    required this.child,
  });

  @override
  State<_PillIconButton> createState() => _PillIconButtonState();
}

class _PillIconButtonState extends State<_PillIconButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: widget.tooltip,
      child: MouseRegion(
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 120),
            width: 34,
            height: 34,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: widget.active
                  ? widget.accent.withValues(alpha: 0.85)
                  : (_hover ? Colors.white12 : Colors.transparent),
              borderRadius: BorderRadius.circular(17),
            ),
            child: widget.child,
          ),
        ),
      ),
    );
  }
}

class _ShapeGlyphPainter extends CustomPainter {
  final String kind;
  final Color color;
  final bool filled;

  _ShapeGlyphPainter(this.kind, this.color, this.filled);

  @override
  void paint(Canvas canvas, Size size) {
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.6
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final fill = Paint()
      ..color = color.withValues(alpha: 0.28)
      ..style = PaintingStyle.fill;

    final w = size.width;
    final h = size.height;
    switch (kind) {
      case 'fill_toggle':
        canvas.drawCircle(Offset(w * 0.40, h * 0.60), w * 0.24, filled ? fill : stroke);
        if (filled) canvas.drawCircle(Offset(w * 0.40, h * 0.60), w * 0.24, stroke);
        final r = RRect.fromRectAndRadius(
          Rect.fromLTWH(w * 0.40, h * 0.16, w * 0.44, h * 0.44),
          const Radius.circular(3),
        );
        if (filled) canvas.drawRRect(r, fill);
        canvas.drawRRect(r, stroke);
      case 'elbow_arrow':
        final p = Path()
          ..moveTo(3, 5)
          ..lineTo(w * 0.5, 5)
          ..lineTo(w * 0.5, h - 5)
          ..lineTo(w - 3, h - 5);
        canvas.drawPath(p, stroke);
        canvas.drawLine(Offset(w - 6.5, h - 8), Offset(w - 3, h - 5), stroke);
        canvas.drawLine(Offset(w - 6.5, h - 2), Offset(w - 3, h - 5), stroke);
      case 'curved_arrow':
        final p = Path()
          ..moveTo(3, 5)
          ..cubicTo(w * 0.65, 5, w * 0.35, h - 5, w - 3, h - 5);
        canvas.drawPath(p, stroke);
        canvas.drawLine(Offset(w - 6.5, h - 8), Offset(w - 3, h - 5), stroke);
        canvas.drawLine(Offset(w - 6.5, h - 2), Offset(w - 3, h - 5), stroke);
      case 'rectangle':
        final r = Rect.fromLTWH(3.5, 3.5, w - 7, h - 7);
        if (filled) canvas.drawRect(r, fill);
        canvas.drawRect(r, stroke);
      case 'ellipse':
        final c = Offset(w * 0.5, h * 0.5);
        if (filled) canvas.drawCircle(c, w * 0.34, fill);
        canvas.drawCircle(c, w * 0.34, stroke);
      case 'triangle':
        final p = Path()
          ..moveTo(w * 0.5, 3)
          ..lineTo(w - 3, h - 3.5)
          ..lineTo(3, h - 3.5)
          ..close();
        if (filled) canvas.drawPath(p, fill);
        canvas.drawPath(p, stroke);
      case 'diamond':
        final p = Path()
          ..moveTo(w * 0.5, 2.5)
          ..lineTo(w - 2.5, h * 0.5)
          ..lineTo(w * 0.5, h - 2.5)
          ..lineTo(2.5, h * 0.5)
          ..close();
        if (filled) canvas.drawPath(p, fill);
        canvas.drawPath(p, stroke);
      case 'rounded_rect':
        final rr = RRect.fromRectAndRadius(
          Rect.fromLTWH(3.5, 4, w - 7, h - 8),
          const Radius.circular(4.5),
        );
        if (filled) canvas.drawRRect(rr, fill);
        canvas.drawRRect(rr, stroke);
    }
  }

  @override
  bool shouldRepaint(covariant _ShapeGlyphPainter old) =>
      old.kind != kind || old.color != color || old.filled != filled;
}

class _WidthGlyphPainter extends CustomPainter {
  final double widthPt;
  final Color color;
  _WidthGlyphPainter(this.widthPt, this.color);

  @override
  void paint(Canvas canvas, Size size) {
    final activeIdx = widthPt <= 2.2 ? 0 : (widthPt <= 4.2 ? 1 : 2);
    final thicknesses = [1.2, 2.2, 3.4];
    for (var i = 0; i < 3; i++) {
      final y = 5.0 + i * 5.0;
      final p = Paint()
        ..color = i == activeIdx ? color : color.withValues(alpha: 0.35)
        ..strokeWidth = thicknesses[i]
        ..strokeCap = StrokeCap.round;
      canvas.drawLine(Offset(3, y), Offset(size.width - 3, y), p);
    }
  }

  @override
  bool shouldRepaint(covariant _WidthGlyphPainter old) =>
      old.widthPt != widthPt || old.color != color;
}

/// Toolbar icon resembling Goodnotes' Shapes badge (triangle + circle + square + arrow).
class ShapesToolbarIcon extends StatelessWidget {
  final Color color;
  const ShapesToolbarIcon({super.key, required this.color});

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      size: const Size(18, 18),
      painter: _ShapesBadgePainter(color),
    );
  }
}

class _ShapesBadgePainter extends CustomPainter {
  final Color color;
  _ShapesBadgePainter(this.color);

  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.4
      ..strokeJoin = StrokeJoin.round;
    final tri = Path()
      ..moveTo(4.5, 2)
      ..lineTo(8, 8)
      ..lineTo(1, 8)
      ..close();
    canvas.drawPath(tri, p);
    canvas.drawCircle(const Offset(4.5, 13.5), 3.0, p);
    canvas.drawRRect(
      RRect.fromRectAndRadius(const Rect.fromLTWH(10.5, 10.5, 6, 6), const Radius.circular(1.5)),
      p,
    );
    final arc = Path()
      ..moveTo(10, 3.5)
      ..quadraticBezierTo(15, 2.5, 15.5, 7.5);
    canvas.drawPath(arc, p);
  }

  @override
  bool shouldRepaint(covariant _ShapesBadgePainter old) => old.color != color;
}
