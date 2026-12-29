import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../../core/bridge/android_platform.dart';
import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';
import '../dialogs/settings_dialog.dart';
import '../widgets/lucide_icons.dart';
import '../widgets/window_chrome.dart';

part 'library/library_sidebar_widgets.dart';
part 'library/library_cards.dart';
part 'library/library_cover_painters.dart';
part 'library/library_folder_cards.dart';
part 'library/library_selection_bar.dart';
part 'library/library_dialogs.dart';

class LibraryScreen extends StatefulWidget {
  final MiNoteController controller;
  final FocusNode searchFocusNode;
  const LibraryScreen({
    super.key,
    required this.controller,
    required this.searchFocusNode,
  });

  @override
  State<LibraryScreen> createState() => _LibraryScreenState();
}

class _LibraryScreenState extends State<LibraryScreen> {
  final TextEditingController _searchCtrl = TextEditingController();
  bool _showNewMenu = false;
  bool _selectMode = false;
  bool _showTreeFiles = false;
  final double _sidebarWidth = 248.0;
  final Set<String> _selectedDocIds = <String>{};
  bool _toastVisible = false;
  String _toastMessage = '';
  bool _toastIsError = false;
  Timer? _toastTimer;

  @override
  void initState() {
    super.initState();
    widget.controller.toastNotifier.addListener(_onToastEvent);
  }

  void _onToastEvent() {
    if (!mounted || widget.controller.inEditor) return;
    final c = widget.controller;
    _toastTimer?.cancel();
    setState(() {
      _toastMessage = c.statusMessage;
      _toastIsError = c.statusIsError;
      _toastVisible = true;
    });
    _toastTimer = Timer(Duration(milliseconds: c.statusIsError ? 4200 : 2800), () {
      if (!mounted) return;
      setState(() => _toastVisible = false);
    });
  }

  @override
  void dispose() {
    _toastTimer?.cancel();
    widget.controller.toastNotifier.removeListener(_onToastEvent);
    _searchCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    return ListenableBuilder(
      listenable: Listenable.merge([c.libraryNotifier, c.shellNotifier]),
      builder: (context, _) {
        final t = c.tokens;
        final width = MediaQuery.sizeOf(context).width;
        final isPhoneLayout = width < 600;
        final isCompactRail = width < 720 && !isPhoneLayout;
        final effectiveCollapsed = c.sidebarCollapsed || isCompactRail;
        final sidebarWidth = effectiveCollapsed ? 68.0 : _sidebarWidth;
        return GestureDetector(
      onTap: () {
        if (_showNewMenu) setState(() => _showNewMenu = false);
      },
      child: Container(
        color: t.appBg,
        child: Column(
          children: [
            Expanded(
              child: Row(
          children: [
            // ==================== LEFT NAVIGATION SIDEBAR (Tablets >= 600dp) ====================
            if (!isPhoneLayout)
            AnimatedContainer(
              duration: const Duration(milliseconds: 200),
              curve: Curves.easeOutCubic,
              width: sidebarWidth,
              decoration: BoxDecoration(
                color: t.sidebar,
                border: Border(right: BorderSide(color: t.border)),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  // Top header with brand + collapse icon
                  Padding(
                    padding: const EdgeInsets.fromLTRB(14, 14, 10, 12),
                    child: Row(
                      children: [
                        if (!effectiveCollapsed) ...[
                          MiNoteBrandMark(size: 30, tokens: t),
                          const SizedBox(width: 10),
                          Expanded(
                            child: Text(
                              'MiNotes',
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                color: t.textPrimary,
                                fontSize: 18,
                                fontWeight: FontWeight.w700,
                                letterSpacing: -0.3,
                              ),
                            ),
                          ),
                          ],
                          AnimatedIconBtn(
                            lucideIcon: c.sidebarCollapsed
                                ? MiIcon.chevronsRight
                                : MiIcon.chevronsLeft,
                            tokens: t,
                            tooltip: c.sidebarCollapsed ? 'Expand sidebar' : 'Collapse sidebar',
                          onTap: c.toggleSidebar,
                        ),
                      ],
                    ),
                  ),

                  // Primary Navigation Items
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    child: Column(
                      children: [
                        _SidebarNavItem(
                          icon: MiIcon.folder,
                          label: 'Documents',
                          collapsed: effectiveCollapsed,
                          selected: c.libraryFilter == 'all',
                          tokens: t,
                          onTap: () => c.dispatch(
                              {'cmd': 'set_library_filter', 'filter': 'all', 'folder_id': ''}),
                        ),
                        const SizedBox(height: 3),
                        _SidebarNavItem(
                          icon: MiIcon.star,
                          label: 'Favorites',
                          collapsed: effectiveCollapsed,
                          selected: c.libraryFilter == 'favorites',
                          tokens: t,
                          onTap: () => c.dispatch({
                            'cmd': 'set_library_filter',
                            'filter': 'favorites',
                            'folder_id': '',
                          }),
                        ),
                        const SizedBox(height: 3),
                        _SidebarNavItem(
                          icon: MiIcon.trash,
                          label: 'Trash',
                          collapsed: effectiveCollapsed,
                          selected: c.libraryFilter == 'trash',
                          tokens: t,
                          onTap: () => c.dispatch(
                              {'cmd': 'set_library_filter', 'filter': 'trash', 'folder_id': ''}),
                        ),
                      ],
                    ),
                  ),

                  const SizedBox(height: 12),
                  Divider(color: t.border, height: 1, indent: 14, endIndent: 14),
                  const SizedBox(height: 12),

                  // Folders Header (TREE + Documents tree toggle + New Folder +)
                  if (!effectiveCollapsed)
                    Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 16),
                      child: Row(
                        children: [
                          Text(
                            'TREE',
                            style: TextStyle(
                              color: t.textSecondary,
                              fontSize: 12,
                              fontWeight: FontWeight.w700,
                              letterSpacing: 0.6,
                            ),
                          ),
                          const Spacer(),
                          AnimatedIconBtn(
                            icon: Icons.description_outlined,
                            active: _showTreeFiles,
                            tokens: t,
                            size: 28,
                            tooltip: _showTreeFiles
                                ? 'Hide files in folders'
                                : 'Show files in folders',
                            onTap: () =>
                                setState(() => _showTreeFiles = !_showTreeFiles),
                          ),
                          const SizedBox(width: 2),
                          AnimatedIconBtn(
                            lucideIcon: MiIcon.plus,
                            tokens: t,
                            size: 28,
                            tooltip: 'New Folder',
                            onTap: () => _showNewFolderDialog(context),
                          ),
                        ],
                      ),
                    ),

                  // Folders List
                  Expanded(
                    child: ListView.builder(
                      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                      itemCount: c.folders.length,
                      itemBuilder: (context, idx) {
                        final f = c.folders[idx];
                        final selected =
                            c.libraryFilter == 'folder' && c.activeFolderId == f.id;
                        final childDocs = _showTreeFiles
                            ? c.treeDocs
                                .where((td) => td.folderId == f.id)
                                .toList()
                            : const <TreeDocModel>[];
                        return _FolderNavRow(
                          folder: f,
                          collapsed: effectiveCollapsed,
                          selected: selected,
                          tokens: t,
                          showFiles: _showTreeFiles,
                          childDocs: childDocs,
                          onOpenDoc: (docId) =>
                              c.dispatch({'cmd': 'open_document', 'id': docId}),
                          onTap: () => c.dispatch({
                            'cmd': 'set_library_filter',
                            'filter': 'folder',
                            'folder_id': f.id,
                          }),
                        );
                      },
                    ),
                  ),

                  // Bottom Dark/Light Mode + Settings
                  Divider(color: t.border, height: 1),
                  Padding(
                    padding: const EdgeInsets.fromLTRB(10, 8, 10, 10),
                    child: Column(
                      children: [
                        _SidebarNavItem(
                          materialIcon: c.isDark
                              ? Icons.wb_sunny_outlined
                              : Icons.dark_mode_outlined,
                          label: c.isDark ? 'Light Mode' : 'Dark Mode',
                          collapsed: effectiveCollapsed,
                          selected: false,
                          tokens: t,
                          onTap: () => c.dispatch({'cmd': 'toggle_theme'}),
                        ),
                        const SizedBox(height: 2),
                        _SidebarNavItem(
                          icon: MiIcon.settings,
                          label: 'Settings',
                          collapsed: effectiveCollapsed,
                          selected: false,
                          tokens: t,
                          onTap: () => _openSettings(context),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),

            // ==================== RIGHT CONTENT AREA ====================
            Expanded(
              child: Stack(
                children: [
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      // Top Browser-style Tab Strip (when tabs are open) or sleek Window Drag Bar
                      if (c.openTabs.isNotEmpty)
                        MiNoteBrowserTabStrip(
                          tokens: t,
                          tabs: c.openTabs,
                          homeActive: true,
                          onHomeTap: () {},
                          onSwitchTab: (id) =>
                              c.dispatch({'cmd': 'switch_tab', 'id': id}),
                          onCloseTab: (id) =>
                              c.dispatch({'cmd': 'close_tab', 'id': id}),
                          onNewTab: () =>
                              c.dispatch({'cmd': 'create_new', 'kind': 'notebook'}),
                          onRenameTab: (id, title) => c.dispatch({
                            'cmd': 'rename_document',
                            'id': id,
                            'title': title,
                          }),
                        )
                      else
                        const SizedBox(height: 12),

                      // Header Row: Title + Pill Search + "+ New v"
                      Padding(
                        padding: EdgeInsets.fromLTRB(
                          isPhoneLayout ? 12 : (isCompactRail ? 14 : 32),
                          6,
                          isPhoneLayout ? 12 : (isCompactRail ? 14 : 32),
                          isPhoneLayout ? 10 : 18,
                        ),
                        child: Row(
                          children: [
                            Expanded(
                              child: Text(
                                _sectionTitle(c),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  color: t.textPrimary,
                                  fontSize: isPhoneLayout ? 20 : (isCompactRail ? 22 : 28),
                                  fontWeight: FontWeight.w700,
                                  letterSpacing: -0.5,
                                ),
                              ),
                            ),
                            SizedBox(width: isPhoneLayout ? 8 : 14),
                            Container(
                              width: isPhoneLayout ? 124 : (isCompactRail ? 150 : 260),
                              height: 38,
                              padding: const EdgeInsets.symmetric(horizontal: 13),
                              decoration: BoxDecoration(
                                color: t.surface.withValues(alpha: t.isDark ? 0.82 : 0.92),
                                borderRadius: BorderRadius.circular(999),
                                border: Border.all(color: t.border),
                                boxShadow: [
                                  BoxShadow(
                                    color: Colors.black.withValues(alpha: t.isDark ? 0.16 : 0.04),
                                    blurRadius: 10,
                                    offset: const Offset(0, 2),
                                  ),
                                ],
                              ),
                              child: Row(
                                children: [
                                  LucideIcon(MiIcon.search, size: 19, color: t.textSecondary),
                                  const SizedBox(width: 8),
                                  Expanded(
                                    child: TextField(
                                      controller: _searchCtrl,
                                      focusNode: widget.searchFocusNode,
                                      style: TextStyle(color: t.textPrimary, fontSize: 13.5),
                                      decoration: InputDecoration(
                                        hintText: 'Search...',
                                        hintStyle: TextStyle(color: t.textSecondary, fontSize: 13.5),
                                        border: InputBorder.none,
                                        isDense: true,
                                        contentPadding: EdgeInsets.zero,
                                      ),
                                      onChanged: (q) => c.dispatch({
                                        'cmd': 'set_library_search',
                                        'query': q,
                                      }),
                                    ),
                                  ),
                                  if (_searchCtrl.text.isNotEmpty)
                                    GestureDetector(
                                      onTap: () {
                                        _searchCtrl.clear();
                                        c.dispatch({'cmd': 'set_library_search', 'query': ''});
                                      },
                                      child: Icon(Icons.close_rounded, size: 17, color: t.textSecondary),
                                    ),
                                ],
                              ),
                            ),
                            const SizedBox(width: 10),
                            _NewDropdownButton(
                              tokens: t,
                              onTap: () => setState(() => _showNewMenu = !_showNewMenu),
                            ),
                          ],
                        ),
                      ),

                      // 4-State Grid Content
                      Expanded(child: _buildLibraryBody(context, c, t)),
                    ],
                  ),

                    if (_showNewMenu)
                      Positioned(
                        right: isPhoneLayout ? 12 : (isCompactRail ? 14 : 32),
                        top: 88,
                        child: TweenAnimationBuilder<double>(
                          tween: Tween(begin: 0.94, end: 1.0),
                          duration: const Duration(milliseconds: 140),
                          curve: Curves.easeOutCubic,
                          builder: (context, val, child) => Transform.scale(
                            scale: val,
                            alignment: Alignment.topRight,
                            child: Opacity(
                              opacity: ((val - 0.94) / 0.06).clamp(0.0, 1.0),
                              child: child,
                            ),
                          ),
                          child: _NewMenuPopup(
                            tokens: t,
                            onSelect: (kind) {
                              setState(() => _showNewMenu = false);
                              if (kind == 'folder') {
                                _showNewFolderDialog(context);
                              } else {
                                c.dispatch({'cmd': 'create_new', 'kind': kind});
                              }
                            },
                          ),
                        ),
                      ),

                    // Liquid Glass Floating Selection Action Bar (Move, Duplicate, Delete)
                    Positioned(
                      left: 0,
                      right: 0,
                      bottom: 22,
                      child: IgnorePointer(
                        ignoring: !(_selectMode && _selectedDocIds.isNotEmpty),
                        child: AnimatedSlide(
                          offset: (_selectMode && _selectedDocIds.isNotEmpty)
                              ? Offset.zero
                              : const Offset(0, 0.35),
                          duration: const Duration(milliseconds: 220),
                          curve: Curves.easeOutCubic,
                          child: AnimatedOpacity(
                            opacity: (_selectMode && _selectedDocIds.isNotEmpty) ? 1.0 : 0.0,
                            duration: const Duration(milliseconds: 180),
                            curve: Curves.easeOutCubic,
                            child: Center(
                              child: _buildLiquidGlassSelectionBar(context, c, t),
                            ),
                          ),
                        ),
                      ),
                    ),

                    // Floating Status Toast Pill (top-right so it never covers bottom bar)
                    Positioned(
                      right: 18,
                      top: 10,
                      child: IgnorePointer(
                        ignoring: !_toastVisible,
                        child: AnimatedOpacity(
                          opacity: _toastVisible ? 1.0 : 0.0,
                          duration: const Duration(milliseconds: 180),
                          curve: Curves.easeOutCubic,
                          child: AnimatedSlide(
                            offset: _toastVisible ? Offset.zero : const Offset(0, -0.25),
                            duration: const Duration(milliseconds: 180),
                            curve: Curves.easeOutCubic,
                            child: Container(
                              constraints: const BoxConstraints(maxWidth: 420),
                              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                              decoration: BoxDecoration(
                                color: _toastIsError ? const Color(0xFF991B1B) : t.surface,
                                borderRadius: BorderRadius.circular(10),
                                border: Border.all(
                                  color: _toastIsError ? const Color(0xFFEF4444) : t.border,
                                ),
                                boxShadow: [
                                  BoxShadow(
                                    color: Colors.black.withValues(alpha: t.isDark ? 0.45 : 0.16),
                                    blurRadius: 16,
                                    offset: const Offset(0, 6),
                                  ),
                                ],
                              ),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  LucideIcon(
                                    _toastIsError ? MiIcon.alertCircle : MiIcon.check,
                                    size: 16,
                                    color: _toastIsError ? Colors.white : t.accent,
                                  ),
                                  const SizedBox(width: 8),
                                  Flexible(
                                    child: Text(
                                      _toastMessage,
                                      maxLines: 2,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        color: _toastIsError ? Colors.white : t.textPrimary,
                                        fontSize: 12.5,
                                        fontWeight: FontWeight.w500,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                            ),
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
            if (isPhoneLayout) _buildPhoneBottomNav(context, c, t),
          ],
        ),
      ),
    );
      },
    );
  }

  void _showPhoneMoreSheet(BuildContext context, MiNoteController c, MiNoteTokens t) {
    showModalBottomSheet<void>(
      context: context,
      backgroundColor: t.surface,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(20)),
      ),
      builder: (sheetCtx) => SafeArea(
        child: SingleChildScrollView(
          padding: const EdgeInsets.symmetric(vertical: 12),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 6),
                child: Row(
                  children: [
                    Text(
                      'Folders',
                      style: TextStyle(
                        color: t.textPrimary,
                        fontSize: 16,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                    const Spacer(),
                    TextButton.icon(
                      onPressed: () {
                        Navigator.of(sheetCtx).pop();
                        _showNewFolderDialog(context);
                      },
                      icon: Icon(Icons.create_new_folder_outlined, size: 18, color: t.accent),
                      label: Text('New', style: TextStyle(color: t.accent)),
                    ),
                  ],
                ),
              ),
              for (final f in c.folders)
                ListTile(
                  leading: Icon(Icons.folder_outlined, color: f.color, size: 22),
                  title: Text(f.name, style: TextStyle(color: t.textPrimary)),
                  trailing: Text(
                    '${f.count}',
                    style: TextStyle(color: t.textSecondary, fontSize: 12.5),
                  ),
                  onTap: () {
                    Navigator.of(sheetCtx).pop();
                    c.dispatch({
                      'cmd': 'set_library_filter',
                      'filter': 'folder',
                      'folder_id': f.id,
                    });
                  },
                ),
              Divider(color: t.border, height: 16),
              ListTile(
                leading: Icon(
                  c.isDark ? Icons.light_mode_outlined : Icons.dark_mode_outlined,
                  color: t.textPrimary,
                ),
                title: Text(
                  c.isDark ? 'Light Mode' : 'Dark Mode',
                  style: TextStyle(color: t.textPrimary),
                ),
                onTap: () {
                  Navigator.of(sheetCtx).pop();
                  c.dispatch({'cmd': 'toggle_theme'});
                },
              ),
              ListTile(
                leading: Icon(Icons.settings_outlined, color: t.textPrimary),
                title: Text('Settings & Stylus', style: TextStyle(color: t.textPrimary)),
                onTap: () {
                  Navigator.of(sheetCtx).pop();
                  _openSettings(context);
                },
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildPhoneBottomNav(BuildContext context, MiNoteController c, MiNoteTokens t) {
    final selectedIndex = switch (c.libraryFilter) {
      'favorites' => 1,
      'trash' => 2,
      'folder' => 3,
      _ => 0,
    };
    return Container(
      decoration: BoxDecoration(
        color: t.sidebar,
        border: Border(top: BorderSide(color: t.border)),
      ),
      child: NavigationBar(
        height: 64,
        backgroundColor: t.sidebar,
        indicatorColor: t.selection,
        selectedIndex: selectedIndex,
        onDestinationSelected: (idx) {
          switch (idx) {
            case 0:
              c.dispatch({'cmd': 'set_library_filter', 'filter': 'all', 'folder_id': ''});
            case 1:
              c.dispatch({'cmd': 'set_library_filter', 'filter': 'favorites', 'folder_id': ''});
            case 2:
              c.dispatch({'cmd': 'set_library_filter', 'filter': 'trash', 'folder_id': ''});
            case 3:
              _showPhoneMoreSheet(context, c, t);
          }
        },
        destinations: [
          NavigationDestination(
            icon: Icon(Icons.folder_outlined, color: t.textSecondary),
            selectedIcon: Icon(Icons.folder_rounded, color: t.accent),
            label: 'Docs',
          ),
          NavigationDestination(
            icon: Icon(Icons.star_outline_rounded, color: t.textSecondary),
            selectedIcon: Icon(Icons.star_rounded, color: t.accent),
            label: 'Favorites',
          ),
          NavigationDestination(
            icon: Icon(Icons.delete_outline_rounded, color: t.textSecondary),
            selectedIcon: Icon(Icons.delete_rounded, color: t.accent),
            label: 'Trash',
          ),
          NavigationDestination(
            icon: Icon(Icons.menu_rounded, color: t.textSecondary),
            selectedIcon: Icon(Icons.menu_open_rounded, color: t.accent),
            label: 'More',
          ),
        ],
      ),
    );
  }

  Widget _buildLibraryBody(BuildContext context, MiNoteController c, MiNoteTokens t) {
    if (c.libraryStatus == 'loading') {
      return Center(child: CircularProgressIndicator(color: t.accent));
    }
    if (c.libraryStatus == 'error') {
      return Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(Icons.error_outline_rounded, size: 42, color: t.accent),
            const SizedBox(height: 10),
            Text(
              'Failed to load documents: ${c.libraryError ?? ""}',
              style: TextStyle(color: t.textPrimary),
            ),
            const SizedBox(height: 12),
            ElevatedButton(
              style: ElevatedButton.styleFrom(backgroundColor: t.accent, foregroundColor: Colors.white),
              onPressed: () => c.dispatch({'cmd': 'get_state'}),
              child: const Text('Retry'),
            ),
          ],
        ),
      );
    }

    final visibleFolders = switch (c.libraryFilter) {
      'all' when c.searchQuery.trim().isEmpty => c.folders,
      'favorites' when c.searchQuery.trim().isEmpty =>
        c.folders.where((f) => f.isFavorite).toList(),
      _ => const <FolderModel>[],
    };
    final showFoldersInGrid = visibleFolders.isNotEmpty;
    if (c.documents.isEmpty && !showFoldersInGrid) {
      return Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(Icons.note_add_outlined, size: 48, color: t.textSecondary),
            const SizedBox(height: 12),
            Text(
              'No documents here yet',
              style: TextStyle(color: t.textPrimary, fontSize: 16, fontWeight: FontWeight.w600),
            ),
            const SizedBox(height: 6),
            Text(
              'Tap "+ New" to create a Notebook, Whiteboard, or Import PDF.',
              style: TextStyle(color: t.textSecondary, fontSize: 13),
            ),
          ],
        ),
      );
    }

    final visibleIds = c.documents.map((d) => d.id).toSet();
    _selectedDocIds.removeWhere((id) => !visibleIds.contains(id));

    return LayoutBuilder(
      builder: (context, constraints) {
        final noteCols = (constraints.maxWidth / 200).floor().clamp(2, 6);
        final allSelected =
            c.documents.isNotEmpty && _selectedDocIds.length == c.documents.length;

        return CustomScrollView(
          slivers: [
            if (showFoldersInGrid) ...[
              SliverPadding(
                padding: const EdgeInsets.fromLTRB(32, 0, 32, 10),
                sliver: SliverToBoxAdapter(
                  child: Row(
                    children: [
                      LucideIcon(MiIcon.folder, size: 17, color: t.textSecondary),
                      const SizedBox(width: 7),
                      Text(
                        'FOLDERS',
                        style: TextStyle(
                          color: t.textSecondary,
                          fontSize: 12,
                          fontWeight: FontWeight.w700,
                          letterSpacing: 0.7,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              SliverPadding(
                padding: const EdgeInsets.fromLTRB(32, 0, 32, 24),
                sliver: SliverGrid(
                  gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
                    maxCrossAxisExtent: 285,
                    mainAxisSpacing: 16,
                    crossAxisSpacing: 16,
                    childAspectRatio: 2.35,
                  ),
                  delegate: SliverChildBuilderDelegate(
                    (context, idx) {
                      final folder = visibleFolders[idx];
                      final previewDocs = c.documents
                          .where((d) => d.folderId == folder.id && !d.isTrashed)
                          .take(3)
                          .toList();
                      return RepaintBoundary(
                        child: _FolderGridCard(
                          folder: folder,
                          previewDocs: previewDocs,
                          tokens: t,
                          onToggleFavorite: () => c.dispatch({
                            'cmd': 'toggle_folder_favorite',
                            'id': folder.id,
                          }),
                          onFolderAction: (act) {
                            if (act == 'rename') {
                              _showRenameFolderDialog(context, c, folder);
                            } else if (act == 'delete') {
                              _confirmDestructiveAction(
                                context,
                                t,
                                title: 'Delete folder?',
                                message:
                                    'Remove "${folder.name}"? Documents inside will move to Unfiled.',
                                confirmLabel: 'Delete',
                                onConfirm: () =>
                                    c.dispatch({'cmd': 'delete_folder', 'id': folder.id}),
                              );
                            }
                          },
                          onChangeColor: (col) => c.dispatch({
                            'cmd': 'set_folder_color',
                            'id': folder.id,
                            'r': (col.r * 255).round(),
                            'g': (col.g * 255).round(),
                            'b': (col.b * 255).round(),
                          }),
                          onOpen: () {
                            setState(() {
                              _selectMode = false;
                              _selectedDocIds.clear();
                            });
                            c.dispatch({
                              'cmd': 'set_library_filter',
                              'filter': 'folder',
                              'folder_id': folder.id,
                            });
                          },
                        ),
                      );
                    },
                    childCount: visibleFolders.length,
                  ),
                ),
              ),
            ],
            if (c.documents.isNotEmpty) ...[
              SliverPadding(
                padding: const EdgeInsets.fromLTRB(32, 0, 32, 12),
                sliver: SliverToBoxAdapter(
                  child: Row(
                    children: [
                      Icon(Icons.description_outlined, size: 18, color: t.textSecondary),
                      const SizedBox(width: 7),
                      Text(
                        'NOTES',
                        style: TextStyle(
                          color: t.textSecondary,
                          fontSize: 12,
                          fontWeight: FontWeight.w700,
                          letterSpacing: 0.7,
                        ),
                      ),
                      if (_selectMode && _selectedDocIds.isNotEmpty) ...[
                        const SizedBox(width: 10),
                        Text(
                          '•  ${_selectedDocIds.length} selected',
                          style: TextStyle(
                            color: t.accent,
                            fontSize: 12.5,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ],
                      const Spacer(),
                      if (_selectMode) ...[
                        TextButton(
                          onPressed: () {
                            setState(() {
                              if (allSelected) {
                                _selectedDocIds.clear();
                              } else {
                                _selectedDocIds
                                  ..clear()
                                  ..addAll(visibleIds);
                              }
                            });
                          },
                          child: Text(
                            allSelected ? 'DESELECT ALL' : 'SELECT ALL',
                            style: TextStyle(
                              color: t.textSecondary,
                              fontSize: 12,
                              fontWeight: FontWeight.w700,
                              letterSpacing: 0.4,
                            ),
                          ),
                        ),
                        const SizedBox(width: 4),
                        TextButton(
                          onPressed: () => setState(() {
                            _selectMode = false;
                            _selectedDocIds.clear();
                          }),
                          child: Text(
                            'DONE',
                            style: TextStyle(
                              color: t.accent,
                              fontSize: 12,
                              fontWeight: FontWeight.w700,
                              letterSpacing: 0.4,
                            ),
                          ),
                        ),
                      ] else
                        TextButton(
                          onPressed: () => setState(() {
                            _selectMode = true;
                            _selectedDocIds.clear();
                          }),
                          child: Text(
                            'SELECT',
                            style: TextStyle(
                              color: t.textSecondary,
                              fontSize: 12,
                              fontWeight: FontWeight.w700,
                              letterSpacing: 0.5,
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ),
              SliverPadding(
                padding: EdgeInsets.fromLTRB(32, 0, 32, _selectMode ? 96 : 32),
                sliver: SliverGrid(
                  gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
                    crossAxisCount: noteCols,
                    mainAxisSpacing: 20,
                    crossAxisSpacing: 18,
                    childAspectRatio: 0.72,
                  ),
                  delegate: SliverChildBuilderDelegate(
                    (context, idx) {
                      final doc = c.documents[idx];
                      final isSelected = _selectedDocIds.contains(doc.id);
                      return RepaintBoundary(
                        child: _DocumentGridCard(
                          doc: doc,
                          tokens: t,
                          selectionMode: _selectMode,
                          selected: isSelected,
                          onToggleSelect: () {
                            setState(() {
                              if (isSelected) {
                                _selectedDocIds.remove(doc.id);
                              } else {
                                _selectedDocIds.add(doc.id);
                              }
                            });
                          },
                          onOpen: () => c.dispatch({'cmd': 'open_document', 'id': doc.id}),
                          onAction: (action) => _handleDocAction(context, c, doc, action),
                        ),
                      );
                    },
                    childCount: c.documents.length,
                  ),
                ),
              ),
            ],
          ],
        );
      },
    );
  }

  Widget _buildLiquidGlassSelectionBar(
    BuildContext context,
    MiNoteController c,
    MiNoteTokens t,
  ) {
    final ids = _selectedDocIds.toList();
    return _LiquidGlassSelectionBar(
      tokens: t,
      isTrash: c.libraryFilter == 'trash',
      onMove: () => _showMoveDialog(context, c, ids),
      onDuplicate: () {
        c.dispatch({'cmd': 'duplicate_documents', 'ids': ids});
        setState(() {
          _selectMode = false;
          _selectedDocIds.clear();
        });
      },
      onDelete: () {
        if (c.libraryFilter == 'trash') {
          _confirmDestructiveAction(
            context,
            t,
            title: 'Delete ${ids.length} item${ids.length > 1 ? "s" : ""} forever?',
            message: 'This action cannot be undone.',
            confirmLabel: 'Delete Forever',
            onConfirm: () {
              for (final id in ids) {
                c.dispatch({'cmd': 'delete_forever', 'id': id});
              }
              setState(() {
                _selectMode = false;
                _selectedDocIds.clear();
              });
            },
          );
          return;
        }
        for (final id in ids) {
          c.dispatch({'cmd': 'move_to_trash', 'id': id});
        }
        setState(() {
          _selectMode = false;
          _selectedDocIds.clear();
        });
      },
    );
  }

  void _showMoveDialog(BuildContext context, MiNoteController c, List<String> ids) {
    _showLibraryMoveDialog(
      context,
      c,
      ids,
      onMoved: () => setState(() {
        _selectMode = false;
        _selectedDocIds.clear();
      }),
    );
  }

  void _handleDocAction(
    BuildContext context,
    MiNoteController c,
    DocCardModel doc,
    String action,
  ) {
    switch (action) {
      case 'favorite':
        c.dispatch({'cmd': 'toggle_favorite', 'id': doc.id});
      case 'rename':
        _showRenameDialog(context, c, doc);
      case 'duplicate':
        c.dispatch({'cmd': 'duplicate_documents', 'ids': [doc.id]});
      case 'move':
        _showMoveDialog(context, c, [doc.id]);
      case 'export_pdf':
        c.dispatch({'cmd': 'export_pdf', 'id': doc.id});
      case 'export_minote':
        c.dispatch({'cmd': 'export_minote', 'id': doc.id});
      case 'trash':
        c.dispatch({'cmd': 'move_to_trash', 'id': doc.id});
      case 'restore':
        c.dispatch({'cmd': 'restore_from_trash', 'id': doc.id});
      case 'delete':
        _confirmDestructiveAction(
          context,
          c.tokens,
          title: 'Delete forever?',
          message: '"${doc.title}" will be permanently deleted and cannot be restored.',
          confirmLabel: 'Delete Forever',
          onConfirm: () => c.dispatch({'cmd': 'delete_forever', 'id': doc.id}),
        );
    }
  }

  String _sectionTitle(MiNoteController c) {
    if (c.libraryFilter == 'favorites') return 'Favorites';
    if (c.libraryFilter == 'trash') return 'Trash';
    if (c.libraryFilter == 'folder') {
      final f = c.folders.where((x) => x.id == c.activeFolderId).firstOrNull;
      return f?.name ?? 'Folder';
    }
    return 'Documents';
  }

  void _openSettings(BuildContext context) {
    showGeneralDialog(
      context: context,
      barrierDismissible: true,
      barrierLabel: 'Settings',
      barrierColor: Colors.black54,
      transitionDuration: const Duration(milliseconds: 190),
      transitionBuilder: (ctx, anim, _, child) {
        final curved = CurvedAnimation(parent: anim, curve: Curves.easeOutCubic);
        return FadeTransition(
          opacity: curved,
          child: ScaleTransition(
            scale: Tween(begin: 0.95, end: 1.0).animate(curved),
            child: child,
          ),
        );
      },
      pageBuilder: (_, _, _) => SettingsDialog(controller: widget.controller),
    );
  }

  void _showNewFolderDialog(BuildContext context) =>
      _showLibraryNewFolderDialog(context, widget.controller);

  void _showRenameFolderDialog(BuildContext context, MiNoteController c, FolderModel folder) =>
      _showLibraryRenameFolderDialog(context, c, folder);

  void _showRenameDialog(BuildContext context, MiNoteController c, DocCardModel doc) =>
      _showLibraryRenameDialog(context, c, doc);
}
