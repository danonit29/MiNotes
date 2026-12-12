import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../../core/bridge/win32_window.dart';
import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';
import '../dialogs/settings_dialog.dart';
import '../widgets/lucide_icons.dart';
import '../widgets/window_chrome.dart';

part 'library/library_sidebar_widgets.dart';
part 'library/library_cards.dart';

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

  @override
  void dispose() {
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
        return GestureDetector(
      onTap: () {
        if (_showNewMenu) setState(() => _showNewMenu = false);
      },
      child: Container(
        color: t.appBg,
        child: Row(
          children: [
            // ==================== LEFT NAVIGATION SIDEBAR ====================
            AnimatedContainer(
              duration: const Duration(milliseconds: 220),
              curve: Curves.easeOutCubic,
              width: c.sidebarCollapsed ? 68 : 238,
              decoration: BoxDecoration(
                color: t.sidebar,
                border: Border(right: BorderSide(color: t.border)),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  // Draggable top header with brand + collapse icon
                  GestureDetector(
                    behavior: HitTestBehavior.translucent,
                    onPanStart: (_) => Win32WindowControls.startDrag(),
                    child: Padding(
                      padding: const EdgeInsets.fromLTRB(14, 14, 10, 12),
                      child: Row(
                        children: [
                          if (!c.sidebarCollapsed) ...[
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
                  ),

                  // Primary Navigation Items
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    child: Column(
                      children: [
                        _SidebarNavItem(
                          icon: MiIcon.folder,
                          label: 'Documents',
                          collapsed: c.sidebarCollapsed,
                          selected: c.libraryFilter == 'all',
                          tokens: t,
                          onTap: () => c.dispatch(
                              {'cmd': 'set_library_filter', 'filter': 'all', 'folder_id': ''}),
                        ),
                        const SizedBox(height: 3),
                        _SidebarNavItem(
                          icon: MiIcon.star,
                          label: 'Favorites',
                          collapsed: c.sidebarCollapsed,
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
                          collapsed: c.sidebarCollapsed,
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

                  // Folders Header
                  if (!c.sidebarCollapsed)
                    Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 16),
                      child: Row(
                        children: [
                          Text(
                            'Folders',
                            style: TextStyle(
                              color: t.textSecondary,
                              fontSize: 12,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          const Spacer(),
                          AnimatedIconBtn(
                            lucideIcon: MiIcon.plus,
                            tokens: t,
                            size: 26,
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
                        return _FolderNavRow(
                          folder: f,
                          collapsed: c.sidebarCollapsed,
                          selected: selected,
                          tokens: t,
                          onTap: () => c.dispatch({
                            'cmd': 'set_library_filter',
                            'filter': 'folder',
                            'folder_id': f.id,
                          }),
                        );
                      },
                    ),
                  ),

                  // Bottom Settings
                  Divider(color: t.border, height: 1),
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 10),
                    child: _SidebarNavItem(
                      icon: MiIcon.settings,
                      label: 'Settings',
                      collapsed: c.sidebarCollapsed,
                      selected: false,
                      tokens: t,
                      onTap: () => _openSettings(context),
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
                      // Custom Window Drag Bar + Controls (drag region isolated from buttons)
                      Container(
                        height: 40,
                        padding: const EdgeInsets.only(right: 18),
                        child: Row(
                          children: [
                            Expanded(
                              child: GestureDetector(
                                behavior: HitTestBehavior.opaque,
                                onPanStart: (_) => Win32WindowControls.startDrag(),
                                onDoubleTap: Win32WindowControls.toggleMaximize,
                                child: const SizedBox.expand(),
                              ),
                            ),
                            ThemePillToggle(
                              isDark: c.isDark,
                              tokens: t,
                              onToggle: () => c.dispatch({'cmd': 'toggle_theme'}),
                            ),
                            const SizedBox(width: 14),
                            WindowControlsBar(tokens: t),
                          ],
                        ),
                      ),

                      // Header Row: Title + "+ New v"
                      Padding(
                        padding: const EdgeInsets.fromLTRB(32, 6, 32, 14),
                        child: Row(
                          children: [
                            Text(
                              _sectionTitle(c),
                              style: TextStyle(
                                color: t.textPrimary,
                                fontSize: 28,
                                fontWeight: FontWeight.w700,
                                letterSpacing: -0.5,
                              ),
                            ),
                            const Spacer(),
                            _NewDropdownButton(
                              tokens: t,
                              onTap: () => setState(() => _showNewMenu = !_showNewMenu),
                            ),
                          ],
                        ),
                      ),

                      // Search Bar with "Ctrl + K" keycap
                      Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 32),
                        child: Align(
                          alignment: Alignment.centerLeft,
                          child: ConstrainedBox(
                            constraints: const BoxConstraints(maxWidth: 660),
                            child: Container(
                              height: 42,
                              padding: const EdgeInsets.symmetric(horizontal: 14),
                              decoration: BoxDecoration(
                                color: t.surface,
                                borderRadius: BorderRadius.circular(10),
                                border: Border.all(color: t.border),
                              ),
                              child: Row(
                                children: [
                                  LucideIcon(MiIcon.search, size: 17, color: t.textSecondary),
                                  const SizedBox(width: 10),
                                  Expanded(
                                    child: TextField(
                                      controller: _searchCtrl,
                                      focusNode: widget.searchFocusNode,
                                      style: TextStyle(color: t.textPrimary, fontSize: 13.5),
                                      decoration: InputDecoration(
                                        hintText: 'Search documents...',
                                        hintStyle: TextStyle(color: t.textSecondary, fontSize: 13.5),
                                        border: InputBorder.none,
                                        isDense: true,
                                      ),
                                      onChanged: (q) => c.dispatch({
                                        'cmd': 'set_library_search',
                                        'query': q,
                                      }),
                                    ),
                                  ),
                                  Container(
                                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                                    decoration: BoxDecoration(
                                      color: t.appBg,
                                      borderRadius: BorderRadius.circular(6),
                                      border: Border.all(color: t.border),
                                    ),
                                    child: Text(
                                      'Ctrl + K',
                                      style: TextStyle(
                                        color: t.textSecondary,
                                        fontSize: 11,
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
                      const SizedBox(height: 22),

                      // 4-State Grid Content
                      Expanded(child: _buildLibraryBody(context, c, t)),
                    ],
                  ),

                    if (_showNewMenu)
                      Positioned(
                        right: 32,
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
                ],
              ),
            ),
          ],
        ),
      ),
    );
      },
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

    final showFoldersInGrid =
        c.libraryFilter == 'all' && c.searchQuery.trim().isEmpty && c.folders.isNotEmpty;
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
              'Click "+ New" to create a Notebook, Whiteboard, or Import PDF.',
              style: TextStyle(color: t.textSecondary, fontSize: 13),
            ),
          ],
        ),
      );
    }

    final totalCount = c.documents.length + (showFoldersInGrid ? c.folders.length : 0);

    return LayoutBuilder(
      builder: (context, constraints) {
        final cols = (constraints.maxWidth / 225).floor().clamp(2, 5);
        return GridView.builder(
          padding: const EdgeInsets.fromLTRB(32, 0, 32, 28),
          gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
            crossAxisCount: cols,
            mainAxisSpacing: 20,
            crossAxisSpacing: 20,
            childAspectRatio: 0.88,
          ),
          itemCount: totalCount,
          itemBuilder: (context, idx) {
            if (idx < c.documents.length) {
              final doc = c.documents[idx];
              return RepaintBoundary(
                child: _DocumentGridCard(
                  doc: doc,
                  tokens: t,
                  onOpen: () => c.dispatch({'cmd': 'open_document', 'id': doc.id}),
                  onAction: (action) => _handleDocAction(context, c, doc, action),
                ),
              );
            }
            final folder = c.folders[idx - c.documents.length];
            return RepaintBoundary(
              child: _FolderGridCard(
                folder: folder,
                tokens: t,
                onOpen: () => c.dispatch({
                  'cmd': 'set_library_filter',
                  'filter': 'folder',
                  'folder_id': folder.id,
                }),
              ),
            );
          },
        );
      },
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
      case 'export_pdf':
        c.dispatch({'cmd': 'export_pdf', 'id': doc.id});
      case 'export_minote':
        c.dispatch({'cmd': 'export_minote', 'id': doc.id});
      case 'trash':
        c.dispatch({'cmd': 'move_to_trash', 'id': doc.id});
      case 'restore':
        c.dispatch({'cmd': 'restore_from_trash', 'id': doc.id});
      case 'delete':
        c.dispatch({'cmd': 'delete_forever', 'id': doc.id});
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

  void _showNewFolderDialog(BuildContext context) {
    final t = widget.controller.tokens;
    final ctrl = TextEditingController();
    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: t.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(14),
          side: BorderSide(color: t.border),
        ),
        title: Text('New Folder', style: TextStyle(color: t.textPrimary, fontSize: 16)),
        content: TextField(
          controller: ctrl,
          autofocus: true,
          style: TextStyle(color: t.textPrimary),
          decoration: InputDecoration(
            hintText: 'Folder name...',
            hintStyle: TextStyle(color: t.textSecondary),
          ),
          onSubmitted: (v) {
            widget.controller.dispatch({'cmd': 'create_folder', 'name': v});
            Navigator.of(ctx).pop();
          },
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text('Cancel', style: TextStyle(color: t.textSecondary)),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(backgroundColor: t.accent, foregroundColor: Colors.white),
            onPressed: () {
              widget.controller.dispatch({'cmd': 'create_folder', 'name': ctrl.text});
              Navigator.of(ctx).pop();
            },
            child: const Text('Create'),
          ),
        ],
      ),
    );
  }

  void _showRenameDialog(BuildContext context, MiNoteController c, DocCardModel doc) {
    final t = c.tokens;
    final ctrl = TextEditingController(text: doc.title);
    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: t.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(14),
          side: BorderSide(color: t.border),
        ),
        title: Text('Rename Document', style: TextStyle(color: t.textPrimary, fontSize: 16)),
        content: TextField(
          controller: ctrl,
          autofocus: true,
          style: TextStyle(color: t.textPrimary),
          onSubmitted: (v) {
            c.dispatch({'cmd': 'rename_document', 'id': doc.id, 'title': v});
            Navigator.of(ctx).pop();
          },
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text('Cancel', style: TextStyle(color: t.textSecondary)),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(backgroundColor: t.accent, foregroundColor: Colors.white),
            onPressed: () {
              c.dispatch({'cmd': 'rename_document', 'id': doc.id, 'title': ctrl.text});
              Navigator.of(ctx).pop();
            },
            child: const Text('Save'),
          ),
        ],
      ),
    );
  }
}
