part of '../library_screen.dart';

void _showLibraryMoveDialog(
  BuildContext context,
  MiNoteController c,
  List<String> ids, {
  required VoidCallback onMoved,
}) {
  final t = c.tokens;
  showDialog(
    context: context,
    builder: (ctx) => AlertDialog(
      backgroundColor: t.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(16),
        side: BorderSide(color: t.border),
      ),
      title: Text(
        'Move ${ids.length} item${ids.length > 1 ? "s" : ""} to Folder',
        style: TextStyle(color: t.textPrimary, fontSize: 16, fontWeight: FontWeight.w600),
      ),
      content: ConstrainedBox(
        constraints: BoxConstraints(
          maxWidth: (MediaQuery.sizeOf(ctx).width * 0.88).clamp(240.0, 320.0),
        ),
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
            ListTile(
              leading: Icon(Icons.folder_off_outlined, color: t.textSecondary, size: 20),
              title: Text('Unfiled (Root)', style: TextStyle(color: t.textPrimary, fontSize: 14)),
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
              onTap: () {
                c.dispatch({'cmd': 'move_documents', 'ids': ids, 'folder_id': null});
                Navigator.of(ctx).pop();
                onMoved();
              },
            ),
            for (final f in c.folders)
              ListTile(
                leading: Icon(Icons.folder_outlined, color: t.folderYellow, size: 20),
                title: Text(f.name, style: TextStyle(color: t.textPrimary, fontSize: 14)),
                trailing: Text('${f.count}', style: TextStyle(color: t.textSecondary, fontSize: 12)),
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
                onTap: () {
                  c.dispatch({'cmd': 'move_documents', 'ids': ids, 'folder_id': f.id});
                  Navigator.of(ctx).pop();
                  onMoved();
                },
              ),
          ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(ctx).pop(),
          child: Text('Cancel', style: TextStyle(color: t.textSecondary)),
        ),
      ],
    ),
  );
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
            backgroundColor: t.accent,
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

void _showLibraryNewFolderDialog(BuildContext context, MiNoteController c) {
  final t = c.tokens;
  final ctrl = TextEditingController();
  Color picked = _kFolderColors.first;
  showDialog(
    context: context,
    builder: (ctx) => StatefulBuilder(
      builder: (ctx, setDialogState) => AlertDialog(
        backgroundColor: t.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(16),
          side: BorderSide(color: t.border),
        ),
        title: Text(
          'New Folder',
          style: TextStyle(color: t.textPrimary, fontSize: 17, fontWeight: FontWeight.w700),
        ),
        content: ConstrainedBox(
          constraints: BoxConstraints(
            maxWidth: (MediaQuery.sizeOf(ctx).width * 0.88).clamp(240.0, 340.0),
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              TextField(
                controller: ctrl,
                autofocus: true,
                style: TextStyle(color: t.textPrimary, fontSize: 14),
                decoration: InputDecoration(
                  hintText: 'New Folder',
                  hintStyle: TextStyle(color: t.textSecondary),
                  filled: true,
                  fillColor: t.appBg,
                  contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
                  enabledBorder: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(10),
                    borderSide: BorderSide(color: t.border),
                  ),
                  focusedBorder: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(10),
                    borderSide: const BorderSide(color: Color(0xFF3B82F6), width: 1.6),
                  ),
                ),
                onSubmitted: (v) {
                  c.dispatch({
                    'cmd': 'create_folder',
                    'name': v,
                    'r': (picked.r * 255).round(),
                    'g': (picked.g * 255).round(),
                    'b': (picked.b * 255).round(),
                  });
                  Navigator.of(ctx).pop();
                },
              ),
              const SizedBox(height: 16),
              Text(
                'COLOUR',
                style: TextStyle(
                  color: t.textSecondary,
                  fontSize: 11.5,
                  fontWeight: FontWeight.w700,
                  letterSpacing: 0.6,
                ),
              ),
              const SizedBox(height: 10),
              Wrap(
                spacing: 10,
                runSpacing: 10,
                children: [
                  for (final col in _kFolderColors)
                    GestureDetector(
                      onTap: () => setDialogState(() => picked = col),
                      child: Container(
                        width: 30,
                        height: 30,
                        padding: const EdgeInsets.all(2.5),
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          border: Border.all(
                            color: picked == col
                                ? const Color(0xFF3B82F6)
                                : Colors.transparent,
                            width: 2,
                          ),
                        ),
                        child: Container(
                          decoration: BoxDecoration(
                            color: col,
                            shape: BoxShape.circle,
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text('Cancel', style: TextStyle(color: t.textSecondary)),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(
              backgroundColor: const Color(0xFF3B82F6),
              foregroundColor: Colors.white,
              shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
            ),
            onPressed: () {
              c.dispatch({
                'cmd': 'create_folder',
                'name': ctrl.text.trim().isEmpty ? 'New Folder' : ctrl.text,
                'r': (picked.r * 255).round(),
                'g': (picked.g * 255).round(),
                'b': (picked.b * 255).round(),
              });
              Navigator.of(ctx).pop();
            },
            child: const Text('Create'),
          ),
        ],
      ),
    ),
  );
}

void _showLibraryRenameFolderDialog(
  BuildContext context,
  MiNoteController c,
  FolderModel folder,
) {
  final t = c.tokens;
  final ctrl = TextEditingController(text: folder.name);
  showDialog(
    context: context,
    builder: (ctx) => AlertDialog(
      backgroundColor: t.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
        side: BorderSide(color: t.border),
      ),
      title: Text('Rename Folder', style: TextStyle(color: t.textPrimary, fontSize: 16)),
      content: TextField(
        controller: ctrl,
        autofocus: true,
        style: TextStyle(color: t.textPrimary),
        onSubmitted: (v) {
          c.dispatch({'cmd': 'rename_folder', 'id': folder.id, 'name': v});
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
            c.dispatch({'cmd': 'rename_folder', 'id': folder.id, 'name': ctrl.text});
            Navigator.of(ctx).pop();
          },
          child: const Text('Save'),
        ),
      ],
    ),
  );
}

void _showLibraryRenameDialog(
  BuildContext context,
  MiNoteController c,
  DocCardModel doc,
) {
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
