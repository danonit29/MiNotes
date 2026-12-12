part of '../library_screen.dart';

class _SidebarNavItem extends StatefulWidget {
  final MiIcon? icon;
  final IconData? materialIcon;
  final String label;
  final bool collapsed;
  final bool selected;
  final MiNoteTokens tokens;
  final VoidCallback onTap;

  const _SidebarNavItem({
    this.icon,
    this.materialIcon,
    required this.label,
    required this.collapsed,
    required this.selected,
    required this.tokens,
    required this.onTap,
  }) : assert(icon != null || materialIcon != null);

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
              widget.icon != null
                  ? LucideIcon(widget.icon!, size: 20, color: iconColor)
                  : Icon(widget.materialIcon, size: 20, color: iconColor),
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
  final List<TreeDocModel> childDocs;
  final bool showFiles;
  final ValueChanged<String>? onOpenDoc;
  const _FolderNavRow({
    required this.folder,
    required this.collapsed,
    required this.selected,
    required this.tokens,
    required this.onTap,
    this.childDocs = const [],
    this.showFiles = false,
    this.onOpenDoc,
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
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        MouseRegion(
          cursor: SystemMouseCursors.click,
          onEnter: (_) => setState(() => _hovered = true),
          onExit: (_) => setState(() => _hovered = false),
          child: GestureDetector(
            onTap: widget.onTap,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 140),
              height: 36,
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
                  LucideIcon(MiIcon.folder, size: 19, color: widget.folder.color),
                  if (!widget.collapsed) ...[
                    const SizedBox(width: 10),
                    Expanded(
                      child: Text(
                        widget.folder.name,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(color: t.textPrimary, fontSize: 13.5),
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
        ),
        if (!widget.collapsed)
          AnimatedSize(
            duration: const Duration(milliseconds: 210),
            curve: Curves.easeOutCubic,
            alignment: Alignment.topCenter,
            child: (widget.showFiles && widget.childDocs.isNotEmpty)
                ? Padding(
                    padding: const EdgeInsets.only(left: 22, top: 2, bottom: 4),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        for (final doc in widget.childDocs)
                          _TreeDocLeafRow(
                            doc: doc,
                            tokens: t,
                            onTap: () => widget.onOpenDoc?.call(doc.id),
                          ),
                      ],
                    ),
                  )
                : const SizedBox.shrink(),
          ),
      ],
    );
  }
}

class _TreeDocLeafRow extends StatefulWidget {
  final TreeDocModel doc;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _TreeDocLeafRow({required this.doc, required this.tokens, required this.onTap});

  @override
  State<_TreeDocLeafRow> createState() => _TreeDocLeafRowState();
}

class _TreeDocLeafRowState extends State<_TreeDocLeafRow> {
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
          duration: const Duration(milliseconds: 120),
          height: 29,
          padding: const EdgeInsets.symmetric(horizontal: 8),
          decoration: BoxDecoration(
            color: _hovered ? t.hover : Colors.transparent,
            borderRadius: BorderRadius.circular(6),
          ),
          child: Row(
            children: [
              Icon(
                widget.doc.isPdf ? Icons.picture_as_pdf_outlined : Icons.description_outlined,
                size: 15,
                color: widget.doc.isPdf ? t.accent : t.textSecondary,
              ),
              const SizedBox(width: 7),
              Expanded(
                child: Text(
                  widget.doc.title,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(color: t.textSecondary, fontSize: 12.5),
                ),
              ),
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
