part of '../library_screen.dart';

const List<Color> _kFolderColors = [
  Color(0xFFF5C242), // Amber
  Color(0xFFEF6C57), // Coral
  Color(0xFFEC4899), // Pink
  Color(0xFF8B5CF6), // Violet
  Color(0xFF3B82F6), // Blue
  Color(0xFF06B6D4), // Cyan
  Color(0xFF22C55E), // Green
  Color(0xFF64748B), // Slate
];

class _FolderGridCard extends StatefulWidget {
  final FolderModel folder;
  final List<DocCardModel> previewDocs;
  final MiNoteTokens tokens;
  final VoidCallback onOpen;
  final VoidCallback? onToggleFavorite;
  final ValueChanged<String>? onFolderAction;
  final ValueChanged<Color>? onChangeColor;
  const _FolderGridCard({
    required this.folder,
    this.previewDocs = const [],
    required this.tokens,
    required this.onOpen,
    this.onToggleFavorite,
    this.onFolderAction,
    this.onChangeColor,
  });

  @override
  State<_FolderGridCard> createState() => _FolderGridCardState();
}

class _FolderGridCardState extends State<_FolderGridCard> {
  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final f = widget.folder;
    return MiAccessibleTap(
      label: 'Folder ${f.name}, ${f.count} ${f.count == 1 ? "note" : "notes"}',
      focusColor: t.accent,
      borderRadius: BorderRadius.circular(16),
      onTap: widget.onOpen,
      builder: (ctx, hovered, _) => AnimatedScale(
        scale: hovered ? 1.015 : 1.0,
        duration: miMotionDuration(ctx, 180),
        curve: Curves.easeOutCubic,
        child: AnimatedContainer(
          duration: miMotionDuration(ctx, 160),
          curve: Curves.easeOutCubic,
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
          decoration: BoxDecoration(
            color: t.surface,
            borderRadius: BorderRadius.circular(16),
            border: Border.all(
              color: hovered ? f.color.withValues(alpha: 0.78) : t.border,
              width: hovered ? 1.4 : 1,
            ),
            boxShadow: const [
              BoxShadow(
                color: Color(0x14000000),
                blurRadius: 10,
                offset: Offset(0, 3),
              ),
            ],
          ),
          child: Row(
            children: [
              _HorizontalFolderPreview(
                base: f.color,
                docs: widget.previewDocs,
                hovered: hovered,
              ),
              const SizedBox(width: 14),
              Expanded(
                child: Column(
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      f.name,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        color: t.textPrimary,
                        fontSize: 15,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    const SizedBox(height: 3),
                    Text(
                      '${f.count} ${f.count == 1 ? "note" : "notes"}',
                      style: TextStyle(
                        color: t.textSecondary,
                        fontSize: 12.5,
                      ),
                    ),
                  ],
                ),
              ),
              Column(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                crossAxisAlignment: CrossAxisAlignment.end,
                children: [
                  GestureDetector(
                    onTap: widget.onToggleFavorite,
                    child: Padding(
                      padding: const EdgeInsets.all(2),
                      child: Icon(
                        f.isFavorite ? Icons.star_rounded : Icons.star_outline_rounded,
                        size: 20,
                        color: f.isFavorite ? const Color(0xFFFBBF24) : t.textSecondary,
                      ),
                    ),
                  ),
                  PopupMenuButton<String>(
                    tooltip: 'Folder Options',
                    padding: EdgeInsets.zero,
                    color: t.surface,
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(14),
                      side: BorderSide(color: t.border),
                    ),
                    onSelected: (act) => widget.onFolderAction?.call(act),
                    itemBuilder: (ctx) => [
                      PopupMenuItem<String>(
                        enabled: false,
                        padding: const EdgeInsets.fromLTRB(10, 8, 10, 6),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            _FolderPopoverActionBtn(
                              icon: Icons.edit_outlined,
                              label: 'Rename',
                              color: t.textPrimary,
                              bg: t.hover,
                              onTap: () => Navigator.of(ctx).pop('rename'),
                            ),
                            const SizedBox(width: 8),
                            _FolderPopoverActionBtn(
                              icon: Icons.delete_outline_rounded,
                              label: 'Delete',
                              color: t.accent,
                              bg: t.hover,
                              onTap: () => Navigator.of(ctx).pop('delete'),
                            ),
                          ],
                        ),
                      ),
                      PopupMenuItem<String>(
                        enabled: false,
                        padding: const EdgeInsets.fromLTRB(12, 4, 12, 10),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Row(
                              children: [
                                Icon(Icons.palette_outlined, size: 15, color: t.textSecondary),
                                const SizedBox(width: 6),
                                Text(
                                  'Change Colour',
                                  style: TextStyle(
                                    color: t.textPrimary,
                                    fontSize: 12.5,
                                    fontWeight: FontWeight.w600,
                                  ),
                                ),
                              ],
                            ),
                            const SizedBox(height: 8),
                            SizedBox(
                              width: 152,
                              child: Wrap(
                                spacing: 8,
                                runSpacing: 8,
                                children: [
                                  for (final col in _kFolderColors)
                                    GestureDetector(
                                      onTap: () {
                                        Navigator.of(ctx).pop();
                                        widget.onChangeColor?.call(col);
                                      },
                                      child: Container(
                                        width: 24,
                                        height: 24,
                                        decoration: BoxDecoration(
                                          color: col,
                                          shape: BoxShape.circle,
                                          border: Border.all(
                                            color: col == f.color
                                                ? Colors.white
                                                : Colors.black26,
                                            width: col == f.color ? 2.2 : 1,
                                          ),
                                        ),
                                      ),
                                    ),
                                ],
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                    child: Container(
                      width: 26,
                      height: 26,
                      alignment: Alignment.center,
                      decoration: BoxDecoration(
                        color: hovered ? t.hover : Colors.transparent,
                        borderRadius: BorderRadius.circular(8),
                      ),
                      child: Icon(
                        Icons.keyboard_arrow_down_rounded,
                        size: 20,
                        color: t.textSecondary,
                      ),
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _FolderPopoverActionBtn extends StatelessWidget {
  final IconData icon;
  final String label;
  final Color color;
  final Color bg;
  final VoidCallback onTap;
  const _FolderPopoverActionBtn({
    required this.icon,
    required this.label,
    required this.color,
    required this.bg,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return Material(
      color: bg,
      borderRadius: BorderRadius.circular(10),
      child: InkWell(
        borderRadius: BorderRadius.circular(10),
        onTap: onTap,
        child: SizedBox(
          width: 72,
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 10),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(icon, size: 18, color: color),
                const SizedBox(height: 4),
                Text(
                  label,
                  style: TextStyle(color: color, fontSize: 12, fontWeight: FontWeight.w600),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _HorizontalFolderPreview extends StatelessWidget {
  final Color base;
  final List<DocCardModel> docs;
  final bool hovered;
  const _HorizontalFolderPreview({
    required this.base,
    required this.docs,
    required this.hovered,
  });

  @override
  Widget build(BuildContext context) {
    final visible = docs.take(3).toList();
    final offsets = switch (visible.length) {
      1 => [19.0],
      2 => [11.0, 26.0],
      _ => [6.0, 19.0, 32.0],
    };
    final angles = switch (visible.length) {
      1 => [-0.05],
      2 => [-0.10, 0.09],
      _ => [-0.14, 0.0, 0.14],
    };

    return SizedBox(
      width: 62,
      height: 50,
      child: Stack(
        clipBehavior: Clip.none,
        children: [
          Positioned.fill(
            child: CustomPaint(painter: _FolderBackPainter(base)),
          ),
          for (var i = 0; i < visible.length; i++)
            AnimatedPositioned(
              duration: const Duration(milliseconds: 190),
              curve: Curves.easeOutCubic,
              left: offsets[i] +
                  (hovered ? (i - (visible.length - 1) * 0.5) * 2.5 : 0.0),
              top: (hovered ? 1.5 : 6.0) -
                  (visible.length == 3 && i == 1 ? 2.0 : 0.0),
              width: 23,
              height: 31,
              child: AnimatedRotation(
                duration: const Duration(milliseconds: 190),
                curve: Curves.easeOutCubic,
                turns: (angles[i] * (hovered ? 1.25 : 1.0)) / 6.283185,
                child: _MiniDocSheet(doc: visible[i]),
              ),
            ),
          Positioned.fill(
            child: CustomPaint(painter: _FolderFrontPainter(base)),
          ),
        ],
      ),
    );
  }
}

class _MiniDocSheet extends StatelessWidget {
  final DocCardModel doc;
  const _MiniDocSheet({required this.doc});

  @override
  Widget build(BuildContext context) {
    final hasThumb = doc.thumbPath != null && doc.thumbPath!.isNotEmpty;
    return Container(
      decoration: BoxDecoration(
        color: doc.isPdf
            ? const Color(0xFFEAF2FB)
            : Color.lerp(Colors.white, doc.spineColor, 0.14),
        borderRadius: BorderRadius.circular(3.5),
        border: Border.all(
          color: Colors.white.withValues(alpha: 0.78),
          width: 0.8,
        ),
        boxShadow: const [
          BoxShadow(
            color: Color(0x28000000),
            blurRadius: 3,
            offset: Offset(0, 1),
          ),
        ],
      ),
      clipBehavior: Clip.antiAlias,
      child: hasThumb
          ? Image.file(
              File(doc.thumbPath!),
              key: ValueKey('folder_prev_${doc.id}_${doc.thumbRev}'),
              fit: BoxFit.cover,
              alignment: Alignment.topCenter,
              cacheWidth: 96,
              filterQuality: FilterQuality.low,
              gaplessPlayback: true,
              errorBuilder: (_, _, _) => const SizedBox.shrink(),
            )
          : Align(
              alignment: Alignment.centerLeft,
              child: Container(
                width: 4,
                color: doc.isPdf ? const Color(0xFF2563EB) : doc.spineColor,
              ),
            ),
    );
  }
}

class _FolderBackPainter extends CustomPainter {
  final Color base;
  _FolderBackPainter(this.base);

  @override
  void paint(Canvas canvas, Size size) {
    final backTop = Color.lerp(base, Colors.black, 0.16)!;
    final backBottom = Color.lerp(base, Colors.black, 0.30)!;
    final w = size.width;
    final h = size.height;
    const r = 7.5;

    // Classic horizontal macOS / Goodnotes folder silhouette
    final path = Path()
      ..moveTo(0, r)
      ..quadraticBezierTo(0, 0, r, 0)
      ..lineTo(w * 0.38, 0)
      ..cubicTo(w * 0.45, 0, w * 0.48, h * 0.14, w * 0.56, h * 0.14)
      ..lineTo(w - r, h * 0.14)
      ..quadraticBezierTo(w, h * 0.14, w, h * 0.14 + r)
      ..lineTo(w, h - r)
      ..quadraticBezierTo(w, h, w - r, h)
      ..lineTo(r, h)
      ..quadraticBezierTo(0, h, 0, h - r)
      ..close();

    final grad = Paint()
      ..shader = LinearGradient(
        begin: Alignment.topCenter,
        end: Alignment.bottomCenter,
        colors: [backTop, backBottom],
      ).createShader(Offset.zero & size);
    canvas.drawPath(path, grad);
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}

class _FolderFrontPainter extends CustomPainter {
  final Color base;
  _FolderFrontPainter(this.base);

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    const r = 8.0;

    final front = RRect.fromRectAndCorners(
      Rect.fromLTWH(0, h * 0.34, w, h * 0.66),
      topLeft: const Radius.circular(6.5),
      topRight: const Radius.circular(6.5),
      bottomLeft: const Radius.circular(r),
      bottomRight: const Radius.circular(r),
    );

    canvas.drawRect(
      Rect.fromLTWH(3, h * 0.34 - 1.5, w - 6, 2.5),
      Paint()..color = Colors.black.withValues(alpha: 0.16),
    );

    final grad = Paint()
      ..shader = LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: [
          Color.lerp(base, Colors.white, 0.22)!,
          base,
          Color.lerp(base, Colors.black, 0.08)!,
        ],
        stops: const [0.0, 0.55, 1.0],
      ).createShader(front.outerRect);
    canvas.drawRRect(front, grad);

    canvas.drawLine(
      Offset(6.5, h * 0.34 + 0.6),
      Offset(w - 6.5, h * 0.34 + 0.6),
      Paint()
        ..strokeWidth = 1.0
        ..color = Colors.white.withValues(alpha: 0.38),
    );
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}
