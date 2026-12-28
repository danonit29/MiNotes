part of '../editor_screen.dart';

class _EditorLeftDrawer extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final TextEditingController searchCtrl;
  const _EditorLeftDrawer({
    required this.controller,
    required this.tokens,
    required this.searchCtrl,
  });

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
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
    return ListView.builder(
      key: ValueKey('pages_$onlyBookmarks'),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 4),
      itemCount: list.length,
      itemBuilder: (context, idx) {
        final p = list[idx];
        final active = p.index == c.currentPage;
        final thumb = c.pageThumbs[p.index];
        return Padding(
          padding: const EdgeInsets.only(bottom: 12),
          child: GestureDetector(
            onTap: () => c.dispatch({'cmd': 'go_to_page', 'index': p.index}),
            child: Column(
              children: [
                Container(
                  height: 86,
                  width: 132,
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
                const SizedBox(height: 4),
                Text(
                  p.label,
                  style: TextStyle(
                    color: active ? t.accent : t.textSecondary,
                    fontSize: 11.5,
                    fontWeight: active ? FontWeight.w700 : FontWeight.w500,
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
