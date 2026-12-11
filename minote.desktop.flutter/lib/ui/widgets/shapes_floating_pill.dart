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
    final bg = t.isDark ? const Color(0xFF1E1E22) : const Color(0xFF26262B);
    final fg = Colors.white;
    final muted = Colors.white54;
    final isShape = c.activeTool == 'shape';

    return Material(
      color: Colors.transparent,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            height: 44,
            padding: const EdgeInsets.symmetric(horizontal: 8),
            decoration: BoxDecoration(
              color: bg,
              borderRadius: BorderRadius.circular(22),
              border: Border.all(color: Colors.white12),
              boxShadow: const [
                BoxShadow(
                  color: Colors.black45,
                  blurRadius: 16,
                  offset: Offset(0, 6),
                ),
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
                  color: Colors.white24,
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
                  color: Colors.white24,
                ),
                _PillIconButton(
                  tooltip: 'Cycle Shape Stroke Width (${c.strokeWidthPt.toStringAsFixed(1)} px)',
                  active: false,
                  accent: t.accent,
                  onTap: () {
                    const widths = [1.5, 3.0, 5.5, 9.0];
                    final curIdx = widths.indexWhere((w) => (w - c.strokeWidthPt).abs() < 0.4);
                    final next = widths[(curIdx + 1) % widths.length];
                    c.dispatch({'cmd': 'set_stroke_width', 'width': next});
                  },
                  child: CustomPaint(
                    size: const Size(20, 20),
                    painter: _WidthGlyphPainter(c.strokeWidthPt),
                  ),
                ),
                _PillIconButton(
                  tooltip: 'More Shapes (Line, Arrow, 2D Axes, Math Grid, Smart Shape)',
                  active: _showExtra,
                  accent: t.accent,
                  onTap: () => setState(() => _showExtra = !_showExtra),
                  child: Icon(
                    _showExtra ? Icons.keyboard_arrow_up_rounded : Icons.keyboard_arrow_down_rounded,
                    color: fg,
                    size: 18,
                  ),
                ),
              ],
            ),
          ),
          if (_showExtra)
            Container(
              margin: const EdgeInsets.only(top: 6, left: 140),
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              decoration: BoxDecoration(
                color: bg,
                borderRadius: BorderRadius.circular(14),
                border: Border.all(color: Colors.white12),
                boxShadow: const [BoxShadow(color: Colors.black38, blurRadius: 12)],
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (final ex in const [
                    ('line', 'Line'),
                    ('arrow', 'Arrow'),
                    ('coord_2d', '2D Axes'),
                    ('grid', 'Math Grid'),
                  ])
                    Padding(
                      padding: const EdgeInsets.only(right: 4),
                      child: InkWell(
                        borderRadius: BorderRadius.circular(10),
                        onTap: () {
                          c.dispatch({'cmd': 'select_shape_tool', 'kind': ex.$1});
                          setState(() => _showExtra = false);
                        },
                        child: Container(
                          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
                          decoration: BoxDecoration(
                            color: isShape && c.activeShapeKind == ex.$1 ? t.accent : Colors.white10,
                            borderRadius: BorderRadius.circular(10),
                          ),
                          child: Text(
                            ex.$2,
                            style: const TextStyle(
                              color: Colors.white,
                              fontSize: 12,
                              fontWeight: FontWeight.w500,
                            ),
                          ),
                        ),
                      ),
                    ),
                  InkWell(
                    borderRadius: BorderRadius.circular(10),
                    onTap: () {
                      c.dispatch({'cmd': 'select_tool', 'tool': 'smart_shape'});
                      setState(() => _showExtra = false);
                    },
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
                      decoration: BoxDecoration(
                        color: c.activeTool == 'smart_shape' ? t.accent : Colors.white10,
                        borderRadius: BorderRadius.circular(10),
                      ),
                      child: const Text(
                        'Auto Smart',
                        style: TextStyle(
                          color: Colors.white,
                          fontSize: 12,
                          fontWeight: FontWeight.w500,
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
  _WidthGlyphPainter(this.widthPt);

  @override
  void paint(Canvas canvas, Size size) {
    final activeIdx = widthPt <= 2.2 ? 0 : (widthPt <= 4.2 ? 1 : 2);
    final thicknesses = [1.2, 2.2, 3.4];
    for (var i = 0; i < 3; i++) {
      final y = 5.0 + i * 5.0;
      final p = Paint()
        ..color = i == activeIdx ? Colors.white : Colors.white38
        ..strokeWidth = thicknesses[i]
        ..strokeCap = StrokeCap.round;
      canvas.drawLine(Offset(3, y), Offset(size.width - 3, y), p);
    }
  }

  @override
  bool shouldRepaint(covariant _WidthGlyphPainter old) => old.widthPt != widthPt;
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
