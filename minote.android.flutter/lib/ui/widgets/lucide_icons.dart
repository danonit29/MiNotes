import 'package:material_ui/material_ui.dart';

/// Crisp Lucide-style stroke icons rendered natively via [CustomPainter] on a 24x24 viewBox.
/// Zero external package dependency; uniform stroke width and rounded caps matching the UI design.
enum MiIcon {
  home,
  panelLeft,
  undo,
  redo,
  hand,
  pen,
  ballpoint,
  pencil,
  highlighter,
  eraser,
  lasso,
  image,
  type,
  moreHorizontal,
  moreVertical,
  sliders,
  layers,
  filePlus,
  fileText,
  bookOpen,
  layoutGrid,
  squarePen,
  download,
  exportDoc,
  maximize,
  minimize,
  bookmark,
  search,
  folder,
  star,
  trash,
  settings,
  plus,
  plusCircle,
  chevronDown,
  chevronLeft,
  chevronRight,
  chevronsLeft,
  chevronsRight,
  close,
  check,
  alertCircle,
}

class LucideIcon extends StatelessWidget {
  final MiIcon icon;
  final double size;
  final Color? color;
  final double strokeWidth;

  const LucideIcon(
    this.icon, {
    super.key,
    this.size = 18,
    this.color,
    this.strokeWidth = 1.65,
  });

  @override
  Widget build(BuildContext context) {
    final resolvedColor = color ?? IconTheme.of(context).color ?? Colors.white;
    return SizedBox(
      width: size,
      height: size,
      child: CustomPaint(
        painter: _LucidePainter(
          icon: icon,
          color: resolvedColor,
          strokeWidth: strokeWidth,
        ),
      ),
    );
  }
}

class _LucidePainter extends CustomPainter {
  final MiIcon icon;
  final Color color;
  final double strokeWidth;

  _LucidePainter({
    required this.icon,
    required this.color,
    required this.strokeWidth,
  });

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 24.0;
    canvas.save();
    canvas.scale(scale, size.height / 24.0);

    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    switch (icon) {
      case MiIcon.home:
        _drawPoly(canvas, paint, [
          const Offset(3, 10),
          const Offset(12, 3),
          const Offset(21, 10),
          const Offset(21, 20),
          const Offset(15, 20),
          const Offset(15, 14),
          const Offset(9, 14),
          const Offset(9, 20),
          const Offset(3, 20),
        ], close: true);

      case MiIcon.panelLeft:
        canvas.drawRRect(
          RRect.fromRectAndRadius(const Rect.fromLTWH(3, 3, 18, 18), const Radius.circular(2)),
          paint,
        );
        canvas.drawLine(const Offset(9, 3), const Offset(9, 21), paint);

      case MiIcon.undo:
        canvas.drawLine(const Offset(3, 7), const Offset(3, 13), paint);
        canvas.drawLine(const Offset(3, 13), const Offset(9, 13), paint);
        final p = Path()
          ..moveTo(3, 13)
          ..cubicTo(5.5, 7, 13, 6, 17.5, 9.5)
          ..cubicTo(20, 11.5, 21, 15, 20, 18);
        canvas.drawPath(p, paint);

      case MiIcon.redo:
        canvas.drawLine(const Offset(21, 7), const Offset(21, 13), paint);
        canvas.drawLine(const Offset(21, 13), const Offset(15, 13), paint);
        final p = Path()
          ..moveTo(21, 13)
          ..cubicTo(18.5, 7, 11, 6, 6.5, 9.5)
          ..cubicTo(4, 11.5, 3, 15, 4, 18);
        canvas.drawPath(p, paint);

      case MiIcon.hand:
        final p = Path()
          ..moveTo(18, 11)
          ..lineTo(18, 6)
          ..arcToPoint(const Offset(15, 6), radius: const Radius.circular(1.5), clockwise: false)
          ..lineTo(15, 10)
          ..lineTo(15, 4.5)
          ..arcToPoint(const Offset(12, 4.5), radius: const Radius.circular(1.5), clockwise: false)
          ..lineTo(12, 10)
          ..lineTo(12, 5.5)
          ..arcToPoint(const Offset(9, 5.5), radius: const Radius.circular(1.5), clockwise: false)
          ..lineTo(9, 12)
          ..lineTo(7.2, 10.2)
          ..arcToPoint(const Offset(5, 12.4), radius: const Radius.circular(1.6), clockwise: false)
          ..lineTo(8.5, 18.5)
          ..cubicTo(10, 20.5, 12, 21, 14.5, 21)
          ..cubicTo(18.5, 21, 20, 18, 20, 14)
          ..lineTo(20, 11)
          ..arcToPoint(const Offset(18, 11), radius: const Radius.circular(1), clockwise: false);
        canvas.drawPath(p, paint);

      case MiIcon.pen:
        // Classic fountain pen nib with collar, ink slit, and breather hole.
        final p = Path()
          ..moveTo(12, 19)
          ..lineTo(19, 12)
          ..lineTo(22, 15)
          ..lineTo(15, 22)
          ..close();
        canvas.drawPath(p, paint);
        final nib = Path()
          ..moveTo(18, 13)
          ..lineTo(16.5, 5.5)
          ..lineTo(2, 2)
          ..lineTo(5.5, 16.5)
          ..lineTo(13, 18);
        canvas.drawPath(nib, paint);
        canvas.drawLine(const Offset(2, 2), const Offset(9.5, 9.5), paint);
        canvas.drawCircle(const Offset(11, 11), 1.8, paint);

      case MiIcon.ballpoint:
        // Clickable ballpoint pen with pocket clip, tapered cone, and ball tip.
        final body = Path()
          ..moveTo(15.5, 4.5)
          ..lineTo(19.5, 8.5)
          ..lineTo(8.5, 19.5)
          ..lineTo(3.0, 21.0)
          ..lineTo(4.5, 15.5)
          ..close();
        canvas.drawPath(body, paint);
        // Clicker cap & pocket clip
        canvas.drawLine(const Offset(17.5, 6.5), const Offset(20.0, 4.0), paint);
        canvas.drawLine(const Offset(14.5, 5.5), const Offset(10.5, 9.5), paint);
        // Conical tip collar & ball dot
        canvas.drawLine(const Offset(4.8, 15.8), const Offset(8.2, 19.2), paint);
        canvas.drawCircle(const Offset(2.8, 21.2), 0.7, paint);

      case MiIcon.pencil:
        // Wooden pencil with flat eraser cap and sharpened graphite cone.
        final p = Path()
          ..moveTo(17, 3)
          ..arcToPoint(const Offset(21, 7), radius: const Radius.circular(2.8))
          ..lineTo(7.5, 20.5)
          ..lineTo(2, 22)
          ..lineTo(3.5, 16.5)
          ..close();
        canvas.drawPath(p, paint);
        canvas.drawLine(const Offset(15, 5), const Offset(19, 9), paint);
        canvas.drawLine(const Offset(4.2, 16.0), const Offset(8.0, 19.8), paint);

      case MiIcon.highlighter:
        final p = Path()
          ..moveTo(9, 11)
          ..lineTo(15, 17)
          ..lineTo(21, 11)
          ..lineTo(15, 5)
          ..close();
        canvas.drawPath(p, paint);
        final tip = Path()
          ..moveTo(9, 11)
          ..lineTo(5, 15)
          ..lineTo(4, 20)
          ..lineTo(9, 19)
          ..lineTo(13, 15);
        canvas.drawPath(tip, paint);
        canvas.drawLine(const Offset(3, 21), const Offset(11, 21), paint);

      case MiIcon.eraser:
        final p = Path()
          ..moveTo(7, 21)
          ..lineTo(2.5, 16.5)
          ..cubicTo(1.8, 15.8, 1.8, 14.7, 2.5, 14)
          ..lineTo(13, 3.5)
          ..cubicTo(13.7, 2.8, 14.8, 2.8, 15.5, 3.5)
          ..lineTo(20.5, 8.5)
          ..cubicTo(21.2, 9.2, 21.2, 10.3, 20.5, 11)
          ..lineTo(11, 21)
          ..close();
        canvas.drawPath(p, paint);
        canvas.drawLine(const Offset(11, 21), const Offset(21, 21), paint);
        canvas.drawLine(const Offset(6.5, 10.5), const Offset(13.5, 17.5), paint);

      case MiIcon.lasso:
        canvas.drawOval(const Rect.fromLTWH(3, 4, 18, 12), paint);
        final tail = Path()
          ..moveTo(9, 16)
          ..cubicTo(9, 19, 12, 21, 14, 21);
        canvas.drawPath(tail, paint);
        canvas.drawCircle(const Offset(9, 16), 1.5, paint);

      case MiIcon.image:
        canvas.drawRRect(
          RRect.fromRectAndRadius(const Rect.fromLTWH(3, 3, 18, 18), const Radius.circular(2)),
          paint,
        );
        canvas.drawCircle(const Offset(9, 9), 2, paint);
        final m = Path()
          ..moveTo(21, 15)
          ..lineTo(16, 10)
          ..lineTo(5, 21);
        canvas.drawPath(m, paint);

      case MiIcon.type:
        canvas.drawLine(const Offset(4, 7), const Offset(4, 4), paint);
        canvas.drawLine(const Offset(4, 4), const Offset(20, 4), paint);
        canvas.drawLine(const Offset(20, 4), const Offset(20, 7), paint);
        canvas.drawLine(const Offset(12, 4), const Offset(12, 20), paint);
        canvas.drawLine(const Offset(9, 20), const Offset(15, 20), paint);

      case MiIcon.moreHorizontal:
        final fill = Paint()..color = color..style = PaintingStyle.fill;
        canvas.drawCircle(const Offset(5, 12), 1.4, fill);
        canvas.drawCircle(const Offset(12, 12), 1.4, fill);
        canvas.drawCircle(const Offset(19, 12), 1.4, fill);

      case MiIcon.moreVertical:
        final fill = Paint()..color = color..style = PaintingStyle.fill;
        canvas.drawCircle(const Offset(12, 5), 1.4, fill);
        canvas.drawCircle(const Offset(12, 12), 1.4, fill);
        canvas.drawCircle(const Offset(12, 19), 1.4, fill);

      case MiIcon.sliders:
        canvas.drawLine(const Offset(21, 4), const Offset(14, 4), paint);
        canvas.drawLine(const Offset(10, 4), const Offset(3, 4), paint);
        canvas.drawLine(const Offset(14, 2), const Offset(14, 6), paint);
        canvas.drawLine(const Offset(21, 12), const Offset(12, 12), paint);
        canvas.drawLine(const Offset(8, 12), const Offset(3, 12), paint);
        canvas.drawLine(const Offset(8, 10), const Offset(8, 14), paint);
        canvas.drawLine(const Offset(21, 20), const Offset(16, 20), paint);
        canvas.drawLine(const Offset(12, 20), const Offset(3, 20), paint);
        canvas.drawLine(const Offset(16, 18), const Offset(16, 22), paint);

      case MiIcon.layers:
        _drawPoly(canvas, paint, [
          const Offset(12, 2),
          const Offset(22, 7),
          const Offset(12, 12),
          const Offset(2, 7),
        ], close: true);
        _drawPoly(canvas, paint, [
          const Offset(2, 12),
          const Offset(12, 17),
          const Offset(22, 12),
        ]);
        _drawPoly(canvas, paint, [
          const Offset(2, 17),
          const Offset(12, 22),
          const Offset(22, 17),
        ]);

      case MiIcon.filePlus:
        _drawPoly(canvas, paint, [
          const Offset(14, 2),
          const Offset(6, 2),
          const Offset(4, 4),
          const Offset(4, 20),
          const Offset(6, 22),
          const Offset(18, 22),
          const Offset(20, 20),
          const Offset(20, 8),
        ], close: true);
        canvas.drawLine(const Offset(14, 2), const Offset(14, 8), paint);
        canvas.drawLine(const Offset(14, 8), const Offset(20, 8), paint);
        canvas.drawLine(const Offset(12, 12), const Offset(12, 18), paint);
        canvas.drawLine(const Offset(9, 15), const Offset(15, 15), paint);

      case MiIcon.fileText:
        _drawPoly(canvas, paint, [
          const Offset(14, 2),
          const Offset(6, 2),
          const Offset(4, 4),
          const Offset(4, 20),
          const Offset(6, 22),
          const Offset(18, 22),
          const Offset(20, 20),
          const Offset(20, 8),
        ], close: true);
        canvas.drawLine(const Offset(14, 2), const Offset(14, 8), paint);
        canvas.drawLine(const Offset(14, 8), const Offset(20, 8), paint);
        canvas.drawLine(const Offset(8, 13), const Offset(16, 13), paint);
        canvas.drawLine(const Offset(8, 17), const Offset(14, 17), paint);

      case MiIcon.bookOpen:
        final p = Path()
          ..moveTo(2, 4)
          ..lineTo(9, 4)
          ..cubicTo(10.8, 4, 12, 5.2, 12, 7)
          ..lineTo(12, 20)
          ..cubicTo(11, 18.8, 9.5, 18, 8, 18)
          ..lineTo(2, 18)
          ..close();
        canvas.drawPath(p, paint);
        final p2 = Path()
          ..moveTo(22, 4)
          ..lineTo(15, 4)
          ..cubicTo(13.2, 4, 12, 5.2, 12, 7)
          ..lineTo(12, 20)
          ..cubicTo(13, 18.8, 14.5, 18, 16, 18)
          ..lineTo(22, 18)
          ..close();
        canvas.drawPath(p2, paint);

      case MiIcon.layoutGrid:
        canvas.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(3, 3, 7, 7), const Radius.circular(1.5)), paint);
        canvas.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(14, 3, 7, 7), const Radius.circular(1.5)), paint);
        canvas.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(14, 14, 7, 7), const Radius.circular(1.5)), paint);
        canvas.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(3, 14, 7, 7), const Radius.circular(1.5)), paint);

      case MiIcon.squarePen:
        final box = Path()
          ..moveTo(12, 3)
          ..lineTo(5, 3)
          ..arcToPoint(const Offset(3, 5), radius: const Radius.circular(2), clockwise: false)
          ..lineTo(3, 19)
          ..arcToPoint(const Offset(5, 21), radius: const Radius.circular(2), clockwise: false)
          ..lineTo(19, 21)
          ..arcToPoint(const Offset(21, 19), radius: const Radius.circular(2), clockwise: false)
          ..lineTo(21, 12);
        canvas.drawPath(box, paint);
        final pen = Path()
          ..moveTo(18.5, 2.5)
          ..arcToPoint(const Offset(21.5, 5.5), radius: const Radius.circular(2.1))
          ..lineTo(12, 15)
          ..lineTo(8, 16)
          ..lineTo(9, 12)
          ..close();
        canvas.drawPath(pen, paint);

      case MiIcon.download:
        canvas.drawLine(const Offset(12, 3), const Offset(12, 15), paint);
        _drawPoly(canvas, paint, [const Offset(7, 10), const Offset(12, 15), const Offset(17, 10)]);
        _drawPoly(canvas, paint, [
          const Offset(21, 15),
          const Offset(21, 19),
          const Offset(19, 21),
          const Offset(5, 21),
          const Offset(3, 19),
          const Offset(3, 15),
        ]);

      case MiIcon.exportDoc:
        canvas.drawLine(const Offset(12, 15), const Offset(12, 3), paint);
        _drawPoly(canvas, paint, [const Offset(7, 8), const Offset(12, 3), const Offset(17, 8)]);
        _drawPoly(canvas, paint, [
          const Offset(21, 15),
          const Offset(21, 19),
          const Offset(19, 21),
          const Offset(5, 21),
          const Offset(3, 19),
          const Offset(3, 15),
        ]);

      case MiIcon.maximize:
        _drawPoly(canvas, paint, [const Offset(15, 3), const Offset(21, 3), const Offset(21, 9)]);
        _drawPoly(canvas, paint, [const Offset(9, 21), const Offset(3, 21), const Offset(3, 15)]);
        canvas.drawLine(const Offset(21, 3), const Offset(14, 10), paint);
        canvas.drawLine(const Offset(3, 21), const Offset(10, 14), paint);

      case MiIcon.minimize:
        _drawPoly(canvas, paint, [const Offset(4, 14), const Offset(10, 14), const Offset(10, 20)]);
        _drawPoly(canvas, paint, [const Offset(20, 10), const Offset(14, 10), const Offset(14, 4)]);
        canvas.drawLine(const Offset(14, 10), const Offset(21, 3), paint);
        canvas.drawLine(const Offset(3, 21), const Offset(10, 14), paint);

      case MiIcon.bookmark:
        _drawPoly(canvas, paint, [
          const Offset(19, 21),
          const Offset(12, 16),
          const Offset(5, 21),
          const Offset(5, 5),
          const Offset(7, 3),
          const Offset(17, 3),
          const Offset(19, 5),
        ], close: true);

      case MiIcon.search:
        canvas.drawCircle(const Offset(11, 11), 7.5, paint);
        canvas.drawLine(const Offset(16.5, 16.5), const Offset(21, 21), paint);

      case MiIcon.folder:
        _drawPoly(canvas, paint, [
          const Offset(4, 20),
          const Offset(20, 20),
          const Offset(22, 18),
          const Offset(22, 8),
          const Offset(20, 6),
          const Offset(12, 6),
          const Offset(10, 4),
          const Offset(4, 4),
          const Offset(2, 6),
          const Offset(2, 18),
        ], close: true);

      case MiIcon.star:
        _drawPoly(canvas, paint, [
          const Offset(12, 2),
          const Offset(15.09, 8.26),
          const Offset(22, 9.27),
          const Offset(17, 14.14),
          const Offset(18.18, 21.02),
          const Offset(12, 17.77),
          const Offset(5.82, 21.02),
          const Offset(7, 14.14),
          const Offset(2, 9.27),
          const Offset(8.91, 8.26),
        ], close: true);

      case MiIcon.trash:
        canvas.drawLine(const Offset(3, 6), const Offset(21, 6), paint);
        _drawPoly(canvas, paint, [
          const Offset(8, 6),
          const Offset(8, 3),
          const Offset(16, 3),
          const Offset(16, 6),
        ]);
        _drawPoly(canvas, paint, [
          const Offset(19, 6),
          const Offset(18, 20),
          const Offset(16, 21),
          const Offset(8, 21),
          const Offset(6, 20),
          const Offset(5, 6),
        ]);
        canvas.drawLine(const Offset(10, 11), const Offset(10, 17), paint);
        canvas.drawLine(const Offset(14, 11), const Offset(14, 17), paint);

      case MiIcon.settings:
        canvas.drawCircle(const Offset(12, 12), 3, paint);
        final gear = Path()
          ..addOval(Rect.fromCircle(center: const Offset(12, 12), radius: 7.5));
        canvas.drawPath(gear, paint);
        for (int i = 0; i < 8; i++) {
          canvas.save();
          canvas.translate(12, 12);
          canvas.rotate(i * 3.14159265 / 4.0);
          canvas.drawLine(const Offset(0, -7.5), const Offset(0, -10), paint);
          canvas.restore();
        }

      case MiIcon.plus:
        canvas.drawLine(const Offset(12, 5), const Offset(12, 19), paint);
        canvas.drawLine(const Offset(5, 12), const Offset(19, 12), paint);

      case MiIcon.plusCircle:
        canvas.drawCircle(const Offset(12, 12), 9.5, paint);
        canvas.drawLine(const Offset(12, 8), const Offset(12, 16), paint);
        canvas.drawLine(const Offset(8, 12), const Offset(16, 12), paint);

      case MiIcon.chevronDown:
        _drawPoly(canvas, paint, [const Offset(6, 9), const Offset(12, 15), const Offset(18, 9)]);

      case MiIcon.chevronLeft:
        _drawPoly(canvas, paint, [const Offset(15, 18), const Offset(9, 12), const Offset(15, 6)]);

      case MiIcon.chevronRight:
        _drawPoly(canvas, paint, [const Offset(9, 18), const Offset(15, 12), const Offset(9, 6)]);

      case MiIcon.chevronsLeft:
        _drawPoly(canvas, paint, [const Offset(11, 17), const Offset(6, 12), const Offset(11, 7)]);
        _drawPoly(canvas, paint, [const Offset(18, 17), const Offset(13, 12), const Offset(18, 7)]);

      case MiIcon.chevronsRight:
        _drawPoly(canvas, paint, [const Offset(13, 17), const Offset(18, 12), const Offset(13, 7)]);
        _drawPoly(canvas, paint, [const Offset(6, 17), const Offset(11, 12), const Offset(6, 7)]);

      case MiIcon.close:
        canvas.drawLine(const Offset(6, 6), const Offset(18, 18), paint);
        canvas.drawLine(const Offset(18, 6), const Offset(6, 18), paint);

      case MiIcon.check:
        _drawPoly(canvas, paint, [const Offset(5, 12), const Offset(10, 17), const Offset(20, 7)]);

      case MiIcon.alertCircle:
        canvas.drawCircle(const Offset(12, 12), 9.5, paint);
        canvas.drawLine(const Offset(12, 8), const Offset(12, 12.5), paint);
        canvas.drawCircle(const Offset(12, 16), 0.7, paint);
    }

    canvas.restore();
  }

  void _drawPoly(Canvas canvas, Paint paint, List<Offset> pts, {bool close = false}) {
    if (pts.isEmpty) return;
    final p = Path()..moveTo(pts.first.dx, pts.first.dy);
    for (int i = 1; i < pts.length; i++) {
      p.lineTo(pts[i].dx, pts[i].dy);
    }
    if (close) p.close();
    canvas.drawPath(p, paint);
  }

  @override
  bool shouldRepaint(covariant _LucidePainter oldDelegate) =>
      oldDelegate.icon != icon ||
      oldDelegate.color != color ||
      oldDelegate.strokeWidth != strokeWidth;
}
