import 'package:material_ui/material_ui.dart';

import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';
import 'lucide_icons.dart';

/// Shared pill shell matching the floating contextual sub-bar style.
class _PillShell extends StatelessWidget {
  final MiNoteTokens tokens;
  final Widget child;
  const _PillShell({required this.tokens, required this.child});

  @override
  Widget build(BuildContext context) {
    final bg = tokens.isDark ? const Color(0xFF1E1E22) : const Color(0xFF26262B);
    return Material(
      color: Colors.transparent,
      child: Container(
        height: 44,
        padding: const EdgeInsets.symmetric(horizontal: 8),
        decoration: BoxDecoration(
          color: bg,
          borderRadius: BorderRadius.circular(22),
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
  const _PillBtn({
    required this.tooltip,
    required this.active,
    required this.accent,
    required this.onTap,
    required this.child,
  });

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: InkWell(
        borderRadius: BorderRadius.circular(14),
        onTap: onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 140),
          width: 34,
          height: 34,
          decoration: BoxDecoration(
            color: active ? accent.withValues(alpha: 0.28) : Colors.transparent,
            borderRadius: BorderRadius.circular(14),
            border: active ? Border.all(color: accent, width: 1.2) : null,
          ),
          alignment: Alignment.center,
          child: child,
        ),
      ),
    );
  }
}

Widget _pillDivider() => Container(
      width: 1,
      height: 22,
      margin: const EdgeInsets.symmetric(horizontal: 6),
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
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final item in const [
            ('fountain', 'Fountain Pen', MiIcon.pen),
            ('ballpoint', 'Ballpoint Pen', MiIcon.ballpoint),
            ('pencil', 'Pencil', MiIcon.pencil),
            ('brush', 'Brush Pen', Icons.brush_rounded),
            ('highlighter', 'Highlighter', MiIcon.highlighter),
          ])
            _PillBtn(
              tooltip: item.$2,
              active: c.activeTool == item.$1,
              accent: t.accent,
              onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': item.$1}),
              child: item.$3 is MiIcon
                  ? LucideIcon(
                      item.$3 as MiIcon,
                      size: 19,
                      color: c.activeTool == item.$1 ? Colors.white : Colors.white70,
                    )
                  : Icon(
                      item.$3 as IconData,
                      size: 19,
                      color: c.activeTool == item.$1 ? Colors.white : Colors.white70,
                    ),
            ),
          if (isHighlighter) ...[
            const SizedBox(width: 2),
            Tooltip(
              message: c.straightHighlighter
                  ? 'Smart Straightening: ON (Straightens near-linear marks, keeps curves)'
                  : 'Smart Straightening: OFF (Freehand)',
              child: InkWell(
                borderRadius: BorderRadius.circular(12),
                onTap: () => c.dispatch({'cmd': 'toggle_straight_highlighter'}),
                child: Container(
                  height: 30,
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  decoration: BoxDecoration(
                    color: c.straightHighlighter
                        ? t.accent.withValues(alpha: 0.28)
                        : Colors.white10,
                    borderRadius: BorderRadius.circular(12),
                    border: c.straightHighlighter ? Border.all(color: t.accent, width: 1.1) : null,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const Icon(Icons.horizontal_rule_rounded, size: 16, color: Colors.white),
                      const SizedBox(width: 3),
                      Text(
                        'Smart',
                        style: TextStyle(
                          color: c.straightHighlighter ? Colors.white : Colors.white70,
                          fontSize: 11.5,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ],
          _pillDivider(),
          for (var i = 0; i < quickWidths.length; i++)
            _PillBtn(
              tooltip: 'Stroke Width ${quickWidths[i]} pt',
              active: (c.strokeWidthPt - quickWidths[i]).abs() < 0.4,
              accent: t.accent,
              onTap: () => c.dispatch({'cmd': 'set_stroke_width', 'width': quickWidths[i]}),
              child: Container(
                width: 18,
                height: (1.5 + i * 2.0).clamp(1.5, 6.0),
                decoration: BoxDecoration(
                  color: Colors.white,
                  borderRadius: BorderRadius.circular(4),
                ),
              ),
            ),
          _pillDivider(),
          for (final idx in quickColors)
            Tooltip(
              message: 'Quick Color',
              child: InkWell(
                borderRadius: BorderRadius.circular(16),
                onTap: () => c.dispatch({'cmd': 'select_color', 'index': idx}),
                child: Container(
                  width: 32,
                  height: 32,
                  alignment: Alignment.center,
                  child: Container(
                    width: 21,
                    height: 21,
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
            onTap: onOpenFullColors,
            child: const Icon(Icons.add_circle_outline_rounded, size: 20, color: Colors.white70),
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

/// Contextual floating pill for Text style (size, bold, quick colors - Photo 7 without empty '...').
class TextFloatingPill extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;

  const TextFloatingPill({
    super.key,
    required this.controller,
    required this.tokens,
  });

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    const quickColors = [0, 1, 2, 3];

    return _PillShell(
      tokens: t,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          _PillBtn(
            tooltip: 'Decrease Font Size',
            active: false,
            accent: t.accent,
            onTap: () => c.setTextFontSize(c.textFontSizePt - 2.0),
            child: const Icon(Icons.remove_rounded, size: 18, color: Colors.white),
          ),
          Container(
            constraints: const BoxConstraints(minWidth: 34),
            alignment: Alignment.center,
            child: Text(
              '${c.textFontSizePt.round()}',
              style: const TextStyle(
                color: Colors.white,
                fontSize: 13,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          _PillBtn(
            tooltip: 'Increase Font Size',
            active: false,
            accent: t.accent,
            onTap: () => c.setTextFontSize(c.textFontSizePt + 2.0),
            child: const Icon(Icons.add_rounded, size: 18, color: Colors.white),
          ),
          _pillDivider(),
          _PillBtn(
            tooltip: 'Bold',
            active: c.textBold,
            accent: t.accent,
            onTap: c.toggleTextBold,
            child: const Text(
              'B',
              style: TextStyle(
                color: Colors.white,
                fontSize: 15,
                fontWeight: FontWeight.w800,
              ),
            ),
          ),
          _pillDivider(),
          for (final idx in quickColors)
            Tooltip(
              message: 'Text Color',
              child: InkWell(
                borderRadius: BorderRadius.circular(16),
                onTap: () => c.dispatch({'cmd': 'select_color', 'index': idx}),
                child: Container(
                  width: 30,
                  height: 30,
                  alignment: Alignment.center,
                  child: Container(
                    width: 20,
                    height: 20,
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
        ],
      ),
    );
  }
}
