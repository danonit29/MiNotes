part of '../library_screen.dart';

class _LiquidGlassSelectionBar extends StatelessWidget {
  final MiNoteTokens tokens;
  final bool isTrash;
  final VoidCallback onMove;
  final VoidCallback onDuplicate;
  final VoidCallback onDelete;

  const _LiquidGlassSelectionBar({
    required this.tokens,
    required this.isTrash,
    required this.onMove,
    required this.onDuplicate,
    required this.onDelete,
  });

  @override
  Widget build(BuildContext context) {
    final t = tokens;
    return ClipRRect(
      borderRadius: BorderRadius.circular(20),
      child: BackdropFilter(
        filter: ui.ImageFilter.blur(sigmaX: 18, sigmaY: 18),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
          decoration: BoxDecoration(
            color: t.isDark
                ? const Color(0xCC242429)
                : const Color(0xDCFFFFFF),
            borderRadius: BorderRadius.circular(20),
            border: Border.all(
              color: t.isDark
                  ? Colors.white.withValues(alpha: 0.14)
                  : Colors.black.withValues(alpha: 0.08),
            ),
            boxShadow: [
              BoxShadow(
                color: Colors.black.withValues(alpha: t.isDark ? 0.42 : 0.16),
                blurRadius: 24,
                offset: const Offset(0, 8),
              ),
            ],
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              _LiquidBarButton(
                icon: Icons.drive_file_move_outlined,
                label: 'Move',
                color: t.textPrimary,
                hoverBg: t.hover,
                onTap: onMove,
              ),
              const SizedBox(width: 6),
              _LiquidBarButton(
                icon: Icons.copy_all_rounded,
                label: 'Duplicate',
                color: t.textPrimary,
                hoverBg: t.hover,
                onTap: onDuplicate,
              ),
              const SizedBox(width: 6),
              _LiquidBarButton(
                icon: Icons.delete_outline_rounded,
                label: isTrash ? 'Delete Forever' : 'Delete',
                color: t.accent,
                hoverBg: t.accent.withValues(alpha: 0.12),
                onTap: onDelete,
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _LiquidBarButton extends StatefulWidget {
  final IconData icon;
  final String label;
  final Color color;
  final Color hoverBg;
  final VoidCallback onTap;
  const _LiquidBarButton({
    required this.icon,
    required this.label,
    required this.color,
    required this.hoverBg,
    required this.onTap,
  });

  @override
  State<_LiquidBarButton> createState() => _LiquidBarButtonState();
}

class _LiquidBarButtonState extends State<_LiquidBarButton> {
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
          curve: Curves.easeOutCubic,
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
          decoration: BoxDecoration(
            color: _hovered ? widget.hoverBg : Colors.transparent,
            borderRadius: BorderRadius.circular(14),
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(widget.icon, size: 21, color: widget.color),
              const SizedBox(height: 3),
              Text(
                widget.label,
                style: TextStyle(
                  color: widget.color,
                  fontSize: 11.5,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
