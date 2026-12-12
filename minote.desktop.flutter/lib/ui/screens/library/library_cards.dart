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
          scale: widget.selected ? 0.96 : (_hovered && !widget.selectionMode ? 1.015 : 1.0),
          duration: const Duration(milliseconds: 180),
          curve: Curves.easeOutCubic,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(
                child: AnimatedContainer(
                  duration: const Duration(milliseconds: 160),
                  curve: Curves.easeOutCubic,
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(14),
                    border: Border.all(
                      color: widget.selected
                          ? t.accent
                          : (_hovered ? t.accent.withValues(alpha: 0.72) : t.border),
                      width: widget.selected ? 2.2 : (_hovered ? 1.5 : 1),
                    ),
                    boxShadow: const [
                      BoxShadow(
                        color: Color(0x18000000),
                        blurRadius: 10,
                        offset: Offset(0, 4),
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
                        value: 'duplicate',
                        child: Text(
                          'Duplicate',
                          style: TextStyle(color: t.textPrimary, fontSize: 13),
                        ),
                      ),
                      PopupMenuItem(
                        value: 'move',
                        child: Text(
                          'Move to Folder...',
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
            alignment: Alignment.topCenter,
            cacheWidth: 320,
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
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final f = widget.folder;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onOpen,
        child: AnimatedScale(
          scale: _hovered ? 1.015 : 1.0,
          duration: const Duration(milliseconds: 180),
          curve: Curves.easeOutCubic,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 160),
            curve: Curves.easeOutCubic,
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
            decoration: BoxDecoration(
              color: t.surface,
              borderRadius: BorderRadius.circular(16),
              border: Border.all(
                color: _hovered ? f.color.withValues(alpha: 0.78) : t.border,
                width: _hovered ? 1.4 : 1,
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
                  hovered: _hovered,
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
                        color: _hovered ? t.hover : Colors.transparent,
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
