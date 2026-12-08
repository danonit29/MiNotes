import 'package:material_ui/material_ui.dart';

import '../../core/bridge/win32_window.dart';
import '../../core/theme/design_tokens.dart';
import 'lucide_icons.dart';

class MiNoteBrandMark extends StatelessWidget {
  final double size;
  final MiNoteTokens tokens;
  const MiNoteBrandMark({super.key, this.size = 28, required this.tokens});

  @override
  Widget build(BuildContext context) {
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: tokens.accent,
        borderRadius: BorderRadius.circular(size * 0.27),
        boxShadow: [
          BoxShadow(
            color: tokens.accent.withValues(alpha: 0.28),
            blurRadius: 8,
            offset: const Offset(0, 2),
          ),
        ],
      ),
      child: CustomPaint(painter: _BrandSquigglePainter()),
    );
  }
}

class _BrandSquigglePainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = Colors.white
      ..style = PaintingStyle.stroke
      ..strokeWidth = size.width * 0.105
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final w = size.width;
    final h = size.height;
    final path = Path()
      ..moveTo(w * 0.24, h * 0.72)
      ..lineTo(w * 0.34, h * 0.30)
      ..lineTo(w * 0.48, h * 0.62)
      ..lineTo(w * 0.62, h * 0.30)
      ..lineTo(w * 0.75, h * 0.68);
    canvas.drawPath(path, p);
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}

class WindowControlsBar extends StatelessWidget {
  final MiNoteTokens tokens;
  const WindowControlsBar({super.key, required this.tokens});

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        _WinCtrlBtn(
          icon: Icons.remove_rounded,
          tokens: tokens,
          onTap: Win32WindowControls.minimize,
        ),
        _WinCtrlBtn(
          icon: Icons.crop_square_rounded,
          size: 14,
          tokens: tokens,
          onTap: Win32WindowControls.toggleMaximize,
        ),
        _WinCtrlBtn(
          icon: Icons.close_rounded,
          tokens: tokens,
          isClose: true,
          onTap: Win32WindowControls.close,
        ),
      ],
    );
  }
}

class _WinCtrlBtn extends StatefulWidget {
  final IconData icon;
  final double size;
  final MiNoteTokens tokens;
  final bool isClose;
  final VoidCallback onTap;

  const _WinCtrlBtn({
    required this.icon,
    required this.tokens,
    required this.onTap,
    this.size = 16,
    this.isClose = false,
  });

  @override
  State<_WinCtrlBtn> createState() => _WinCtrlBtnState();
}

class _WinCtrlBtnState extends State<_WinCtrlBtn> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final bg = _hovered
        ? (widget.isClose ? const Color(0xFFD33240) : widget.tokens.hover)
        : Colors.transparent;
    final fg = _hovered && widget.isClose ? Colors.white : widget.tokens.textSecondary;
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 130),
          width: 34,
          height: 28,
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(6),
          ),
          alignment: Alignment.center,
          child: Icon(widget.icon, size: widget.size, color: fg),
        ),
      ),
    );
  }
}

class ThemePillToggle extends StatelessWidget {
  final bool isDark;
  final MiNoteTokens tokens;
  final VoidCallback onToggle;

  const ThemePillToggle({
    super.key,
    required this.isDark,
    required this.tokens,
    required this.onToggle,
  });

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        onTap: onToggle,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 220),
          curve: Curves.easeOutCubic,
          width: 64,
          height: 30,
          padding: const EdgeInsets.all(3),
          decoration: BoxDecoration(
            color: tokens.surface,
            borderRadius: BorderRadius.circular(16),
            border: Border.all(color: tokens.border),
          ),
          child: Stack(
            children: [
              AnimatedAlign(
                duration: const Duration(milliseconds: 220),
                curve: Curves.easeOutCubic,
                alignment: isDark ? Alignment.centerRight : Alignment.centerLeft,
                child: Container(
                  width: 26,
                  height: 22,
                  decoration: BoxDecoration(
                    color: tokens.accent,
                    borderRadius: BorderRadius.circular(12),
                  ),
                ),
              ),
              Row(
                children: [
                  Expanded(
                    child: Center(
                      child: Icon(
                        Icons.wb_sunny_outlined,
                        size: 14,
                        color: !isDark ? Colors.white : tokens.textSecondary,
                      ),
                    ),
                  ),
                  Expanded(
                    child: Center(
                      child: Icon(
                        Icons.nightlight_round,
                        size: 13,
                        color: isDark ? Colors.white : tokens.textSecondary,
                      ),
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class AnimatedIconBtn extends StatefulWidget {
  final IconData? icon;
  final MiIcon? lucideIcon;
  final String? tooltip;
  final bool active;
  final bool enabled;
  final MiNoteTokens tokens;
  final VoidCallback? onTap;
  final double size;

  const AnimatedIconBtn({
    super.key,
    this.icon,
    this.lucideIcon,
    required this.tokens,
    this.tooltip,
    this.active = false,
    this.enabled = true,
    this.onTap,
    this.size = 32,
  }) : assert(icon != null || lucideIcon != null);

  @override
  State<AnimatedIconBtn> createState() => _AnimatedIconBtnState();
}

class _AnimatedIconBtnState extends State<AnimatedIconBtn> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final bg = widget.active
        ? t.selection
        : (_hovered && widget.enabled ? t.hover : Colors.transparent);
    final fg = !widget.enabled
        ? t.textSecondary.withValues(alpha: 0.45)
        : (widget.active ? t.accent : t.textPrimary);

    final child = MouseRegion(
      cursor: widget.enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.enabled ? widget.onTap : null,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 140),
          curve: Curves.easeOutCubic,
          width: widget.size,
          height: widget.size,
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(8),
            border: widget.active ? Border.all(color: t.accent.withValues(alpha: 0.45)) : null,
          ),
          alignment: Alignment.center,
          child: widget.lucideIcon != null
              ? LucideIcon(widget.lucideIcon!, size: 17, color: fg)
              : Icon(widget.icon, size: 17, color: fg),
        ),
      ),
    );

    if (widget.tooltip != null) {
      return Tooltip(message: widget.tooltip!, child: child);
    }
    return child;
  }
}
