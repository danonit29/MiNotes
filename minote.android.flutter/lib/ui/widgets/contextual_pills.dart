import 'package:material_ui/material_ui.dart';

import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';
import 'lucide_icons.dart';
import 'window_chrome.dart';

/// Shared pill shell matching the floating contextual sub-bar style.
class _PillShell extends StatelessWidget {
  final MiNoteTokens tokens;
  final Widget child;
  final double height;
  final double horizontalPadding;
  const _PillShell({
    required this.tokens,
    required this.child,
    this.height = 44,
    this.horizontalPadding = 8,
  });

  @override
  Widget build(BuildContext context) {
    final bg = tokens.isDark ? const Color(0xFF1E1E22) : const Color(0xFF26262B);
    return Material(
      color: Colors.transparent,
      child: Container(
        height: height,
        padding: EdgeInsets.symmetric(horizontal: horizontalPadding),
        decoration: BoxDecoration(
          color: bg,
          borderRadius: BorderRadius.circular(height / 2),
          border: Border.all(color: Colors.white12),
          boxShadow: const [
            BoxShadow(color: Colors.black45, blurRadius: 16, offset: Offset(0, 6)),
          ],
        ),
        child: child,
      ),
    );
  }
}

class _PillBtn extends StatelessWidget {
  final String tooltip;
  final bool active;
  final Color accent;
  final VoidCallback onTap;
  final Widget child;
  final double size;
  final double radius;
  const _PillBtn({
    required this.tooltip,
    required this.active,
    required this.accent,
    required this.onTap,
    required this.child,
    this.size = 34,
    this.radius = 14,
  });

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: MiAccessibleTap(
        label: tooltip,
        selected: active,
        focusColor: accent,
        borderRadius: BorderRadius.circular(radius),
        onTap: onTap,
        builder: (ctx, hovered, _) => AnimatedContainer(
          duration: miMotionDuration(ctx, 140),
          width: size,
          height: size,
          decoration: BoxDecoration(
            color: active
                ? accent.withValues(alpha: 0.28)
                : (hovered ? Colors.white12 : Colors.transparent),
            borderRadius: BorderRadius.circular(radius),
            border: active ? Border.all(color: accent, width: 1.2) : null,
          ),
          alignment: Alignment.center,
          child: child,
        ),
      ),
    );
  }
}

Widget _pillDivider({double height = 22, double horizontalMargin = 6}) => Container(
      width: 1,
      height: height,
      margin: EdgeInsets.symmetric(horizontal: horizontalMargin),
      color: Colors.white24,
    );

/// Contextual floating pill for Pen & Highlighter tools (Photos 1-5).
class PenFloatingPill extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final VoidCallback onOpenFullColors;

  const PenFloatingPill({
    super.key,
    required this.controller,
    required this.tokens,
    required this.onOpenFullColors,
  });

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    const quickWidths = [1.5, 3.0, 6.0];
    const quickColors = [0, 1, 2, 4];
    final isHighlighter = c.activeTool == 'highlighter';

    return _PillShell(
      tokens: t,
      height: 52,
      horizontalPadding: 12,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final item in const [
            ('ballpoint', 'Ballpoint Pen', MiIcon.ballpoint),
            ('fountain', 'Fountain Pen', MiIcon.pen),
            ('pencil', 'Pencil', MiIcon.pencil),
            ('brush', 'Brush Pen', Icons.brush_rounded),
            ('highlighter', 'Highlighter', MiIcon.highlighter),
          ])
            _PillBtn(
              tooltip: item.$2,
              active: c.activeTool == item.$1,
              accent: t.accent,
              size: 40,
              radius: 16,
              onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': item.$1}),
              child: item.$3 is MiIcon
                  ? LucideIcon(
                      item.$3 as MiIcon,
                      size: 22,
                      color: c.activeTool == item.$1 ? Colors.white : Colors.white70,
                    )
                  : Icon(
                      item.$3 as IconData,
                      size: 22,
                      color: c.activeTool == item.$1 ? Colors.white : Colors.white70,
                    ),
            ),
          if (isHighlighter) ...[
            const SizedBox(width: 4),
            Tooltip(
              message: c.straightHighlighter
                  ? 'Smart Straightening: ON (Straightens near-linear marks, keeps curves)'
                  : 'Smart Straightening: OFF (Freehand)',
              child: InkWell(
                borderRadius: BorderRadius.circular(14),
                onTap: () => c.dispatch({'cmd': 'toggle_straight_highlighter'}),
                child: Container(
                  height: 34,
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  decoration: BoxDecoration(
                    color: c.straightHighlighter
                        ? t.accent.withValues(alpha: 0.28)
                        : Colors.white10,
                    borderRadius: BorderRadius.circular(14),
                    border: c.straightHighlighter ? Border.all(color: t.accent, width: 1.1) : null,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const Icon(Icons.horizontal_rule_rounded, size: 18, color: Colors.white),
                      const SizedBox(width: 4),
                      Text(
                        'Smart',
                        style: TextStyle(
                          color: c.straightHighlighter ? Colors.white : Colors.white70,
                          fontSize: 12.5,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ],
          _pillDivider(height: 26, horizontalMargin: 8),
          for (var i = 0; i < quickWidths.length; i++)
            _PillBtn(
              tooltip: 'Stroke Width ${quickWidths[i]} pt',
              active: (c.strokeWidthPt - quickWidths[i]).abs() < 0.4,
              accent: t.accent,
              size: 40,
              radius: 16,
              onTap: () => c.dispatch({'cmd': 'set_stroke_width', 'width': quickWidths[i]}),
              child: Container(
                width: 21,
                height: (2.0 + i * 2.2).clamp(2.0, 6.8),
                decoration: BoxDecoration(
                  color: Colors.white,
                  borderRadius: BorderRadius.circular(4),
                ),
              ),
            ),
          _pillDivider(height: 26, horizontalMargin: 8),
          for (final idx in quickColors)
            Tooltip(
              message: 'Quick Color',
              child: InkWell(
                borderRadius: BorderRadius.circular(18),
                onTap: () => c.dispatch({'cmd': 'select_color', 'index': idx}),
                child: Container(
                  width: 38,
                  height: 38,
                  alignment: Alignment.center,
                  child: Container(
                    width: 24,
                    height: 24,
                    decoration: BoxDecoration(
                      color: idx == 0 ? const Color(0xFF161618) : kInkPalette[idx],
                      shape: BoxShape.circle,
                      border: Border.all(
                        color: c.activeColorIndex == idx ? Colors.white : Colors.white24,
                        width: c.activeColorIndex == idx ? 2.2 : 1.0,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          _PillBtn(
            tooltip: 'More Ink Colors',
            active: false,
            accent: t.accent,
            size: 40,
            radius: 16,
            onTap: onOpenFullColors,
            child: const Icon(Icons.add_circle_outline_rounded, size: 23, color: Colors.white70),
          ),
        ],
      ),
    );
  }
}

/// Contextual floating pill for Eraser modes and 3 tip sizes (Photo 6).
class EraserFloatingPill extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;

  const EraserFloatingPill({
    super.key,
    required this.controller,
    required this.tokens,
  });

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    final isWhole = c.activeTool == 'whole_eraser';
    const sizes = [
      (7.0, 9.0, 'Small Eraser'),
      (13.0, 14.0, 'Medium Eraser'),
      (24.0, 20.0, 'Large Eraser'),
    ];

    return _PillShell(
      tokens: t,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          _EraserModeChip(
            label: 'Standard',
            active: !isWhole,
            accent: t.accent,
            onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'partial_eraser'}),
          ),
          const SizedBox(width: 4),
          _EraserModeChip(
            label: 'Whole Stroke',
            active: isWhole,
            accent: t.accent,
            onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'whole_eraser'}),
          ),
          _pillDivider(),
          for (final item in sizes)
            _PillBtn(
              tooltip: item.$3,
              active: (c.eraserRadiusPt - item.$1).abs() < 2.0,
              accent: t.accent,
              onTap: () => c.dispatch({'cmd': 'set_eraser_radius', 'radius_pt': item.$1}),
              child: Container(
                width: item.$2,
                height: item.$2,
                decoration: BoxDecoration(
                  color: Colors.white.withValues(alpha: 0.85),
                  shape: BoxShape.circle,
                  border: Border.all(color: Colors.white54, width: 1.0),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

class _EraserModeChip extends StatelessWidget {
  final String label;
  final bool active;
  final Color accent;
  final VoidCallback onTap;
  const _EraserModeChip({
    required this.label,
    required this.active,
    required this.accent,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return InkWell(
      borderRadius: BorderRadius.circular(14),
      onTap: onTap,
      child: Container(
        height: 30,
        padding: const EdgeInsets.symmetric(horizontal: 10),
        decoration: BoxDecoration(
          color: active ? accent.withValues(alpha: 0.28) : Colors.white10,
          borderRadius: BorderRadius.circular(14),
          border: active ? Border.all(color: accent, width: 1.1) : null,
        ),
        alignment: Alignment.center,
        child: Text(
          label,
          style: TextStyle(
            color: active ? Colors.white : Colors.white70,
            fontSize: 12,
            fontWeight: active ? FontWeight.w600 : FontWeight.w400,
          ),
        ),
      ),
    );
  }
}
