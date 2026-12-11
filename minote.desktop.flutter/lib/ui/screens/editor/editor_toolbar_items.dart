part of '../editor_screen.dart';

class _DocumentTabChip extends StatefulWidget {
  final TabModel tab;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  final VoidCallback onClose;
  const _DocumentTabChip({
    required this.tab,
    required this.tokens,
    required this.onTap,
    required this.onClose,
  });

  @override
  State<_DocumentTabChip> createState() => _DocumentTabChipState();
}

class _DocumentTabChipState extends State<_DocumentTabChip> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final active = widget.tab.active;
    final bg = active
        ? (t.isDark ? t.accent.withValues(alpha: 0.85) : t.selection)
        : (_hovered ? t.hover : Colors.transparent);
    final fg = active
        ? (t.isDark ? Colors.white : t.accent)
        : t.textSecondary;

    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: Container(
          height: 32,
          margin: const EdgeInsets.only(right: 6),
          padding: const EdgeInsets.symmetric(horizontal: 12),
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(8),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              LucideIcon(
                widget.tab.isPdf ? MiIcon.fileText : MiIcon.pen,
                size: 13.5,
                color: fg,
              ),
              const SizedBox(width: 6),
              ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 165),
                child: Text(
                  widget.tab.title,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    color: fg,
                    fontSize: 12.5,
                    fontWeight: active ? FontWeight.w600 : FontWeight.w500,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              GestureDetector(
                onTap: widget.onClose,
                child: LucideIcon(MiIcon.close, size: 13, color: fg),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _PrimaryPenButton extends StatelessWidget {
  final String activeTool;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _PrimaryPenButton({
    required this.activeTool,
    required this.tokens,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    final isPen = activeTool == 'fountain' || activeTool == 'ballpoint' || activeTool == 'pencil';
    final icon = switch (activeTool) {
      'ballpoint' => MiIcon.ballpoint,
      'pencil' => MiIcon.pencil,
      _ => MiIcon.pen,
    };
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        onTap: onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 150),
          width: 36,
          height: 32,
          decoration: BoxDecoration(
            color: isPen ? tokens.accent : Colors.transparent,
            borderRadius: BorderRadius.circular(8),
          ),
          alignment: Alignment.center,
          child: LucideIcon(
            icon,
            size: 17,
            color: isPen ? Colors.white : tokens.textPrimary,
          ),
        ),
      ),
    );
  }
}

class _ColorSwatchDot extends StatelessWidget {
  final Color color;
  final bool active;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _ColorSwatchDot({
    required this.color,
    required this.active,
    required this.tokens,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        onTap: onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 150),
          width: 24,
          height: 24,
          margin: const EdgeInsets.symmetric(horizontal: 3),
          padding: const EdgeInsets.all(2.5),
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            border: Border.all(
              color: active ? tokens.textPrimary : Colors.transparent,
              width: 1.6,
            ),
          ),
          child: DecoratedBox(
            decoration: BoxDecoration(
              color: color,
              shape: BoxShape.circle,
              border: Border.all(color: tokens.border, width: 0.8),
            ),
          ),
        ),
      ),
    );
  }
}

class _PillDropdown extends StatelessWidget {
  final String label;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _PillDropdown({required this.label, required this.tokens, required this.onTap});

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        onTap: onTap,
        child: Container(
          height: 28,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          decoration: BoxDecoration(
            color: tokens.surface,
            borderRadius: BorderRadius.circular(7),
            border: Border.all(color: tokens.border),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                label,
                style: TextStyle(
                  color: tokens.textPrimary,
                  fontSize: 12,
                  fontWeight: FontWeight.w500,
                ),
              ),
              const SizedBox(width: 4),
              LucideIcon(MiIcon.chevronDown, size: 14, color: tokens.textSecondary),
            ],
          ),
        ),
      ),
    );
  }
}

class _ToolbarDivider extends StatelessWidget {
  final MiNoteTokens tokens;
  const _ToolbarDivider({required this.tokens});

  @override
  Widget build(BuildContext context) {
    return Container(
      width: 1,
      height: 22,
      margin: const EdgeInsets.symmetric(horizontal: 8),
      color: tokens.border,
    );
  }
}
