part of '../editor_screen.dart';

class _CanvasScenePainter extends CustomPainter {
  final ui.Image? image;
  final double devicePixelRatio;
  final double previewDx;
  final double previewDy;
  final double previewScale;
  final double overscanX;
  final double overscanY;
  _CanvasScenePainter({
    required this.image,
    required this.devicePixelRatio,
    this.previewDx = 0.0,
    this.previewDy = 0.0,
    this.previewScale = 1.0,
    this.overscanX = 0.0,
    this.overscanY = 0.0,
  });

  @override
  void paint(Canvas canvas, Size size) {
    final img = image;
    if (img == null) return;
    final dpr = devicePixelRatio > 0.0 ? devicePixelRatio : 1.0;
    final imgW = img.width.toDouble();
    final imgH = img.height.toDouble();
    final expectedW = (size.width + 2.0 * overscanX) * dpr;
    final expectedH = (size.height + 2.0 * overscanY) * dpr;
    final dpiAligned = (imgW - expectedW).abs() <= 2.5 &&
        (imgH - expectedH).abs() <= 2.5;
    final src = Rect.fromLTWH(0, 0, imgW, imgH);
    final dst = dpiAligned
        ? Rect.fromLTWH(-overscanX, -overscanY, imgW / dpr, imgH / dpr)
        : Rect.fromLTWH(
            -overscanX,
            -overscanY,
            size.width + 2.0 * overscanX,
            size.height + 2.0 * overscanY,
          );

    canvas.save();
    canvas.clipRect(Offset.zero & size);
    final hasTransform = (previewScale - 1.0).abs() > 1e-4 ||
        previewDx.abs() > 0.05 ||
        previewDy.abs() > 0.05;
    if (!hasTransform) {
      canvas.drawImageRect(
        img,
        src,
        dst,
        Paint()..filterQuality = dpiAligned ? FilterQuality.none : FilterQuality.medium,
      );
      canvas.restore();
      return;
    }

    final pureTranslate = (previewScale - 1.0).abs() <= 1e-4;
    canvas.translate(previewDx, previewDy);
    if (!pureTranslate) {
      canvas.scale(previewScale, previewScale);
    }
    canvas.drawImageRect(
      img,
      src,
      dst,
      Paint()
        ..filterQuality =
            pureTranslate ? FilterQuality.low : FilterQuality.medium,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _CanvasScenePainter oldDelegate) =>
      oldDelegate.image != image ||
      oldDelegate.devicePixelRatio != devicePixelRatio ||
      oldDelegate.previewDx != previewDx ||
      oldDelegate.previewDy != previewDy ||
      oldDelegate.previewScale != previewScale ||
      oldDelegate.overscanX != overscanX ||
      oldDelegate.overscanY != overscanY;
}

class _LiveOverlayPainter extends CustomPainter {
  final LivePreviewStroke? liveStroke;
  final List<LivePreviewStroke> pendingStrokes;
  final Offset? hoverPos;
  final double hoverRadius;
  final bool isEraser;
  final bool isLaser;
  final Offset? liveTapeStart;
  final Offset? liveTapeEnd;
  final double tapeHeightPx;
  final Color tapeColor;
  final int version;

  _LiveOverlayPainter({
    required this.liveStroke,
    required this.pendingStrokes,
    required this.hoverPos,
    required this.hoverRadius,
    required this.isEraser,
    required this.isLaser,
    this.liveTapeStart,
    this.liveTapeEnd,
    this.tapeHeightPx = 26.0,
    this.tapeColor = const Color(0xFFF4D680),
    required this.version,
  });

  @override
  void paint(Canvas canvas, Size size) {
    for (final pending in pendingStrokes) {
      _paintStroke(canvas, pending);
    }
    if (liveStroke != null && liveStroke!.pointCount >= 1) {
      _paintStroke(canvas, liveStroke!);
      _paintSnapFeedback(canvas, liveStroke!, size);
    }
    if (liveTapeStart != null && liveTapeEnd != null) {
      final p0 = liveTapeStart!;
      final p1 = liveTapeEnd!;
      final dx = (p1.dx - p0.dx).abs();
      final dy = (p1.dy - p0.dy).abs();
      if (dx >= 6.0 || dy >= 6.0) {
        final Rect rect;
        if (dx >= dy * 2.2 || dy < tapeHeightPx * 0.85) {
          final cy = (p0.dy + p1.dy) * 0.5;
          rect = Rect.fromLTRB(
            math.min(p0.dx, p1.dx),
            cy - tapeHeightPx * 0.5,
            math.max(p0.dx, p1.dx),
            cy + tapeHeightPx * 0.5,
          );
        } else {
          rect = Rect.fromPoints(p0, p1);
        }
        final rr = (rect.height * 0.2).clamp(2.5, 6.0);
        final rrect = RRect.fromRectAndRadius(rect, Radius.circular(rr));
        canvas.drawRRect(rrect, Paint()..color = tapeColor.withValues(alpha: 0.78));
        canvas.drawRRect(
          rrect,
          Paint()
            ..color = Colors.black.withValues(alpha: 0.25)
            ..style = PaintingStyle.stroke
            ..strokeWidth = 1.2,
        );
      }
    }

    if (hoverPos != null) {
      final ringColor = isEraser
          ? const Color(0xFFD33240)
          : (isLaser ? const Color(0xFFEF4444) : const Color(0xFF5A5F6E));
      canvas.drawCircle(
        hoverPos!,
        hoverRadius,
        Paint()
          ..color = ringColor.withValues(alpha: 0.72)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.4,
      );
    }
  }

  void _paintStroke(Canvas canvas, LivePreviewStroke stroke) {
    if (stroke.pointCount < 1) return;
    final pts = stroke.modeledPoints;
    if (pts != null && pts.length >= 3) {
      if (stroke.isHighlighter) {
        final path = Path()..moveTo(pts[0], pts[1]);
        for (var i = 3; i + 2 < pts.length; i += 3) {
          path.lineTo(pts[i], pts[i + 1]);
        }
        canvas.drawPath(
          path,
          Paint()
            ..color = stroke.color.withValues(alpha: 0.35)
            ..style = PaintingStyle.stroke
            ..strokeWidth = pts[2]
            ..strokeCap = StrokeCap.square
            ..strokeJoin = StrokeJoin.round,
        );
      } else if (pts.length < 6) {
        canvas.drawCircle(
          Offset(pts[0], pts[1]),
          pts[2] * 0.5,
          Paint()
            ..color = stroke.color
            ..style = PaintingStyle.fill,
        );
      } else {
        // Render smooth variable-width quads via GPU ui.Vertices (zero CPU Path tessellation)
        var vertices = stroke.cachedVertices;
        if (vertices == null) {
          final n = pts.length ~/ 3;
          final maxFloats = (n - 1) * 12 + n * 18;
          final raw = Float32List(maxFloats);
          var ptr = 0;

          var prevX = pts[0];
          var prevY = pts[1];
          var prevR = math.max(0.25, pts[2] * 0.5);
          var prevPosX = prevX;
          var prevPosY = prevY;
          var prevNegX = prevX;
          var prevNegY = prevY;
          var hasPrevEdge = false;

          for (var i = 1; i < n; i++) {
            final idx = i * 3;
            final x = pts[idx];
            final y = pts[idx + 1];
            final r = math.max(0.25, pts[idx + 2] * 0.5);
            final dx = x - prevX;
            final dy = y - prevY;
            final len = math.sqrt(dx * dx + dy * dy);
            if (len < 0.15 && i < n - 1) {
              continue;
            }
            if (len < 1e-3) {
              continue;
            }
            final nx = -dy / len;
            final ny = dx / len;

            final p0PosX = prevX + nx * prevR;
            final p0PosY = prevY + ny * prevR;
            final p0NegX = prevX - nx * prevR;
            final p0NegY = prevY - ny * prevR;

            final p1PosX = x + nx * r;
            final p1PosY = y + ny * r;
            final p1NegX = x - nx * r;
            final p1NegY = y - ny * r;

            if (hasPrevEdge) {
              raw[ptr++] = prevX;
              raw[ptr++] = prevY;
              raw[ptr++] = prevPosX;
              raw[ptr++] = prevPosY;
              raw[ptr++] = p0PosX;
              raw[ptr++] = p0PosY;

              raw[ptr++] = prevX;
              raw[ptr++] = prevY;
              raw[ptr++] = p0NegX;
              raw[ptr++] = p0NegY;
              raw[ptr++] = prevNegX;
              raw[ptr++] = prevNegY;
            }

            raw[ptr++] = p0PosX;
            raw[ptr++] = p0PosY;
            raw[ptr++] = p1PosX;
            raw[ptr++] = p1PosY;
            raw[ptr++] = p1NegX;
            raw[ptr++] = p1NegY;

            raw[ptr++] = p0PosX;
            raw[ptr++] = p0PosY;
            raw[ptr++] = p1NegX;
            raw[ptr++] = p1NegY;
            raw[ptr++] = p0NegX;
            raw[ptr++] = p0NegY;

            prevX = x;
            prevY = y;
            prevR = r;
            prevPosX = p1PosX;
            prevPosY = p1PosY;
            prevNegX = p1NegX;
            prevNegY = p1NegY;
            hasPrevEdge = true;
          }

          if (ptr >= 6) {
            vertices = ui.Vertices.raw(
              ui.VertexMode.triangles,
              Float32List.sublistView(raw, 0, ptr),
            );
            stroke.cachedVertices = vertices;
          }
        }

        final fillPaint = Paint()
          ..color = stroke.color
          ..style = PaintingStyle.fill
          ..isAntiAlias = true;
        if (vertices != null) {
          canvas.drawVertices(vertices, BlendMode.srcOver, fillPaint);
        }
        canvas.drawCircle(Offset(pts[0], pts[1]), math.max(0.25, pts[2] * 0.5), fillPaint);
        final lastIdx = (pts.length ~/ 3 - 1) * 3;
        canvas.drawCircle(
          Offset(pts[lastIdx], pts[lastIdx + 1]),
          math.max(0.25, pts[lastIdx + 2] * 0.5),
          fillPaint,
        );
      }
    } else {
      final paint = Paint()
        ..color = stroke.isHighlighter
            ? stroke.color.withValues(alpha: 0.35)
            : stroke.color
        ..style = PaintingStyle.stroke
        ..strokeWidth = stroke.width
        ..strokeCap = stroke.isHighlighter ? StrokeCap.square : StrokeCap.round
        ..strokeJoin = StrokeJoin.round;
      canvas.drawPath(stroke.path, paint);
    }
  }

  void _paintSnapFeedback(Canvas canvas, LivePreviewStroke stroke, Size size) {
    final pts = stroke.modeledPoints;
    if (pts == null || pts.length < 6) return;

    if (stroke.snappedAtMs != null) {
      final elapsed = DateTime.now().millisecondsSinceEpoch - stroke.snappedAtMs!;
      if (elapsed >= 0 && elapsed < 240) {
        final t = 1.0 - (elapsed / 240.0);
        final pulsePath = Path()..moveTo(pts[0], pts[1]);
        for (var i = 3; i + 2 < pts.length; i += 3) {
          pulsePath.lineTo(pts[i], pts[i + 1]);
        }
        canvas.drawPath(
          pulsePath,
          Paint()
            ..color = stroke.color.withValues(alpha: 0.32 * t)
            ..style = PaintingStyle.stroke
            ..strokeWidth = pts[2] + 6.5 * t
            ..strokeCap = StrokeCap.round
            ..strokeJoin = StrokeJoin.round,
        );
      }
    }

    final label = stroke.snappedLabel;
    if (label == null || label.isEmpty) return;
    final lastIdx = (pts.length ~/ 3 - 1) * 3;
    final tipX = pts[lastIdx];
    final tipY = pts[lastIdx + 1];

    final tp = TextPainter(
      text: TextSpan(
        text: label,
        style: const TextStyle(
          color: Colors.white,
          fontSize: 10.5,
          fontWeight: FontWeight.w600,
          letterSpacing: 0.2,
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();

    final badgeW = tp.width + 14.0;
    final badgeH = tp.height + 6.0;
    final double bx = (tipX + 12.0)
        .clamp(6.0, math.max(6.0, size.width - badgeW - 6.0))
        .toDouble();
    final double by = (tipY - badgeH - 10.0)
        .clamp(6.0, math.max(6.0, size.height - badgeH - 6.0))
        .toDouble();
    final rect = RRect.fromRectAndRadius(
      Rect.fromLTWH(bx, by, badgeW, badgeH),
      const Radius.circular(6),
    );
    canvas.drawRRect(
      rect,
      Paint()..color = const Color(0xCC18181B),
    );
    canvas.drawRRect(
      rect,
      Paint()
        ..color = Colors.white.withValues(alpha: 0.22)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.8,
    );
    tp.paint(canvas, Offset(bx + 7.0, by + 3.0));
  }

  @override
  bool shouldRepaint(covariant _LiveOverlayPainter oldDelegate) =>
      oldDelegate.version != version;
}
