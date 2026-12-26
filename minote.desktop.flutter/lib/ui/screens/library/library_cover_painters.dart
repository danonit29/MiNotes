part of '../library_screen.dart';

class _NotebookSpineCover extends StatelessWidget {
  final String title;
  final Color spineColor;
  const _NotebookSpineCover({required this.title, required this.spineColor});

  @override
  Widget build(BuildContext context) {
    final paperTint = Color.lerp(Colors.white, spineColor, 0.05)!;
    final paperEdge = Color.lerp(paperTint, const Color(0xFFD8DCE6), 0.25)!;
    return Container(
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [Colors.white, paperTint, paperEdge],
          stops: const [0.0, 0.55, 1.0],
        ),
      ),
      child: Stack(
        children: [
          Positioned(
            left: 0,
            top: 0,
            bottom: 0,
            width: 15,
            child: Container(
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  colors: [
                    Color.lerp(spineColor, Colors.black, 0.16)!,
                    Color.lerp(spineColor, Colors.white, 0.18)!,
                    spineColor,
                    Color.lerp(spineColor, Colors.black, 0.22)!,
                  ],
                  stops: const [0.0, 0.28, 0.65, 1.0],
                ),
              ),
            ),
          ),
          Positioned(
            left: 15,
            top: 0,
            bottom: 0,
            width: 8,
            child: Container(
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  colors: [
                    Colors.white.withValues(alpha: 0.45),
                    Colors.black.withValues(alpha: 0.09),
                    Colors.transparent,
                  ],
                  stops: const [0.0, 0.35, 1.0],
                ),
              ),
            ),
          ),
          Center(
            child: Padding(
              padding: const EdgeInsets.only(left: 18, right: 14),
              child: Transform.rotate(
                angle: -0.05,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      title,
                      textAlign: TextAlign.center,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        color: Color(0xFF1E222B),
                        fontSize: 16,
                        fontWeight: FontWeight.w700,
                        fontStyle: FontStyle.italic,
                        height: 1.15,
                      ),
                    ),
                    const SizedBox(height: 6),
                    Container(
                      width: 68,
                      height: 2.5,
                      decoration: BoxDecoration(
                        color: spineColor.withValues(alpha: 0.85),
                        borderRadius: BorderRadius.circular(2),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _PdfMountainCover extends StatelessWidget {
  final String title;
  final Color accent;
  const _PdfMountainCover({required this.title, required this.accent});

  @override
  Widget build(BuildContext context) {
    final formattedTitle = title
        .replaceAll('.pdf', '')
        .replaceFirst('University Physics', 'University\nPhysics');
    return Stack(
      fit: StackFit.expand,
      children: [
        CustomPaint(painter: _AlpineCoverPainter()),
        Padding(
          padding: const EdgeInsets.fromLTRB(14, 12, 12, 12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Expanded(
                    child: Padding(
                      padding: const EdgeInsets.only(top: 2, right: 8),
                      child: Text(
                        formattedTitle,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          color: Colors.white,
                          fontSize: 16.5,
                          fontWeight: FontWeight.w700,
                          height: 1.12,
                          shadows: [
                            Shadow(color: Colors.black38, blurRadius: 6),
                          ],
                        ),
                      ),
                    ),
                  ),
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 7,
                      vertical: 3,
                    ),
                    decoration: BoxDecoration(
                      color: accent,
                      borderRadius: BorderRadius.circular(5),
                    ),
                    child: const Text(
                      'PDF',
                      style: TextStyle(
                        color: Colors.white,
                        fontSize: 10,
                        fontWeight: FontWeight.w800,
                      ),
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class _AlpineCoverPainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final bg = Paint()
      ..shader = const LinearGradient(
        begin: Alignment.topCenter,
        end: Alignment.bottomCenter,
        colors: [Color(0xFF215188), Color(0xFF4F87C0), Color(0xFF9AC2E6)],
        stops: [0.0, 0.55, 1.0],
      ).createShader(Offset.zero & size);
    canvas.drawRect(Offset.zero & size, bg);

    final ridge = Path()
      ..moveTo(0, size.height)
      ..lineTo(0, size.height * 0.68)
      ..lineTo(size.width * 0.24, size.height * 0.55)
      ..lineTo(size.width * 0.48, size.height * 0.66)
      ..lineTo(size.width * 0.68, size.height * 0.52)
      ..lineTo(size.width, size.height * 0.65)
      ..lineTo(size.width, size.height)
      ..close();
    canvas.drawPath(ridge, Paint()..color = const Color(0xFF335B88));

    final mountain = Path()
      ..moveTo(0, size.height)
      ..lineTo(0, size.height * 0.78)
      ..lineTo(size.width * 0.26, size.height * 0.60)
      ..lineTo(size.width * 0.44, size.height * 0.72)
      ..lineTo(size.width * 0.72, size.height * 0.42)
      ..lineTo(size.width, size.height * 0.66)
      ..lineTo(size.width, size.height)
      ..close();
    canvas.drawPath(mountain, Paint()..color = const Color(0xFF142944));

    final snowMain = Path()
      ..moveTo(size.width * 0.72, size.height * 0.42)
      ..lineTo(size.width * 0.59, size.height * 0.58)
      ..lineTo(size.width * 0.69, size.height * 0.54)
      ..lineTo(size.width * 0.73, size.height * 0.60)
      ..lineTo(size.width * 0.84, size.height * 0.55)
      ..close();
    canvas.drawPath(
      snowMain,
      Paint()..color = Colors.white.withValues(alpha: 0.94),
    );

    final snowLeft = Path()
      ..moveTo(size.width * 0.26, size.height * 0.60)
      ..lineTo(size.width * 0.16, size.height * 0.68)
      ..lineTo(size.width * 0.25, size.height * 0.65)
      ..lineTo(size.width * 0.34, size.height * 0.68)
      ..close();
    canvas.drawPath(
      snowLeft,
      Paint()..color = Colors.white.withValues(alpha: 0.82),
    );
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}
