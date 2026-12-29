import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart';

import '../../core/bridge/win32_window.dart';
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
  double _sidebarWidth = 248.0;
  double _dragSidebarRawWidth = 248.0;
  bool _draggingSidebar = false;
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
              duration: _draggingSidebar
                  ? Duration.zero
                  : const Duration(milliseconds: 220),
              curve: Curves.easeOutCubic,
              width: c.sidebarCollapsed ? 68 : _sidebarWidth,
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

                  // Folders Header (TREE + Documents tree toggle + New Folder +)
                  if (!c.sidebarCollapsed)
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
                          collapsed: c.sidebarCollapsed,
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
                          collapsed: c.sidebarCollapsed,
                          selected: false,
                          tokens: t,
                          onTap: () => c.dispatch({'cmd': 'toggle_theme'}),
                        ),
                        const SizedBox(height: 2),
                        _SidebarNavItem(
                          icon: MiIcon.settings,
                          label: 'Settings',
                          collapsed: c.sidebarCollapsed,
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

            // Draggable Sidebar Resizer (snap-collapse when dragged past min width)
            MouseRegion(
              cursor: SystemMouseCursors.resizeColumn,
              child: GestureDetector(
                behavior: HitTestBehavior.translucent,
                onHorizontalDragStart: (_) {
                  setState(() {
                    _draggingSidebar = true;
                    _dragSidebarRawWidth =
                        c.sidebarCollapsed ? 68.0 : _sidebarWidth;
                  });
                },
                onHorizontalDragUpdate: (details) {
                  _dragSidebarRawWidth =
                      (_dragSidebarRawWidth + details.delta.dx).clamp(40.0, 380.0);
                  if (!c.sidebarCollapsed) {
                    if (_dragSidebarRawWidth <= 140.0) {
                      c.setSidebarCollapsed(true);
                      _dragSidebarRawWidth = 68.0;
                    } else {
                      setState(() {
                        _sidebarWidth = _dragSidebarRawWidth.clamp(180.0, 360.0);
                      });
                    }
                  } else if (_dragSidebarRawWidth >= 130.0) {
                    c.setSidebarCollapsed(false);
                    setState(() {
                      _sidebarWidth = 180.0;
                      _dragSidebarRawWidth = 180.0;
                    });
                  }
                },
                onHorizontalDragEnd: (_) =>
                    setState(() => _draggingSidebar = false),
                onHorizontalDragCancel: () =>
                    setState(() => _draggingSidebar = false),
                child: const SizedBox(width: 6, height: double.infinity),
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
                              WindowControlsBar(tokens: t),
                            ],
                          ),
                        ),

                      // Header Row: Title + Pill Search + "+ New v"
                      Padding(
                        padding: const EdgeInsets.fromLTRB(32, 6, 32, 18),
                        child: Row(
                          children: [
                            Expanded(
                              child: Text(
                                _sectionTitle(c),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  color: t.textPrimary,
                                  fontSize: 28,
                                  fontWeight: FontWeight.w700,
                                  letterSpacing: -0.5,
                                ),
                              ),
                            ),
                            const SizedBox(width: 14),
                            Flexible(
                              child: ConstrainedBox(
                                constraints: const BoxConstraints(maxWidth: 260),
                                child: Container(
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
                                        )
                                      else
                                        Container(
                                          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                                          decoration: BoxDecoration(
                                            color: t.appBg,
                                            borderRadius: BorderRadius.circular(6),
                                            border: Border.all(color: t.border),
                                          ),
                                          child: Text(
                                            'Ctrl+K',
                                            style: TextStyle(
                                              color: t.textSecondary,
                                              fontSize: 10.5,
                                              fontWeight: FontWeight.w500,
                                            ),
                                          ),
                                        ),
                                    ],
                                  ),
                                ),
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

                    // Floating Status Toast Pill
                    Positioned(
                      right: 18,
                      bottom: 18,
                      child: IgnorePointer(
                        ignoring: !_toastVisible,
                        child: AnimatedOpacity(
                          opacity: _toastVisible ? 1.0 : 0.0,
                          duration: const Duration(milliseconds: 180),
                          curve: Curves.easeOutCubic,
                          child: AnimatedSlide(
                            offset: _toastVisible ? Offset.zero : const Offset(0, 0.25),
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
              'Click "+ New" to create a Notebook, Whiteboard, or Import PDF.',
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

  void _confirmDestructiveAction(
    BuildContext context,
    MiNoteTokens t, {
    required String title,
    required String message,
    required String confirmLabel,
    required VoidCallback onConfirm,
  }) {
    showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: t.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(16),
          side: BorderSide(color: t.border),
        ),
        title: Text(
          title,
          style: TextStyle(color: t.textPrimary, fontSize: 16.5, fontWeight: FontWeight.w700),
        ),
        content: Text(
          message,
          style: TextStyle(color: t.textSecondary, fontSize: 13.5),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text('Cancel', style: TextStyle(color: t.textSecondary)),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(
              backgroundColor: const Color(0xFFB91C1C),
              foregroundColor: Colors.white,
            ),
            onPressed: () {
              Navigator.of(ctx).pop();
              onConfirm();
            },
            child: Text(confirmLabel),
          ),
        ],
      ),
    );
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
