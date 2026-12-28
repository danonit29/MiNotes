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
    this.height = 50,
    this.horizontalPadding = 10,
  });

  @override
  Widget build(BuildContext context) {
    final bg = tokens.isDark ? const Color(0xEE222227) : const Color(0xF6FFFFFF);
    final borderColor = tokens.isDark ? Colors.white12 : tokens.border;
    final shadowColor = tokens.isDark
        ? Colors.black.withValues(alpha: 0.48)
        : Colors.black.withValues(alpha: 0.13);
    final maxW = MediaQuery.sizeOf(context).width - 16.0;
    return Material(
      color: Colors.transparent,
      child: ConstrainedBox(
        constraints: BoxConstraints(maxWidth: maxW > 0 ? maxW : 344.0),
        child: Container(
          height: height,
          padding: EdgeInsets.symmetric(horizontal: horizontalPadding),
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(height / 2),
            border: Border.all(color: borderColor),
            boxShadow: [
              BoxShadow(color: shadowColor, blurRadius: 18, offset: const Offset(0, 6)),
            ],
          ),
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: child,
          ),
        ),
      ),
    );
  }
}

class _PillBtn extends StatelessWidget {
  final String tooltip;
  final bool active;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  final Widget child;
  final double size;
  final double radius;
  const _PillBtn({
    required this.tooltip,
    required this.active,
    required this.tokens,
    required this.onTap,
    required this.child,
    this.size = 34,
    this.radius = 14,
  });

  @override
  Widget build(BuildContext context) {
    final hoverBg = tokens.isDark ? Colors.white12 : Colors.black.withValues(alpha: 0.06);
    final activeBg = tokens.accent.withValues(alpha: tokens.isDark ? 0.28 : 0.14);
    return Tooltip(
      message: tooltip,
      child: MiAccessibleTap(
        label: tooltip,
        selected: active,
        focusColor: tokens.accent,
        borderRadius: BorderRadius.circular(radius),
        onTap: onTap,
        builder: (ctx, hovered, _) => ConstrainedBox(
          constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
          child: Center(
            child: AnimatedContainer(
              duration: miMotionDuration(ctx, 140),
              width: size,
              height: size,
              decoration: BoxDecoration(
                color: active ? activeBg : (hovered ? hoverBg : Colors.transparent),
                borderRadius: BorderRadius.circular(radius),
                border: active ? Border.all(color: tokens.accent, width: 1.2) : null,
              ),
              alignment: Alignment.center,
              child: child,
            ),
          ),
        ),
      ),
    );
  }
}

Widget _pillDivider(MiNoteTokens tokens, {double height = 22, double horizontalMargin = 6}) =>
    Container(
      width: 1,
      height: height,
      margin: EdgeInsets.symmetric(horizontal: horizontalMargin),
      color: tokens.isDark ? Colors.white24 : tokens.border,
    );

/// Contextual floating pill for Pen & Highlighter tools.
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
    final fg = t.isDark ? Colors.white : const Color(0xFF18181B);
    final muted = t.isDark ? Colors.white70 : const Color(0xFF52525B);

    return _PillShell(
      tokens: t,
      height: 50,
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
              tokens: t,
              size: 38,
              radius: 15,
              onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': item.$1}),
              child: item.$3 is MiIcon
                  ? LucideIcon(
                      item.$3 as MiIcon,
                      size: 20,
                      color: c.activeTool == item.$1 ? t.accent : muted,
                    )
                  : Icon(
                      item.$3 as IconData,
                      size: 20,
                      color: c.activeTool == item.$1 ? t.accent : muted,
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
                  height: 32,
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  decoration: BoxDecoration(
                    color: c.straightHighlighter
                        ? t.accent.withValues(alpha: t.isDark ? 0.28 : 0.14)
                        : (t.isDark ? Colors.white10 : Colors.black.withValues(alpha: 0.05)),
                    borderRadius: BorderRadius.circular(14),
                    border: c.straightHighlighter ? Border.all(color: t.accent, width: 1.1) : null,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        Icons.horizontal_rule_rounded,
                        size: 16,
                        color: c.straightHighlighter ? t.accent : muted,
                      ),
                      const SizedBox(width: 4),
                      Text(
                        'Smart',
                        style: TextStyle(
                          color: c.straightHighlighter ? (t.isDark ? Colors.white : t.accent) : muted,
                          fontSize: 12,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ],
          _pillDivider(t, height: 24, horizontalMargin: 7),
          for (var i = 0; i < quickWidths.length; i++)
            _PillBtn(
              tooltip: 'Stroke Width ${quickWidths[i]} pt',
              active: (c.strokeWidthPt - quickWidths[i]).abs() < 0.4,
              tokens: t,
              size: 36,
              radius: 14,
              onTap: () => c.dispatch({'cmd': 'set_stroke_width', 'width': quickWidths[i]}),
              child: Container(
                width: 19,
                height: (2.0 + i * 2.1).clamp(2.0, 6.4),
                decoration: BoxDecoration(
                  color: (c.strokeWidthPt - quickWidths[i]).abs() < 0.4 ? t.accent : fg,
                  borderRadius: BorderRadius.circular(4),
                ),
              ),
            ),
          _pillDivider(t, height: 24, horizontalMargin: 7),
          for (final idx in quickColors)
            Tooltip(
              message: 'Quick Color',
              child: InkWell(
                borderRadius: BorderRadius.circular(18),
                onTap: () => c.dispatch({'cmd': 'select_color', 'index': idx}),
                child: Container(
                  width: 48,
                  height: 48,
                  alignment: Alignment.center,
                  child: Container(
                    width: 22,
                    height: 22,
                    decoration: BoxDecoration(
                      color: idx == 0 ? const Color(0xFF161618) : kInkPalette[idx],
                      shape: BoxShape.circle,
                      border: Border.all(
                        color: c.activeColorIndex == idx
                            ? (t.isDark ? Colors.white : t.accent)
                            : (t.isDark ? Colors.white24 : Colors.black12),
                        width: c.activeColorIndex == idx ? 2.4 : 1.0,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          _PillBtn(
            tooltip: 'More Ink Colors',
            active: false,
            tokens: t,
            size: 36,
            radius: 14,
            onTap: onOpenFullColors,
            child: Icon(Icons.add_circle_outline_rounded, size: 21, color: muted),
          ),
        ],
      ),
    );
  }
}

/// Contextual floating pill for Eraser modes and 3 tip sizes.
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
    final fg = t.isDark ? Colors.white : const Color(0xFF18181B);
    const sizes = [
      (7.0, 9.0, 'Small Eraser'),
      (13.0, 14.0, 'Medium Eraser'),
      (24.0, 20.0, 'Large Eraser'),
    ];

    return _PillShell(
      tokens: t,
      height: 50,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          _EraserModeChip(
            label: 'Standard',
            active: !isWhole,
            tokens: t,
            onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'partial_eraser'}),
          ),
          const SizedBox(width: 4),
          _EraserModeChip(
            label: 'Whole Stroke',
            active: isWhole,
            tokens: t,
            onTap: () => c.dispatch({'cmd': 'select_tool', 'tool': 'whole_eraser'}),
          ),
          _pillDivider(t),
          for (final item in sizes)
            _PillBtn(
              tooltip: item.$3,
              active: (c.eraserRadiusPt - item.$1).abs() < 2.0,
              tokens: t,
              onTap: () => c.dispatch({'cmd': 'set_eraser_radius', 'radius_pt': item.$1}),
              child: Container(
                width: item.$2,
                height: item.$2,
                decoration: BoxDecoration(
                  color: fg.withValues(alpha: 0.85),
                  shape: BoxShape.circle,
                  border: Border.all(color: fg.withValues(alpha: 0.45), width: 1.0),
                ),
              ),
            ),
          _pillDivider(t),
          _EraserModeChip(
            label: 'Tape',
            active: c.eraserDeletesTape,
            tokens: t,
            onTap: () => c.dispatch({'cmd': 'toggle_eraser_deletes_tape'}),
          ),
        ],
      ),
    );
  }
}

/// Single circular swatch button showing the active washi color; tapping reveals a compact
/// popover strip with all 5 pastel options right above the bottom pill.
class _TapeColorDotPicker extends StatefulWidget {
  final Color currentColor;
  final MiNoteTokens tokens;
  final ValueChanged<Color> onPick;

  const _TapeColorDotPicker({
    required this.currentColor,
    required this.tokens,
    required this.onPick,
  });

  @override
  State<_TapeColorDotPicker> createState() => _TapeColorDotPickerState();
}

class _TapeColorDotPickerState extends State<_TapeColorDotPicker> {
  final LayerLink _link = LayerLink();
  OverlayEntry? _entry;

  void _hide() {
    _entry?.remove();
    _entry = null;
  }

  void _toggle() {
    if (_entry != null) {
      _hide();
      return;
    }
    final overlay = Overlay.of(context);
    final t = widget.tokens;
    final bg = t.isDark ? const Color(0xF2222227) : const Color(0xFAFFFFFF);
    final border = t.isDark ? Colors.white12 : t.border;
    _entry = OverlayEntry(
      builder: (ctx) => Stack(
        children: [
          Positioned.fill(
            child: GestureDetector(
              behavior: HitTestBehavior.translucent,
              onTap: _hide,
            ),
          ),
          CompositedTransformFollower(
            link: _link,
            showWhenUnlinked: false,
            targetAnchor: Alignment.topCenter,
            followerAnchor: Alignment.bottomCenter,
            offset: const Offset(0, -10),
            child: Material(
              color: Colors.transparent,
              child: Container(
                height: 44,
                padding: const EdgeInsets.symmetric(horizontal: 10),
                decoration: BoxDecoration(
                  color: bg,
                  borderRadius: BorderRadius.circular(22),
                  border: Border.all(color: border),
                  boxShadow: [
                    BoxShadow(
                      color: Colors.black.withValues(alpha: t.isDark ? 0.48 : 0.14),
                      blurRadius: 16,
                      offset: const Offset(0, 6),
                    ),
                  ],
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    for (final col in TapeFloatingPill.washiPalette)
                      InkWell(
                        borderRadius: BorderRadius.circular(18),
                        onTap: () {
                          _hide();
                          widget.onPick(col);
                        },
                        child: Container(
                          width: 32,
                          height: 36,
                          alignment: Alignment.center,
                          child: Container(
                            width: 22,
                            height: 22,
                            decoration: BoxDecoration(
                              color: col,
                              shape: BoxShape.circle,
                              border: Border.all(
                                color: widget.currentColor.toARGB32() == col.toARGB32()
                                    ? (t.isDark ? Colors.white : t.accent)
                                    : Colors.black26,
                                width: widget.currentColor.toARGB32() == col.toARGB32() ? 2.4 : 1.0,
                              ),
                            ),
                          ),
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
    overlay.insert(_entry!);
  }

  @override
  void dispose() {
    _hide();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    return CompositedTransformTarget(
      link: _link,
      child: Tooltip(
        message: 'Change Tape Color',
        child: InkWell(
          borderRadius: BorderRadius.circular(18),
          onTap: _toggle,
          child: Container(
            width: 48,
            height: 48,
            alignment: Alignment.center,
            child: Container(
              width: 23,
              height: 23,
              decoration: BoxDecoration(
                color: widget.currentColor,
                shape: BoxShape.circle,
                border: Border.all(
                  color: t.isDark ? Colors.white70 : Colors.black38,
                  width: 1.8,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Contextual floating pill for Study-Recall Tape Tool (washi heights, single color dot & bulk actions).
class TapeFloatingPill extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;

  const TapeFloatingPill({
    super.key,
    required this.controller,
    required this.tokens,
  });

  static const List<Color> washiPalette = <Color>[
    Color(0xFFF4D680), // Warm cream yellow
    Color(0xFFF5B7C2), // Soft blush pink
    Color(0xFFA8E6CF), // Mint green
    Color(0xFFA8D8EA), // Sky pastel blue
    Color(0xFFD4D4D8), // Neutral soft gray
  ];

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    final muted = t.isDark ? Colors.white70 : const Color(0xFF52525B);
    const heights = [
      (16.0, 6.0, 'Thin Tape (16 pt)'),
      (26.0, 10.0, 'Medium Tape (26 pt)'),
      (40.0, 15.0, 'Wide Tape (40 pt)'),
    ];

    return _PillShell(
      tokens: t,
      height: 50,
      horizontalPadding: 12,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final item in heights)
            _PillBtn(
              tooltip: item.$3,
              active: (c.tapeHeightPt - item.$1).abs() < 3.0,
              tokens: t,
              size: 36,
              radius: 14,
              onTap: () => c.dispatch({'cmd': 'set_tape_height', 'height_pt': item.$1}),
              child: Container(
                width: 20,
                height: item.$2,
                decoration: BoxDecoration(
                  color: c.tapeColor,
                  borderRadius: BorderRadius.circular(3),
                  border: Border.all(
                    color: Colors.black.withValues(alpha: 0.25),
                    width: 0.8,
                  ),
                ),
              ),
            ),
          _pillDivider(t, height: 24, horizontalMargin: 7),
          _TapeColorDotPicker(
            currentColor: c.tapeColor,
            tokens: t,
            onPick: (col) => c.dispatch({
              'cmd': 'set_tape_color',
              'rgba': [
                (col.r * 255.0).round(),
                (col.g * 255.0).round(),
                (col.b * 255.0).round(),
                255,
              ],
            }),
          ),
          _pillDivider(t, height: 24, horizontalMargin: 7),
          _PillBtn(
            tooltip: 'Cover All Tapes on Page',
            active: false,
            tokens: t,
            size: 36,
            radius: 14,
            onTap: () => c.dispatch({'cmd': 'cover_all_tapes'}),
            child: Icon(Icons.visibility_off_outlined, size: 19, color: muted),
          ),
          _PillBtn(
            tooltip: 'Reveal All Tapes on Page',
            active: false,
            tokens: t,
            size: 36,
            radius: 14,
            onTap: () => c.dispatch({'cmd': 'reveal_all_tapes'}),
            child: Icon(Icons.visibility_outlined, size: 19, color: muted),
          ),
          _PillBtn(
            tooltip: 'Clear All Tapes on Page (Undoable)',
            active: false,
            tokens: t,
            size: 36,
            radius: 14,
            onTap: () => c.dispatch({'cmd': 'clear_all_tapes'}),
            child: Icon(Icons.delete_sweep_outlined, size: 19, color: muted),
          ),
        ],
      ),
    );
  }
}

/// Compact floating action bar shown when an object (Tape / Shape / Text / Image / Stroke)
/// is selected via Hand tap, long-press on a tape, finger tap, or Lasso.
class SelectionFloatingPill extends StatelessWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;

  const SelectionFloatingPill({
    super.key,
    required this.controller,
    required this.tokens,
  });

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final t = tokens;
    final fg = t.isDark ? Colors.white : const Color(0xFF18181B);
    final muted = t.isDark ? Colors.white70 : const Color(0xFF52525B);
    final hasTape = c.selectedTapeCount > 0;
    final allRevealed = c.selectedTapeAllRevealed;

    return _PillShell(
      tokens: t,
      height: 50,
      horizontalPadding: 12,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            hasTape ? Icons.edit_road_rounded : Icons.select_all_rounded,
            size: 18,
            color: t.accent,
          ),
          const SizedBox(width: 6),
          Text(
            hasTape ? (c.selectedTapeCount > 1 ? 'Tapes (${c.selectedTapeCount})' : 'Tape') : 'Selected',
            style: TextStyle(color: fg, fontSize: 12.5, fontWeight: FontWeight.w600),
          ),
          _pillDivider(t, height: 22, horizontalMargin: 8),
          if (hasTape) ...[
            _TapeColorDotPicker(
              currentColor: c.selectedTapeColor ?? c.tapeColor,
              tokens: t,
              onPick: (col) => c.dispatch({
                'cmd': 'recolor_selected_tapes',
                'rgba': [
                  (col.r * 255.0).round(),
                  (col.g * 255.0).round(),
                  (col.b * 255.0).round(),
                  255,
                ],
              }),
            ),
            const SizedBox(width: 6),
            InkWell(
              borderRadius: BorderRadius.circular(14),
              onTap: () => c.dispatch({'cmd': 'toggle_selected_tapes'}),
              child: Container(
                height: 32,
                padding: const EdgeInsets.symmetric(horizontal: 10),
                decoration: BoxDecoration(
                  color: t.isDark ? Colors.white10 : Colors.black.withValues(alpha: 0.05),
                  borderRadius: BorderRadius.circular(14),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      allRevealed ? Icons.visibility_off_outlined : Icons.visibility_outlined,
                      size: 16,
                      color: fg,
                    ),
                    const SizedBox(width: 5),
                    Text(
                      allRevealed ? 'Cover' : 'Reveal',
                      style: TextStyle(color: fg, fontSize: 12, fontWeight: FontWeight.w500),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(width: 6),
          ],
          InkWell(
            borderRadius: BorderRadius.circular(14),
            onTap: () => c.dispatch({'cmd': 'delete_selection'}),
            child: Container(
              height: 32,
              padding: const EdgeInsets.symmetric(horizontal: 10),
              decoration: BoxDecoration(
                color: t.accent.withValues(alpha: t.isDark ? 0.24 : 0.12),
                borderRadius: BorderRadius.circular(14),
                border: Border.all(color: t.accent.withValues(alpha: 0.7)),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(Icons.delete_outline_rounded, size: 16, color: t.accent),
                  const SizedBox(width: 4),
                  Text(
                    'Delete',
                    style: TextStyle(
                      color: t.isDark ? Colors.white : t.accent,
                      fontSize: 12,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(width: 4),
          _PillBtn(
            tooltip: 'Clear Selection',
            active: false,
            tokens: t,
            size: 32,
            radius: 12,
            onTap: c.clearSelectionAndRestoreTool,
            child: Icon(Icons.close_rounded, size: 18, color: muted),
          ),
        ],
      ),
    );
  }
}

class _EraserModeChip extends StatelessWidget {
  final String label;
  final bool active;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _EraserModeChip({
    required this.label,
    required this.active,
    required this.tokens,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    final t = tokens;
    final inactiveBg = t.isDark ? Colors.white10 : Colors.black.withValues(alpha: 0.05);
    return InkWell(
      borderRadius: BorderRadius.circular(14),
      onTap: onTap,
      child: ConstrainedBox(
        constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
        child: Center(
          child: Container(
            height: 30,
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: BoxDecoration(
              color: active ? t.accent.withValues(alpha: t.isDark ? 0.28 : 0.14) : inactiveBg,
              borderRadius: BorderRadius.circular(14),
              border: active ? Border.all(color: t.accent, width: 1.1) : null,
            ),
            alignment: Alignment.center,
            child: Text(
              label,
              style: TextStyle(
                color: active
                    ? (t.isDark ? Colors.white : t.accentText)
                    : (t.isDark ? Colors.white70 : const Color(0xFF52525B)),
                fontSize: 12,
                fontWeight: active ? FontWeight.w600 : FontWeight.w500,
              ),
            ),
          ),
        ),
      ),
    );
  }
}
