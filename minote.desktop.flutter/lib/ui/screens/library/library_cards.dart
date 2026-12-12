part of '../library_screen.dart';

class _DocumentGridCard extends StatefulWidget {
  final DocCardModel doc;
  final MiNoteTokens tokens;
  final VoidCallback onOpen;
  final ValueChanged<String> onAction;
  final bool selectionMode;
  final bool selected;
  final VoidCallback? onToggleSelect;
  const _DocumentGridCard({
    required this.doc,
    required this.tokens,
    required this.onOpen,
    required this.onAction,
    this.selectionMode = false,
    this.selected = false,
    this.onToggleSelect,
  });

  @override
  State<_DocumentGridCard> createState() => _DocumentGridCardState();
}

class _DocumentGridCardState extends State<_DocumentGridCard> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final d = widget.doc;

    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.selectionMode ? widget.onToggleSelect : widget.onOpen,
        child: AnimatedScale(
          scale: widget.selected ? 0.96 : 1.0,
          duration: const Duration(milliseconds: 180),
          curve: Curves.easeOutCubic,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(
                child: AnimatedContainer(
                  duration: const Duration(milliseconds: 180),
                  curve: Curves.easeOutCubic,
                  transform: Matrix4.translationValues(
                    0,
                    (_hovered && !widget.selectionMode) ? -3 : 0,
                    0,
                  ),
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(14),
                    border: Border.all(
                      color: widget.selected
                          ? t.accent
                          : (_hovered ? t.accent.withValues(alpha: 0.7) : t.border),
                      width: widget.selected ? 2.2 : (_hovered ? 1.5 : 1),
                    ),
                    boxShadow: [
                      BoxShadow(
                        color: Colors.black.withValues(
                          alpha: _hovered ? 0.22 : 0.08,
                        ),
                        blurRadius: _hovered ? 16 : 8,
                        offset: const Offset(0, 4),
                      ),
                    ],
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: _buildCoverStack(t, d),
                ),
              ),
              const SizedBox(height: 8),
              Row(
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          d.title,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: t.textPrimary,
                            fontSize: 13.5,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        Text(
                          d.subtitle,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: t.textSecondary,
                            fontSize: 11.5,
                          ),
                        ),
                      ],
                    ),
                  ),
                  if (!widget.selectionMode)
                    SizedBox(
                      width: 28,
                      height: 28,
                      child: PopupMenuButton<String>(
                        padding: EdgeInsets.zero,
                        iconSize: 19,
                        icon: LucideIcon(
                          MiIcon.moreVertical,
                          size: 19,
                          color: t.textSecondary,
                        ),
                    color: t.surface,
                    onSelected: widget.onAction,
                    itemBuilder: (_) => [
                      PopupMenuItem(
                        value: 'favorite',
                        child: Text(
                          d.isFavorite ? 'Remove Favorite' : 'Add to Favorites',
                          style: TextStyle(color: t.textPrimary, fontSize: 13),
                        ),
                      ),
                      PopupMenuItem(
                        value: 'rename',
                        child: Text(
                          'Rename',
                          style: TextStyle(color: t.textPrimary, fontSize: 13),
                        ),
                      ),
                      PopupMenuItem(
                        value: 'export_pdf',
                        child: Text(
                          'Export PDF',
                          style: TextStyle(color: t.textPrimary, fontSize: 13),
                        ),
                      ),
                      PopupMenuItem(
                        value: 'export_minote',
                        child: Text(
                          'Export .minote',
                          style: TextStyle(color: t.textPrimary, fontSize: 13),
                        ),
                      ),
                      if (!d.isTrashed)
                        PopupMenuItem(
                          value: 'trash',
                          child: Text(
                            'Move to Trash',
                            style: TextStyle(color: t.accent, fontSize: 13),
                          ),
                        ),
                      if (d.isTrashed)
                        PopupMenuItem(
                          value: 'restore',
                          child: Text(
                            'Restore',
                            style: TextStyle(
                              color: t.textPrimary,
                              fontSize: 13,
                            ),
                          ),
                        ),
                      if (d.isTrashed)
                        PopupMenuItem(
                          value: 'delete',
                          child: Text(
                            'Delete Forever',
                            style: TextStyle(color: t.accent, fontSize: 13),
                          ),
                        ),
                    ],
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

  Widget _buildCoverStack(MiNoteTokens t, DocCardModel d) {
    final fallbackCover = d.isPdf
        ? _PdfMountainCover(title: d.title, accent: t.accent)
        : _NotebookSpineCover(title: d.title, spineColor: d.spineColor);
    final hasThumb = d.thumbPath != null && d.thumbPath!.isNotEmpty;

    return Stack(
      fit: StackFit.expand,
      children: [
        if (hasThumb)
          Image.file(
            File(d.thumbPath!),
            key: ValueKey('${d.id}_${d.thumbRev}'),
            fit: BoxFit.cover,
            filterQuality: FilterQuality.medium,
            gaplessPlayback: true,
            errorBuilder: (_, _, _) => fallbackCover,
          )
        else
          fallbackCover,
        if (widget.selectionMode)
          Positioned(
            left: 8,
            top: 8,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 150),
              curve: Curves.easeOutCubic,
              width: 24,
              height: 24,
              decoration: BoxDecoration(
                color: widget.selected ? t.accent : const Color(0x9918181B),
                shape: BoxShape.circle,
                border: Border.all(
                  color: widget.selected
                      ? Colors.white.withValues(alpha: 0.9)
                      : Colors.white.withValues(alpha: 0.65),
                  width: 1.6,
                ),
              ),
              child: widget.selected
                  ? const Icon(Icons.check_rounded, size: 15, color: Colors.white)
                  : null,
            ),
          )
        else if (d.isPdf && hasThumb)
          Positioned(
            left: 8,
            top: 8,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(
                color: t.accent,
                borderRadius: BorderRadius.circular(5),
              ),
              child: const Text(
                'PDF',
                style: TextStyle(
                  color: Colors.white,
                  fontSize: 9.5,
                  fontWeight: FontWeight.w800,
                ),
              ),
            ),
          ),
        if (!widget.selectionMode && (d.isFavorite || _hovered))
          Positioned(
            right: 7,
            top: 7,
            child: Tooltip(
              message: d.isFavorite ? 'Remove Favorite' : 'Add to Favorites',
              child: Material(
                color: Colors.transparent,
                child: InkWell(
                  customBorder: const CircleBorder(),
                  onTap: () => widget.onAction('favorite'),
                  child: Container(
                    width: 28,
                    height: 28,
                    decoration: BoxDecoration(
                      color: d.isFavorite
                          ? const Color(0xCC18181B)
                          : const Color(0x9918181B),
                      shape: BoxShape.circle,
                      border: Border.all(
                        color: Colors.white.withValues(alpha: 0.22),
                      ),
                    ),
                    child: Icon(
                      d.isFavorite
                          ? Icons.star_rounded
                          : Icons.star_outline_rounded,
                      size: 18,
                      color: d.isFavorite
                          ? const Color(0xFFFBBF24)
                          : Colors.white,
                    ),
                  ),
                ),
              ),
            ),
          ),
        Positioned(
          right: 7,
          bottom: 7,
          child: Container(
            padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2.5),
            decoration: BoxDecoration(
              color: const Color(0xB818181B),
              borderRadius: BorderRadius.circular(999),
              border: Border.all(color: Colors.white.withValues(alpha: 0.14)),
            ),
            child: Text(
              '${d.pageCount}p',
              style: const TextStyle(
                color: Colors.white,
                fontSize: 10.5,
                fontWeight: FontWeight.w700,
              ),
            ),
          ),
        ),
      ],
    );
  }
}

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
  final ValueChanged<Color>? onChangeColor;
  const _FolderGridCard({
    required this.folder,
    this.previewDocs = const [],
    required this.tokens,
    required this.onOpen,
    this.onChangeColor,
  });

  @override
  State<_FolderGridCard> createState() => _FolderGridCardState();
}

class _FolderGridCardState extends State<_FolderGridCard> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onOpen,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 160),
          curve: Curves.easeOutCubic,
          transform: Matrix4.translationValues(0, _hovered ? -3 : 0, 0),
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
          decoration: BoxDecoration(
            color: t.surface,
            borderRadius: BorderRadius.circular(16),
            border: Border.all(
              color: _hovered ? widget.folder.color.withValues(alpha: 0.75) : t.border,
              width: _hovered ? 1.4 : 1,
            ),
            boxShadow: [
              BoxShadow(
                color: Colors.black.withValues(alpha: _hovered ? 0.16 : 0.05),
                blurRadius: _hovered ? 14 : 6,
                offset: const Offset(0, 3),
              ),
            ],
          ),
          child: Row(
            children: [
              _FolderPreviewIcon(
                base: widget.folder.color,
                docs: widget.previewDocs,
                hovered: _hovered,
              ),
              const SizedBox(width: 14),
              Expanded(
                child: Column(
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      widget.folder.name,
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
                      '${widget.folder.count} notes',
                      style: TextStyle(
                        color: t.textSecondary,
                        fontSize: 12.5,
                      ),
                    ),
                  ],
                ),
              ),
              if (widget.onChangeColor != null)
                PopupMenuButton<Color>(
                  tooltip: 'Change Folder Color',
                  padding: EdgeInsets.zero,
                  color: t.surface,
                  onSelected: widget.onChangeColor,
                  itemBuilder: (_) => [
                    PopupMenuItem<Color>(
                      enabled: false,
                      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                      child: SizedBox(
                        width: 152,
                        child: Wrap(
                          spacing: 10,
                          runSpacing: 10,
                          children: [
                            for (final col in _kFolderColors)
                              GestureDetector(
                                onTap: () => Navigator.of(context).pop(col),
                                child: Container(
                                  width: 28,
                                  height: 28,
                                  decoration: BoxDecoration(
                                    color: col,
                                    shape: BoxShape.circle,
                                    border: Border.all(
                                      color: col == widget.folder.color
                                          ? Colors.white
                                          : Colors.black26,
                                      width: col == widget.folder.color ? 2.4 : 1,
                                    ),
                                  ),
                                ),
                              ),
                          ],
                        ),
                      ),
                    ),
                  ],
                  child: Container(
                    width: 28,
                    height: 28,
                    alignment: Alignment.center,
                    decoration: BoxDecoration(
                      color: _hovered ? t.hover : Colors.transparent,
                      shape: BoxShape.circle,
                    ),
                    child: Icon(
                      Icons.palette_outlined,
                      size: 18,
                      color: _hovered ? t.textPrimary : t.textSecondary,
                    ),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class _FolderPreviewIcon extends StatelessWidget {
  final Color base;
  final List<DocCardModel> docs;
  final bool hovered;
  const _FolderPreviewIcon({
    required this.base,
    required this.docs,
    required this.hovered,
  });

  @override
  Widget build(BuildContext context) {
    final visible = docs.take(3).toList();
    // Spread angles & horizontal offsets for up to 3 stacked mini pages inside vertical portfolio
    final offsets = switch (visible.length) {
      1 => [12.0],
      2 => [7.0, 17.0],
      _ => [4.0, 12.0, 20.0],
    };
    final angles = switch (visible.length) {
      1 => [0.0],
      2 => [-0.04, 0.05],
      _ => [-0.07, 0.01, 0.08],
    };

    return SizedBox(
      width: 54,
      height: 74,
      child: Stack(
        clipBehavior: Clip.none,
        children: [
          Positioned.fill(
            child: CustomPaint(painter: _FolderBackPainter(base)),
          ),
          for (var i = 0; i < visible.length; i++)
            AnimatedPositioned(
              duration: const Duration(milliseconds: 180),
              curve: Curves.easeOutCubic,
              left: offsets[i] +
                  (hovered ? (i - (visible.length - 1) * 0.5) * 2.2 : 0.0),
              top: hovered ? 5.0 : 10.5,
              width: 30,
              height: 42,
              child: AnimatedRotation(
                duration: const Duration(milliseconds: 180),
                curve: Curves.easeOutCubic,
                turns: (angles[i] * (hovered ? 1.35 : 1.0)) / 6.283185,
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
        borderRadius: BorderRadius.circular(4),
        border: Border.all(
          color: Colors.black.withValues(alpha: 0.18),
          width: 0.7,
        ),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withValues(alpha: 0.2),
            blurRadius: 3,
            offset: const Offset(0, 1),
          ),
        ],
      ),
      clipBehavior: Clip.antiAlias,
      child: hasThumb
          ? Image.file(
              File(doc.thumbPath!),
              key: ValueKey('folder_prev_${doc.id}_${doc.thumbRev}'),
              fit: BoxFit.cover,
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
    final backColor = Color.lerp(base, Colors.black, 0.28)!;
    final backTop = Color.lerp(base, Colors.black, 0.16)!;
    final w = size.width;
    final h = size.height;
    const r = 7.0;

    // Slender 3:4 vertical portfolio silhouette with compact top-left tab
    final path = Path()
      ..moveTo(0, r)
      ..quadraticBezierTo(0, 0, r, 0)
      ..lineTo(w * 0.34, 0)
      ..cubicTo(w * 0.45, 0, w * 0.48, h * 0.11, w * 0.59, h * 0.11)
      ..lineTo(w - r, h * 0.11)
      ..quadraticBezierTo(w, h * 0.11, w, h * 0.11 + r)
      ..lineTo(w, h - r)
      ..quadraticBezierTo(w, h, w - r, h)
      ..lineTo(r, h)
      ..quadraticBezierTo(0, h, 0, h - r)
      ..close();

    final grad = Paint()
      ..shader = LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: [backTop, backColor],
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
    const r = 7.0;

    // Sloped curved pocket front (higher on left spine, gently scooped toward right)
    final pocket = Path()
      ..moveTo(0, h * 0.42 + r)
      ..quadraticBezierTo(0, h * 0.42, r, h * 0.42)
      ..lineTo(w * 0.24, h * 0.42)
      ..cubicTo(w * 0.42, h * 0.42, w * 0.50, h * 0.50, w * 0.68, h * 0.50)
      ..lineTo(w - r, h * 0.50)
      ..quadraticBezierTo(w, h * 0.50, w, h * 0.50 + r)
      ..lineTo(w, h - r)
      ..quadraticBezierTo(w, h, w - r, h)
      ..lineTo(r, h)
      ..quadraticBezierTo(0, h, 0, h - r)
      ..close();

    // Soft cast shadow onto the tucked-in preview sheets
    canvas.drawPath(
      pocket.shift(const Offset(0, -1.5)),
      Paint()..color = Colors.black.withValues(alpha: 0.16),
    );

    final grad = Paint()
      ..shader = LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: [
          Color.lerp(base, Colors.white, 0.24)!,
          base,
          Color.lerp(base, Colors.black, 0.08)!,
        ],
        stops: const [0.0, 0.55, 1.0],
      ).createShader(Rect.fromLTWH(0, h * 0.42, w, h * 0.58));
    canvas.drawPath(pocket, grad);

    // Subtle left spine crease
    canvas.drawLine(
      Offset(5.5, h * 0.43),
      Offset(5.5, h - 4),
      Paint()
        ..color = Colors.black.withValues(alpha: 0.09)
        ..strokeWidth = 1.0,
    );

    // Crisp specular top highlight along the pocket lip
    final lip = Path()
      ..moveTo(r, h * 0.42 + 0.6)
      ..lineTo(w * 0.24, h * 0.42 + 0.6)
      ..cubicTo(
        w * 0.42,
        h * 0.42 + 0.6,
        w * 0.50,
        h * 0.50 + 0.6,
        w * 0.68,
        h * 0.50 + 0.6,
      )
      ..lineTo(w - r, h * 0.50 + 0.6);
    canvas.drawPath(
      lip,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.1
        ..color = Colors.white.withValues(alpha: 0.36),
    );
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}

class _LiquidBarButton extends StatefulWidget {
  final IconData icon;
  final String label;
  final Color color;
  final Color hoverBg;
  final VoidCallback onTap;
  const _LiquidBarButton({
    required this.icon,
    required this.label,
    required this.color,
    required this.hoverBg,
    required this.onTap,
  });

  @override
  State<_LiquidBarButton> createState() => _LiquidBarButtonState();
}

class _LiquidBarButtonState extends State<_LiquidBarButton> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 140),
          curve: Curves.easeOutCubic,
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
          decoration: BoxDecoration(
            color: _hovered ? widget.hoverBg : Colors.transparent,
            borderRadius: BorderRadius.circular(14),
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(widget.icon, size: 21, color: widget.color),
              const SizedBox(height: 3),
              Text(
                widget.label,
                style: TextStyle(
                  color: widget.color,
                  fontSize: 11.5,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
