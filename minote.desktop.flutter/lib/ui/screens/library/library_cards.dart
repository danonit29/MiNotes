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
  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final d = widget.doc;

    return MiAccessibleTap(
      label: '${d.title}, ${d.subtitle}',
      selected: widget.selected,
      focusColor: t.accent,
      borderRadius: BorderRadius.circular(14),
      onTap: widget.selectionMode ? widget.onToggleSelect : widget.onOpen,
      builder: (ctx, hovered, _) {
        return AnimatedScale(
          scale: widget.selected ? 0.96 : (hovered && !widget.selectionMode ? 1.015 : 1.0),
          duration: miMotionDuration(ctx, 180),
          curve: Curves.easeOutCubic,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(
                child: AnimatedContainer(
                  duration: miMotionDuration(ctx, 160),
                  curve: Curves.easeOutCubic,
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(14),
                    border: Border.all(
                      color: widget.selected
                          ? t.accent
                          : (hovered ? t.accent.withValues(alpha: 0.72) : t.border),
                      width: widget.selected ? 2.2 : (hovered ? 1.5 : 1),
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
                  child: _buildCoverStack(t, d, hovered),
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
        );
      },
    );
  }

  Widget _buildCoverStack(MiNoteTokens t, DocCardModel d, bool hovered) {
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
        if (!widget.selectionMode && (d.isFavorite || hovered))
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
