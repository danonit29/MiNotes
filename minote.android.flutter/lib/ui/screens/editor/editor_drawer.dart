part of '../editor_screen.dart';

class _EditorLeftDrawer extends StatefulWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final TextEditingController searchCtrl;
  const _EditorLeftDrawer({
    required this.controller,
    required this.tokens,
    required this.searchCtrl,
  });

  @override
  State<_EditorLeftDrawer> createState() => _EditorLeftDrawerState();
}

class _EditorLeftDrawerState extends State<_EditorLeftDrawer> {
  static const double _maxCardWidth = 132.0;
  static const double _minCardHeight = 48.0;
  static const double _maxCardHeight = 196.0;
  static const double _cardBottomSpacing = 12.0;
  static const double _cardLabelGap = 4.0;
  static const double _cardLabelHeight = 18.0;
  static const double _pageListPaddingTop = 4.0;
  static const Duration _visibleThumbDebounceDuration = Duration(milliseconds: 80);

  final ScrollController _pagesScrollCtrl = ScrollController();
  final ScrollController _bookmarksScrollCtrl = ScrollController();
  Timer? _visibleThumbDebounce;

  int _lastSyncedPage = -1;
  int _lastSyncedPageCount = -1;
  String? _lastSyncedDocId;
  String _lastSyncedTab = '';
  bool _lastDrawerOpen = false;

  // Prefix-sum offset caches: length == list.length + 1
  List<double> _pagesOffsets = const [0.0];
  int _pagesLayoutSig = 0;
  List<double> _bookmarksOffsets = const [0.0];
  int _bookmarksLayoutSig = 0;

  static Size _thumbCardSize(double aspectRatio) {
    final aspect = aspectRatio.clamp(0.25, 4.0);
    double w = _maxCardWidth;
    double h = w / aspect;
    if (h > _maxCardHeight) {
      h = _maxCardHeight;
      w = h * aspect;
    } else if (h < _minCardHeight) {
      h = _minCardHeight;
      w = (h * aspect).clamp(36.0, _maxCardWidth);
    }
    return Size(w, h);
  }

  static double _itemExtentFor(PageMetaModel p) {
    final card = _thumbCardSize(p.aspectRatio);
    return card.height + _cardLabelGap + _cardLabelHeight + _cardBottomSpacing;
  }

  static int _computeLayoutSig(List<PageMetaModel> list, String? docId) {
    return Object.hash(
      docId,
      list.length,
      Object.hashAll(
        list.map((p) => Object.hash(p.index, p.widthPt, p.heightPt, p.rotationDeg)),
      ),
    );
  }

  static List<double> _buildOffsets(List<PageMetaModel> list) {
    final offsets = List<double>.filled(list.length + 1, 0.0);
    var acc = 0.0;
    for (var i = 0; i < list.length; i++) {
      offsets[i] = acc;
      acc += _itemExtentFor(list[i]);
    }
    offsets[list.length] = acc;
    return offsets;
  }

  static int _indexForOffset(List<double> offsets, double offset) {
    final count = offsets.length - 1;
    if (count <= 0) return 0;
    if (offset <= 0.0) return 0;
    final lastIdx = count - 1;
    if (offset >= offsets[lastIdx]) return lastIdx;
    var lo = 0;
    var hi = lastIdx;
    while (lo < hi) {
      final mid = (lo + hi + 1) >> 1;
      if (offsets[mid] <= offset) {
        lo = mid;
      } else {
        hi = mid - 1;
      }
    }
    return lo;
  }

  List<double> _offsetsFor(List<PageMetaModel> list, {required bool onlyBookmarks}) {
    final sig = _computeLayoutSig(list, widget.controller.activeDocId);
    if (onlyBookmarks) {
      if (sig != _bookmarksLayoutSig || _bookmarksOffsets.length != list.length + 1) {
        _bookmarksLayoutSig = sig;
        _bookmarksOffsets = _buildOffsets(list);
      }
      return _bookmarksOffsets;
    }
    if (sig != _pagesLayoutSig || _pagesOffsets.length != list.length + 1) {
      _pagesLayoutSig = sig;
      _pagesOffsets = _buildOffsets(list);
    }
    return _pagesOffsets;
  }

  @override
  void initState() {
    super.initState();
    _pagesScrollCtrl.addListener(_onScrollChanged);
    _bookmarksScrollCtrl.addListener(_onScrollChanged);
    widget.controller.hudNotifier.addListener(_onControllerSync);
    widget.controller.shellNotifier.addListener(_onControllerSync);
    _scheduleSync(immediate: true, requestThumbs: true);
  }

  @override
  void didUpdateWidget(covariant _EditorLeftDrawer oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller.hudNotifier.removeListener(_onControllerSync);
      oldWidget.controller.shellNotifier.removeListener(_onControllerSync);
      widget.controller.hudNotifier.addListener(_onControllerSync);
      widget.controller.shellNotifier.addListener(_onControllerSync);
      _scheduleSync(immediate: true, requestThumbs: true);
    } else {
      _onControllerSync();
    }
  }

  @override
  void dispose() {
    _visibleThumbDebounce?.cancel();
    _pagesScrollCtrl.removeListener(_onScrollChanged);
    _bookmarksScrollCtrl.removeListener(_onScrollChanged);
    widget.controller.hudNotifier.removeListener(_onControllerSync);
    widget.controller.shellNotifier.removeListener(_onControllerSync);
    _pagesScrollCtrl.dispose();
    _bookmarksScrollCtrl.dispose();
    super.dispose();
  }

  void _onScrollChanged() {
    _visibleThumbDebounce?.cancel();
    _visibleThumbDebounce = Timer(_visibleThumbDebounceDuration, () {
      if (!mounted) return;
      _requestVisibleRange();
    });
  }

  void _onControllerSync() {
    final c = widget.controller;
    final docChanged = _lastSyncedDocId != c.activeDocId;
    final countChanged = _lastSyncedPageCount != c.pageCount;
    final tabChanged = _lastSyncedTab != c.editorSidebarTab;
    final pageChanged = _lastSyncedPage != c.currentPage;
    final drawerOpened = !_lastDrawerOpen && c.editorDrawerOpen;
    if (!docChanged && !countChanged && !tabChanged && !pageChanged && !drawerOpened) {
      _lastDrawerOpen = c.editorDrawerOpen;
      return;
    }
    _scheduleSync(
      immediate: docChanged || tabChanged || drawerOpened,
      requestThumbs: docChanged || countChanged || tabChanged || drawerOpened || pageChanged,
    );
  }

  void _scheduleSync({required bool immediate, required bool requestThumbs}) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _syncScrollToCurrentPage(immediate: immediate);
      if (requestThumbs) {
        _requestVisibleRange();
      }
    });
  }

  void _syncScrollToCurrentPage({required bool immediate}) {
    final c = widget.controller;
    final tab = c.editorSidebarTab;
    _lastSyncedDocId = c.activeDocId;
    _lastSyncedPageCount = c.pageCount;
    _lastSyncedTab = tab;
    _lastSyncedPage = c.currentPage;
    _lastDrawerOpen = c.editorDrawerOpen;

    if (!c.editorDrawerOpen || (tab != 'pages' && tab != 'bookmarks')) return;
    final onlyBookmarks = tab == 'bookmarks';
    final scrollCtrl = onlyBookmarks ? _bookmarksScrollCtrl : _pagesScrollCtrl;
    if (!scrollCtrl.hasClients) return;

    final list = onlyBookmarks
        ? c.pagesMeta.where((p) => p.bookmarked).toList()
        : c.pagesMeta;
    final pos = list.indexWhere((p) => p.index == c.currentPage);
    if (pos < 0) return;

    final offsets = _offsetsFor(list, onlyBookmarks: onlyBookmarks);
    final position = scrollCtrl.position;
    final itemTop = _pageListPaddingTop + offsets[pos];
    final itemBottom = _pageListPaddingTop + offsets[pos + 1];
    final itemExtent = itemBottom - itemTop;
    final viewport = position.viewportDimension;
    final currentOffset = position.pixels;

    final isFullyVisible = itemTop >= currentOffset + 8.0 &&
        itemBottom <= currentOffset + viewport - 8.0;
    if (!immediate && isFullyVisible) return;

    final target = (itemTop - (viewport - itemExtent) / 2.0)
        .clamp(position.minScrollExtent, position.maxScrollExtent);
    if ((target - currentOffset).abs() < 1.0) return;

    if (immediate) {
      scrollCtrl.jumpTo(target);
    } else {
      scrollCtrl.animateTo(
        target,
        duration: const Duration(milliseconds: 220),
        curve: Curves.easeOutCubic,
      );
    }
  }

  void _requestVisibleRange() {
    final c = widget.controller;
    final tab = c.editorSidebarTab;
    if (!c.editorDrawerOpen || c.activeIsTextDoc || (tab != 'pages' && tab != 'bookmarks')) {
      return;
    }
    final onlyBookmarks = tab == 'bookmarks';
    final scrollCtrl = onlyBookmarks ? _bookmarksScrollCtrl : _pagesScrollCtrl;
    final list = onlyBookmarks
        ? c.pagesMeta.where((p) => p.bookmarked).toList()
        : c.pagesMeta;
    if (list.isEmpty) return;

    if (!scrollCtrl.hasClients) {
      if (onlyBookmarks) {
        c.requestThumbnailPages(list.take(12).map((p) => p.index).toList());
      } else {
        final anchor = c.currentPage.clamp(0, list.length - 1);
        final f = (anchor - 4).clamp(0, list.length - 1);
        final l = (anchor + 8).clamp(f, list.length - 1);
        c.requestVisibleThumbnails(list[f].index, list[l].index);
      }
      return;
    }

    final offsets = _offsetsFor(list, onlyBookmarks: onlyBookmarks);
    final position = scrollCtrl.position;
    final startOffset = (position.pixels - _pageListPaddingTop).clamp(0.0, double.infinity);
    final endOffset = startOffset + position.viewportDimension;
    final firstPos = _indexForOffset(offsets, startOffset);
    final lastPos = _indexForOffset(offsets, endOffset);

    if (onlyBookmarks) {
      final bufFirst = (firstPos - 2).clamp(0, list.length - 1);
      final bufLast = (lastPos + 2).clamp(bufFirst, list.length - 1);
      c.requestThumbnailPages([
        for (var i = bufFirst; i <= bufLast; i++) list[i].index,
      ]);
    } else {
      c.requestVisibleThumbnails(list[firstPos].index, list[lastPos].index);
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    final t = widget.tokens;
    return Column(
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(4, 4, 4, 4),
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: Row(
              children: [
                for (final item in const [
                  ('pages', MiIcon.layoutGrid, 'Pages'),
                  ('bookmarks', MiIcon.bookmark, 'Bookmarks'),
                  ('outline', MiIcon.layers, 'Outline'),
                  ('search', MiIcon.search, 'Search PDF'),
                ])
                  AnimatedIconBtn(
                    lucideIcon: item.$2,
                    tokens: t,
                    size: 32,
                    iconSize: 16,
                    active: c.editorSidebarTab == item.$1,
                    tooltip: item.$3,
                    onTap: () {
                      if (c.editorSidebarTab != item.$1) {
                        c.setEditorSidebarTab(item.$1);
                      }
                    },
                  ),
                AnimatedIconBtn(
                  lucideIcon: MiIcon.chevronLeft,
                  tokens: t,
                  size: 28,
                  iconSize: 16,
                  tooltip: 'Hide Drawer',
                  onTap: c.toggleEditorDrawer,
                ),
              ],
            ),
          ),
        ),
        Divider(color: t.border, height: 1),
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 8, 8, 6),
          child: Row(
            children: [
              Text(
                switch (c.editorSidebarTab) {
                  'bookmarks' => 'Bookmarks',
                  'outline' => 'Outline',
                  'search' => 'Search PDF',
                  _ => 'Pages',
                },
                style: TextStyle(
                  color: t.textPrimary,
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                ),
              ),
              const Spacer(),
              if (c.editorSidebarTab == 'pages') ...[
                AnimatedIconBtn(
                  lucideIcon: MiIcon.plusCircle,
                  tokens: t,
                  size: 26,
                  tooltip: 'Add Bookmark',
                  onTap: () => c.dispatch({'cmd': 'toggle_bookmark', 'index': c.currentPage}),
                ),
                AnimatedIconBtn(
                  lucideIcon: MiIcon.plus,
                  tokens: t,
                  size: 26,
                  tooltip: 'Insert Blank Page',
                  onTap: () => c.dispatch({'cmd': 'insert_blank_page'}, refreshThumbs: true),
                ),
              ],
            ],
          ),
        ),
        Expanded(
          child: ListenableBuilder(
            listenable: c.thumbsNotifier,
            builder: (context, _) => AnimatedSwitcher(
              duration: const Duration(milliseconds: 160),
              child: switch (c.editorSidebarTab) {
                'outline' => _buildOutline(c, t),
                'search' => _buildSearch(c, t),
                _ => _buildPagesList(c, t, onlyBookmarks: c.editorSidebarTab == 'bookmarks'),
              },
            ),
          ),
        ),
        Container(
          height: 50,
          decoration: BoxDecoration(border: Border(top: BorderSide(color: t.border))),
          child: Row(
            mainAxisAlignment: MainAxisAlignment.spaceEvenly,
            children: [
              AnimatedIconBtn(
                lucideIcon: MiIcon.chevronLeft,
                tokens: t,
                size: 28,
                enabled: c.currentPage > 0,
                onTap: () => c.dispatch({'cmd': 'go_to_page', 'index': c.currentPage - 1}),
              ),
              Text(
                '${c.currentPage + 1} / ${c.pageCount}',
                style: TextStyle(
                  color: t.textPrimary,
                  fontSize: 12,
                  fontWeight: FontWeight.w500,
                ),
              ),
              AnimatedIconBtn(
                lucideIcon: MiIcon.chevronRight,
                tokens: t,
                size: 28,
                enabled: c.currentPage + 1 < c.pageCount,
                onTap: () => c.dispatch({'cmd': 'go_to_page', 'index': c.currentPage + 1}),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _buildPagesList(MiNoteController c, MiNoteTokens t, {required bool onlyBookmarks}) {
    final list = onlyBookmarks
        ? c.pagesMeta.where((p) => p.bookmarked).toList()
        : c.pagesMeta;
    if (list.isEmpty) {
      return Center(
        child: Text(
          'No bookmarked pages',
          style: TextStyle(color: t.textSecondary, fontSize: 12),
        ),
      );
    }
    final offsets = _offsetsFor(list, onlyBookmarks: onlyBookmarks);
    return ListView.builder(
      key: ValueKey('pages_$onlyBookmarks'),
      controller: onlyBookmarks ? _bookmarksScrollCtrl : _pagesScrollCtrl,
      itemExtentBuilder: (idx, _) {
        if (idx < 0 || idx + 1 >= offsets.length) return null;
        return offsets[idx + 1] - offsets[idx];
      },
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: _pageListPaddingTop),
      itemCount: list.length,
      itemBuilder: (context, idx) {
        final p = list[idx];
        final active = p.index == c.currentPage;
        final thumb = c.pageThumbs[p.index];
        final cardSize = _thumbCardSize(p.aspectRatio);
        return Padding(
          padding: const EdgeInsets.only(bottom: _cardBottomSpacing),
          child: GestureDetector(
            onTap: () => c.dispatch({'cmd': 'go_to_page', 'index': p.index}),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.center,
              children: [
                Container(
                  width: cardSize.width,
                  height: cardSize.height,
                  decoration: BoxDecoration(
                    color: Colors.white,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(
                      color: active ? t.accent : t.border,
                      width: active ? 2.2 : 1,
                    ),
                    boxShadow: [
                      BoxShadow(
                        color: Colors.black.withValues(alpha: t.isDark ? 0.25 : 0.06),
                        blurRadius: 6,
                        offset: const Offset(0, 2),
                      ),
                    ],
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: Stack(
                    children: [
                      Positioned.fill(
                        child: thumb != null
                            ? RawImage(image: thumb, fit: BoxFit.contain)
                            : Container(color: Colors.white),
                      ),
                      if (p.bookmarked)
                        Positioned(
                          right: 4,
                          top: 4,
                          child: GestureDetector(
                            onTap: () => c.dispatch({'cmd': 'toggle_bookmark', 'index': p.index}),
                            child: Icon(
                              Icons.bookmark_rounded,
                              size: 14,
                              color: t.accent,
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
                const SizedBox(height: _cardLabelGap),
                SizedBox(
                  height: _cardLabelHeight,
                  child: Text(
                    p.label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      color: active ? t.accent : t.textSecondary,
                      fontSize: 11.5,
                      fontWeight: active ? FontWeight.w700 : FontWeight.w500,
                    ),
                  ),
                ),
              ],
            ),
          ),
        );
      },
    );
  }

  Widget _buildOutline(MiNoteController c, MiNoteTokens t) {
    if (c.outline.isEmpty) {
      return Center(
        child: Text('No outline entries', style: TextStyle(color: t.textSecondary, fontSize: 12)),
      );
    }
    return ListView.builder(
      key: const ValueKey('outline'),
      padding: const EdgeInsets.symmetric(horizontal: 8),
      itemCount: c.outline.length,
      itemBuilder: (context, idx) {
        final item = c.outline[idx];
        return ListTile(
          dense: true,
          contentPadding: EdgeInsets.only(left: 8.0 + item.indent * 12.0, right: 8),
          title: Text(
            item.title,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(color: t.textPrimary, fontSize: 12),
          ),
          onTap: item.pageIndex >= 0
              ? () => c.dispatch({'cmd': 'go_to_page', 'index': item.pageIndex})
              : null,
        );
      },
    );
  }

  Widget _buildSearch(MiNoteController c, MiNoteTokens t) {
    final searchCtrl = widget.searchCtrl;
    return Padding(
      key: const ValueKey('search'),
      padding: const EdgeInsets.all(10),
      child: Column(
        children: [
          TextField(
            controller: searchCtrl,
            style: TextStyle(color: t.textPrimary, fontSize: 12.5),
            decoration: InputDecoration(
              hintText: 'Find text in PDF...',
              hintStyle: TextStyle(color: t.textSecondary, fontSize: 12.5),
              filled: true,
              fillColor: t.surface,
              isDense: true,
              border: OutlineInputBorder(
                borderRadius: BorderRadius.circular(8),
                borderSide: BorderSide(color: t.border),
              ),
              suffixIcon: IconButton(
                icon: Icon(Icons.search_rounded, size: 17, color: t.accent),
                onPressed: () => c.dispatch({'cmd': 'search_pdf', 'query': searchCtrl.text}),
              ),
            ),
            onSubmitted: (q) => c.dispatch({'cmd': 'search_pdf', 'query': q}),
          ),
          const SizedBox(height: 8),
          if (c.activeIsPdf)
            Row(
              children: [
                Expanded(
                  child: OutlinedButton(
                    onPressed: () => c.dispatch({'cmd': 'merge_pdf'}),
                    child: Text('Merge', style: TextStyle(color: t.textPrimary, fontSize: 11.5)),
                  ),
                ),
                const SizedBox(width: 6),
                Expanded(
                  child: OutlinedButton(
                    onPressed: () => c.dispatch({'cmd': 'split_pdf'}),
                    child: Text('Split', style: TextStyle(color: t.textPrimary, fontSize: 11.5)),
                  ),
                ),
              ],
            ),
          const SizedBox(height: 8),
          Expanded(
            child: ListView.builder(
              itemCount: c.searchHits.length,
              itemBuilder: (context, idx) {
                final hit = c.searchHits[idx];
                return InkWell(
                  onTap: () => c.dispatch({'cmd': 'go_to_page', 'index': hit.pageIndex}),
                  child: Container(
                    margin: const EdgeInsets.only(bottom: 6),
                    padding: const EdgeInsets.all(8),
                    decoration: BoxDecoration(
                      color: t.surface,
                      borderRadius: BorderRadius.circular(8),
                      border: Border.all(color: t.border),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          'Page ${hit.pageIndex + 1}',
                          style: TextStyle(
                            color: t.accent,
                            fontSize: 11,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                        const SizedBox(height: 2),
                        Text(
                          hit.snippet,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(color: t.textPrimary, fontSize: 11.5),
                        ),
                      ],
                    ),
                  ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }
}
