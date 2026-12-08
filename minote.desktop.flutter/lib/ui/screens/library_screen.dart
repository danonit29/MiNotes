import 'package:material_ui/material_ui.dart';

import '../../core/bridge/win32_window.dart';
import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';
import '../dialogs/settings_dialog.dart';
import '../widgets/lucide_icons.dart';
import '../widgets/window_chrome.dart';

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
                                'MiNote',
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

class _SidebarNavItem extends StatefulWidget {
  final MiIcon icon;
  final String label;
  final bool collapsed;
  final bool selected;
  final MiNoteTokens tokens;
  final VoidCallback onTap;

  const _SidebarNavItem({
    required this.icon,
    required this.label,
    required this.collapsed,
    required this.selected,
    required this.tokens,
    required this.onTap,
  });

  @override
  State<_SidebarNavItem> createState() => _SidebarNavItemState();
}

class _SidebarNavItemState extends State<_SidebarNavItem> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final bg = widget.selected ? t.selection : (_hovered ? t.hover : Colors.transparent);
    final fg = widget.selected
        ? (t.isDark ? Colors.white : t.accent)
        : t.textPrimary;
    final iconColor = widget.selected
        ? (t.isDark ? Colors.white : t.accent)
        : t.textSecondary;

    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 140),
          height: 38,
          padding: EdgeInsets.symmetric(horizontal: widget.collapsed ? 0 : 12),
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(9),
          ),
          child: Row(
            mainAxisAlignment:
                widget.collapsed ? MainAxisAlignment.center : MainAxisAlignment.start,
            children: [
              LucideIcon(widget.icon, size: 17, color: iconColor),
              if (!widget.collapsed) ...[
                const SizedBox(width: 11),
                Expanded(
                  child: Text(
                    widget.label,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      color: fg,
                      fontSize: 13.5,
                      fontWeight: widget.selected ? FontWeight.w600 : FontWeight.w500,
                    ),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _FolderNavRow extends StatefulWidget {
  final FolderModel folder;
  final bool collapsed;
  final bool selected;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _FolderNavRow({
    required this.folder,
    required this.collapsed,
    required this.selected,
    required this.tokens,
    required this.onTap,
  });

  @override
  State<_FolderNavRow> createState() => _FolderNavRowState();
}

class _FolderNavRowState extends State<_FolderNavRow> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final bg = widget.selected ? t.selection : (_hovered ? t.hover : Colors.transparent);
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 140),
          height: 34,
          margin: const EdgeInsets.symmetric(vertical: 1),
          padding: EdgeInsets.symmetric(horizontal: widget.collapsed ? 0 : 10),
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(8),
          ),
          child: Row(
            mainAxisAlignment:
                widget.collapsed ? MainAxisAlignment.center : MainAxisAlignment.start,
            children: [
              LucideIcon(MiIcon.folder, size: 16, color: t.textSecondary),
              if (!widget.collapsed) ...[
                const SizedBox(width: 10),
                Expanded(
                  child: Text(
                    widget.folder.name,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(color: t.textPrimary, fontSize: 13),
                  ),
                ),
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
                  decoration: BoxDecoration(
                    color: t.isDark ? t.hover : t.border.withValues(alpha: 0.7),
                    borderRadius: BorderRadius.circular(10),
                  ),
                  child: Text(
                    '${widget.folder.count}',
                    style: TextStyle(color: t.textSecondary, fontSize: 11, fontWeight: FontWeight.w600),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _NewDropdownButton extends StatefulWidget {
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _NewDropdownButton({required this.tokens, required this.onTap});

  @override
  State<_NewDropdownButton> createState() => _NewDropdownButtonState();
}

class _NewDropdownButtonState extends State<_NewDropdownButton> {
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
          height: 36,
          padding: const EdgeInsets.symmetric(horizontal: 14),
          decoration: BoxDecoration(
            color: _hovered ? widget.tokens.accent.withValues(alpha: 0.88) : widget.tokens.accent,
            borderRadius: BorderRadius.circular(8),
            boxShadow: [
              BoxShadow(
                color: widget.tokens.accent.withValues(alpha: 0.25),
                blurRadius: 10,
                offset: const Offset(0, 3),
              ),
            ],
          ),
          child: const Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              LucideIcon(MiIcon.plus, size: 16, color: Colors.white),
              SizedBox(width: 6),
              Text(
                'New',
                style: TextStyle(color: Colors.white, fontSize: 13.5, fontWeight: FontWeight.w600),
              ),
              SizedBox(width: 6),
              LucideIcon(MiIcon.chevronDown, size: 15, color: Colors.white),
            ],
          ),
        ),
      ),
    );
  }
}

class _NewMenuPopup extends StatelessWidget {
  final MiNoteTokens tokens;
  final ValueChanged<String> onSelect;
  const _NewMenuPopup({required this.tokens, required this.onSelect});

  @override
  Widget build(BuildContext context) {
    final t = tokens;
    return Material(
      color: Colors.transparent,
      child: Container(
        width: 236,
        padding: const EdgeInsets.all(6),
        decoration: BoxDecoration(
          color: t.surface,
          borderRadius: BorderRadius.circular(12),
          border: Border.all(color: t.border),
          boxShadow: [
            BoxShadow(
              color: Colors.black.withValues(alpha: t.isDark ? 0.45 : 0.14),
              blurRadius: 24,
              offset: const Offset(0, 10),
            ),
          ],
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            _NewMenuItem(
              icon: MiIcon.bookOpen,
              label: 'Notebook',
              tokens: t,
              onTap: () => onSelect('notebook'),
            ),
            _NewMenuItem(
              icon: MiIcon.fileText,
              label: 'Text Document',
              badge: 'BETA',
              badgeBg: const Color(0xFFDDD6FE),
              badgeFg: const Color(0xFF5B21B6),
              tokens: t,
              onTap: () => onSelect('text'),
            ),
            _NewMenuItem(
              icon: MiIcon.layoutGrid,
              label: 'Whiteboard',
              badge: 'NEW',
              badgeBg: const Color(0xFFDCFCE7),
              badgeFg: const Color(0xFF166534),
              tokens: t,
              onTap: () => onSelect('whiteboard'),
            ),
            _NewMenuItem(
              icon: MiIcon.squarePen,
              label: 'Quick note',
              tokens: t,
              onTap: () => onSelect('quick_note'),
            ),
            _NewMenuItem(
              icon: MiIcon.image,
              label: 'Image',
              tokens: t,
              onTap: () => onSelect('image'),
            ),
            _NewMenuItem(
              icon: MiIcon.folder,
              label: 'Folder',
              tokens: t,
              onTap: () => onSelect('folder'),
            ),
            Divider(color: t.border, height: 10),
            _NewMenuItem(
              icon: MiIcon.download,
              label: 'Import',
              tokens: t,
              onTap: () => onSelect('import'),
            ),
          ],
        ),
      ),
    );
  }
}

class _NewMenuItem extends StatefulWidget {
  final MiIcon icon;
  final String label;
  final String? badge;
  final Color? badgeBg;
  final Color? badgeFg;
  final MiNoteTokens tokens;
  final VoidCallback onTap;

  const _NewMenuItem({
    required this.icon,
    required this.label,
    required this.tokens,
    required this.onTap,
    this.badge,
    this.badgeBg,
    this.badgeFg,
  });

  @override
  State<_NewMenuItem> createState() => _NewMenuItemState();
}

class _NewMenuItemState extends State<_NewMenuItem> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 110),
          height: 36,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          decoration: BoxDecoration(
            color: _hovered ? t.hover : Colors.transparent,
            borderRadius: BorderRadius.circular(8),
          ),
          child: Row(
            children: [
              LucideIcon(widget.icon, size: 16, color: t.textSecondary),
              const SizedBox(width: 10),
              Expanded(
                child: Text(
                  widget.label,
                  style: TextStyle(color: t.textPrimary, fontSize: 13),
                ),
              ),
              if (widget.badge != null)
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
                  decoration: BoxDecoration(
                    color: widget.badgeBg,
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: Text(
                    widget.badge!,
                    style: TextStyle(
                      color: widget.badgeFg,
                      fontSize: 9.5,
                      fontWeight: FontWeight.w800,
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

class _DocumentGridCard extends StatefulWidget {
  final DocCardModel doc;
  final MiNoteTokens tokens;
  final VoidCallback onOpen;
  final ValueChanged<String> onAction;
  const _DocumentGridCard({
    required this.doc,
    required this.tokens,
    required this.onOpen,
    required this.onAction,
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
        onTap: widget.onOpen,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Expanded(
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 160),
                curve: Curves.easeOutCubic,
                transform: Matrix4.translationValues(0, _hovered ? -3 : 0, 0),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(
                    color: _hovered ? t.accent.withValues(alpha: 0.7) : t.border,
                    width: _hovered ? 1.5 : 1,
                  ),
                  boxShadow: [
                    BoxShadow(
                      color: Colors.black.withValues(alpha: _hovered ? 0.22 : 0.08),
                      blurRadius: _hovered ? 16 : 8,
                      offset: const Offset(0, 4),
                    ),
                  ],
                ),
                clipBehavior: Clip.antiAlias,
                child: d.isPdf
                    ? _PdfMountainCover(title: d.title, accent: t.accent)
                    : _NotebookSpineCover(title: d.title, spineColor: d.spineColor),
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
                        style: TextStyle(color: t.textSecondary, fontSize: 11.5),
                      ),
                    ],
                  ),
                ),
                SizedBox(
                  width: 24,
                  height: 28,
                  child: PopupMenuButton<String>(
                    padding: EdgeInsets.zero,
                    iconSize: 17,
                    icon: LucideIcon(MiIcon.moreVertical, size: 16, color: t.textSecondary),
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
                      child: Text('Rename', style: TextStyle(color: t.textPrimary, fontSize: 13)),
                    ),
                    PopupMenuItem(
                      value: 'export_pdf',
                      child:
                          Text('Export PDF', style: TextStyle(color: t.textPrimary, fontSize: 13)),
                    ),
                    PopupMenuItem(
                      value: 'export_minote',
                      child: Text('Export .minote',
                          style: TextStyle(color: t.textPrimary, fontSize: 13)),
                    ),
                    if (!d.isTrashed)
                      PopupMenuItem(
                        value: 'trash',
                        child: Text('Move to Trash',
                            style: TextStyle(color: t.accent, fontSize: 13)),
                      ),
                    if (d.isTrashed)
                      PopupMenuItem(
                        value: 'restore',
                        child:
                            Text('Restore', style: TextStyle(color: t.textPrimary, fontSize: 13)),
                      ),
                  if (d.isTrashed)
                    PopupMenuItem(
                      value: 'delete',
                      child: Text('Delete Forever',
                          style: TextStyle(color: t.accent, fontSize: 13)),
                    ),
                ],
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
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
          // Colored Book Spine with 3D cylindrical highlight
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
          // Subtle 1px highlight + paper fold crease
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
          // Handwritten Cover Title + colored underline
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
                          shadows: [Shadow(color: Colors.black38, blurRadius: 6)],
                        ),
                      ),
                    ),
                  ),
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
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

    // Distant ridge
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

    // Main alpine mountain silhouette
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

    // Snow highlight right ridge
    final snowMain = Path()
      ..moveTo(size.width * 0.72, size.height * 0.42)
      ..lineTo(size.width * 0.59, size.height * 0.58)
      ..lineTo(size.width * 0.69, size.height * 0.54)
      ..lineTo(size.width * 0.73, size.height * 0.60)
      ..lineTo(size.width * 0.84, size.height * 0.55)
      ..close();
    canvas.drawPath(snowMain, Paint()..color = Colors.white.withValues(alpha: 0.94));

    // Secondary snow cap left peak
    final snowLeft = Path()
      ..moveTo(size.width * 0.26, size.height * 0.60)
      ..lineTo(size.width * 0.16, size.height * 0.68)
      ..lineTo(size.width * 0.25, size.height * 0.65)
      ..lineTo(size.width * 0.34, size.height * 0.68)
      ..close();
    canvas.drawPath(snowLeft, Paint()..color = Colors.white.withValues(alpha: 0.82));
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}

class _FolderGridCard extends StatefulWidget {
  final FolderModel folder;
  final MiNoteTokens tokens;
  final VoidCallback onOpen;
  const _FolderGridCard({required this.folder, required this.tokens, required this.onOpen});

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
          padding: const EdgeInsets.all(14),
          decoration: BoxDecoration(
            color: t.surface,
            borderRadius: BorderRadius.circular(14),
            border: Border.all(
              color: _hovered ? t.accent.withValues(alpha: 0.6) : t.border,
            ),
            boxShadow: [
              BoxShadow(
                color: Colors.black.withValues(alpha: _hovered ? 0.16 : 0.05),
                blurRadius: _hovered ? 14 : 6,
                offset: const Offset(0, 3),
              ),
            ],
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                child: Center(
                  child: SizedBox(
                    width: 96,
                    height: 76,
                    child: CustomPaint(painter: _YellowFolderPainter(t.folderYellow)),
                  ),
                ),
              ),
              Row(
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          widget.folder.name,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: t.textPrimary,
                            fontSize: 14,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        Text(
                          '${widget.folder.count} items',
                          style: TextStyle(color: t.textSecondary, fontSize: 12),
                        ),
                      ],
                    ),
                  ),
                  LucideIcon(MiIcon.moreVertical, size: 16, color: t.textSecondary),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _YellowFolderPainter extends CustomPainter {
  final Color base;
  _YellowFolderPainter(this.base);

  @override
  void paint(Canvas canvas, Size size) {
    final backColor = Color.lerp(base, const Color(0xFFD97706), 0.32)!;
    final w = size.width;
    final h = size.height;

    final back = RRect.fromRectAndRadius(
      Rect.fromLTWH(0, h * 0.12, w, h * 0.88),
      const Radius.circular(9),
    );
    canvas.drawRRect(back, Paint()..color = backColor);

    final tab = RRect.fromRectAndRadius(
      Rect.fromLTWH(0, 0, w * 0.44, h * 0.28),
      const Radius.circular(7),
    );
    canvas.drawRRect(tab, Paint()..color = backColor);

    final front = RRect.fromRectAndRadius(
      Rect.fromLTWH(0, h * 0.22, w, h * 0.78),
      const Radius.circular(9),
    );
    final grad = Paint()
      ..shader = LinearGradient(
        begin: Alignment.topCenter,
        end: Alignment.bottomCenter,
        colors: [Color.lerp(base, Colors.white, 0.18)!, base],
      ).createShader(front.outerRect);
    canvas.drawRRect(front, grad);
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}
