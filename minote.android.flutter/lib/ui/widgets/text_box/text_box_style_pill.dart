part of '../text_box_overlay.dart';

class _TextBoxFloatingPill extends StatelessWidget {
  final double height;
  final Color pillBg;
  final Color pillFg;
  final Color redAccent;
  final MiNoteTokens tokens;
  final EditingTextModel model;
  final bool hasSelection;
  final bool hasCard;
  final Color dispColor;
  final double dispPt;
  final bool dispBold;
  final bool dispItalic;
  final String dispFont;
  final bool showPresetMenu;
  final bool showColorMenu;
  final bool showSizeMenu;
  final bool showFontMenu;
  final bool showCardBgMenu;
  final ValueChanged<String> onToggleMenu;
  final VoidCallback onCloseMenus;
  final VoidCallback onToggleBold;
  final VoidCallback onToggleItalic;
  final VoidCallback onCycleAlign;
  final VoidCallback onToggleBullet;
  final VoidCallback onCut;
  final VoidCallback onDuplicate;
  final VoidCallback onDelete;
  final ValueChanged<String> onMoreAction;

  const _TextBoxFloatingPill({
    required this.height,
    required this.pillBg,
    required this.pillFg,
    required this.redAccent,
    required this.tokens,
    required this.model,
    required this.hasSelection,
    required this.hasCard,
    required this.dispColor,
    required this.dispPt,
    required this.dispBold,
    required this.dispItalic,
    required this.dispFont,
    required this.showPresetMenu,
    required this.showColorMenu,
    required this.showSizeMenu,
    required this.showFontMenu,
    required this.showCardBgMenu,
    required this.onToggleMenu,
    required this.onCloseMenus,
    required this.onToggleBold,
    required this.onToggleItalic,
    required this.onCycleAlign,
    required this.onToggleBullet,
    required this.onCut,
    required this.onDuplicate,
    required this.onDelete,
    required this.onMoreAction,
  });

  @override
  Widget build(BuildContext context) {
    final t = tokens;
    final e = model;
    return Container(
      height: height,
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 7),
      decoration: BoxDecoration(
        color: pillBg,
        borderRadius: BorderRadius.circular(16),
        border: Border.all(
          color: t.isDark ? const Color(0xFF3A3A42) : const Color(0xFFE4E4EA),
        ),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withValues(alpha: t.isDark ? 0.44 : 0.16),
            blurRadius: 18,
            offset: const Offset(0, 6),
          ),
        ],
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          // 1. Style Preset
          _BarIconBtn(
            tooltip: 'Text Presets',
            active: showPresetMenu,
            tokens: t,
            fg: pillFg,
            onTap: () => onToggleMenu('preset'),
            iconBuilder: (col) => Icon(Icons.auto_awesome_outlined, size: 20, color: col),
          ),
          const SizedBox(width: 4),
          // 2. Text Color circle + chevron
          Tooltip(
            message: hasSelection ? 'Selection Color' : 'Text Color',
            child: InkWell(
              borderRadius: BorderRadius.circular(18),
              onTap: () => onToggleMenu('color'),
              child: Container(
                width: 34,
                height: 36,
                alignment: Alignment.center,
                child: Container(
                  width: 26,
                  height: 26,
                  decoration: BoxDecoration(
                    color: dispColor,
                    shape: BoxShape.circle,
                    border: Border.all(
                      color: showColorMenu
                          ? redAccent
                          : (t.isDark ? Colors.white38 : Colors.black26),
                      width: showColorMenu ? 2.0 : 1.2,
                    ),
                  ),
                  child: Icon(
                    Icons.keyboard_arrow_down_rounded,
                    size: 16,
                    color: dispColor.computeLuminance() > 0.55 ? Colors.black87 : Colors.white,
                  ),
                ),
              ),
            ),
          ),
          const SizedBox(width: 5),
          // 3. Font Size pill
          _SizePillButton(
            label: '${dispPt.round()}',
            active: showSizeMenu,
            tokens: t,
            fg: pillFg,
            onTap: () => onToggleMenu('size'),
          ),
          const SizedBox(width: 5),
          // 4. Font Family (Aa)
          _BarIconBtn(
            tooltip: 'Font Family',
            active: showFontMenu,
            tokens: t,
            fg: pillFg,
            onTap: () => onToggleMenu('font'),
            iconBuilder: (col) => Text(
              'Aa',
              style: TextStyle(
                fontFamily: _resolveFontFamily(dispFont),
                color: col,
                fontSize: 15.5,
                fontWeight: FontWeight.w700,
                decoration: TextDecoration.underline,
                decorationColor: col,
              ),
            ),
          ),
          const SizedBox(width: 2),
          // 5. Bold & Italic (apply only to selection if highlighted!)
          _BarIconBtn(
            tooltip: hasSelection ? 'Bold Selection' : 'Bold',
            active: dispBold,
            tokens: t,
            fg: pillFg,
            onTap: () {
              onCloseMenus();
              onToggleBold();
            },
            iconBuilder: (col) => Text(
              'B',
              style: TextStyle(
                color: col,
                fontSize: 17,
                fontWeight: FontWeight.w800,
              ),
            ),
          ),
          const SizedBox(width: 2),
          _BarIconBtn(
            tooltip: hasSelection ? 'Italic Selection' : 'Italic',
            active: dispItalic,
            tokens: t,
            fg: pillFg,
            onTap: () {
              onCloseMenus();
              onToggleItalic();
            },
            iconBuilder: (col) => Text(
              'I',
              style: TextStyle(
                color: col,
                fontSize: 17,
                fontWeight: FontWeight.w600,
                fontStyle: FontStyle.italic,
                fontFamily: 'Georgia',
              ),
            ),
          ),
          const SizedBox(width: 2),
          // 6. Alignment
          _BarIconBtn(
            tooltip: 'Text Alignment',
            active: false,
            tokens: t,
            fg: pillFg,
            onTap: () {
              onCloseMenus();
              onCycleAlign();
            },
            iconBuilder: (col) => Icon(
              e.align == 'center'
                  ? Icons.format_align_center_rounded
                  : (e.align == 'right'
                      ? Icons.format_align_right_rounded
                      : Icons.format_align_left_rounded),
              size: 20,
              color: col,
            ),
          ),
          const SizedBox(width: 2),
          // 7. Bullet List
          _BarIconBtn(
            tooltip: 'Bullet List',
            active: e.bulletList,
            tokens: t,
            fg: pillFg,
            onTap: () {
              onCloseMenus();
              onToggleBullet();
            },
            iconBuilder: (col) => Icon(
              Icons.format_list_bulleted_rounded,
              size: 20,
              color: col,
            ),
          ),
          _pillSep(t),
          // 8. Box Background / Border
          _BarIconBtn(
            tooltip: 'Box Background',
            active: showCardBgMenu || hasCard,
            tokens: t,
            fg: pillFg,
            onTap: () => onToggleMenu('cardBg'),
            iconBuilder: (col) => Container(
              width: 24,
              height: 24,
              decoration: BoxDecoration(
                color: e.bgColor ??
                    (t.isDark ? const Color(0xFF32323A) : const Color(0xFFF3F4F6)),
                borderRadius: BorderRadius.circular(6),
                border: Border.all(
                  color: e.borderColor ?? col.withValues(alpha: 0.55),
                  width: 1.3,
                ),
              ),
              child: e.bgColor == null
                  ? Icon(
                      Icons.close_rounded,
                      size: 14,
                      color: (t.isDark ? Colors.white70 : Colors.black54),
                    )
                  : null,
            ),
          ),
          _pillSep(t),
          // 9. Cut ONLY shown when text range is selected!
          if (hasSelection) ...[
            _BarIconBtn(
              tooltip: 'Cut Selected Text',
              active: false,
              tokens: t,
              fg: pillFg,
              onTap: () {
                onCloseMenus();
                onCut();
              },
              iconBuilder: (col) => Icon(Icons.content_cut_rounded, size: 19, color: col),
            ),
            const SizedBox(width: 2),
          ],
          // 10. Duplicate, Delete, More
          _BarIconBtn(
            tooltip: 'Duplicate Text Box (Ctrl+C / Ctrl+V)',
            active: false,
            tokens: t,
            fg: pillFg,
            onTap: () {
              onCloseMenus();
              onDuplicate();
            },
            iconBuilder: (col) =>
                Icon(Icons.control_point_duplicate_outlined, size: 20, color: col),
          ),
          const SizedBox(width: 2),
          _BarIconBtn(
            tooltip: 'Delete Text Box',
            active: false,
            tokens: t,
            fg: redAccent,
            onTap: onDelete,
            iconBuilder: (_) => Icon(
              Icons.delete_outline_rounded,
              size: 21,
              color: redAccent,
            ),
          ),
          const SizedBox(width: 4),
          PopupMenuButton<String>(
            tooltip: 'More Options',
            color: pillBg,
            onSelected: onMoreAction,
            itemBuilder: (_) => [
              PopupMenuItem(
                value: 'copy_box',
                child: Text(
                  'Copy Whole Box (Ctrl+C)',
                  style: TextStyle(color: pillFg, fontSize: 13),
                ),
              ),
              PopupMenuItem(
                value: 'copy_text',
                child: Text('Copy Plain Text', style: TextStyle(color: pillFg, fontSize: 13)),
              ),
              PopupMenuItem(
                value: 'rot15',
                child: Text('Rotate +15°', style: TextStyle(color: pillFg, fontSize: 13)),
              ),
              if (e.rotationRad.abs() > 0.01)
                PopupMenuItem(
                  value: 'rot0',
                  child: Text('Reset Rotation', style: TextStyle(color: pillFg, fontSize: 13)),
                ),
              PopupMenuItem(
                value: 'done',
                child: Text('Done', style: TextStyle(color: redAccent, fontSize: 13)),
              ),
            ],
            child: Container(
              width: 30,
              height: 30,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                border: Border.all(
                  color: pillFg.withValues(alpha: 0.55),
                  width: 1.5,
                ),
              ),
              alignment: Alignment.center,
              child: Icon(Icons.more_horiz_rounded, size: 17, color: pillFg),
            ),
          ),
        ],
      ),
    );
  }
}

List<Widget> _buildTextBoxSubPopovers({
  required double pillLeft,
  required double subMenuTop,
  required double maxW,
  required Color pillBg,
  required Color pillFg,
  required Color redAccent,
  required MiNoteTokens tokens,
  required EditingTextModel model,
  required bool hasCard,
  required Color dispColor,
  required double dispPt,
  required bool dispBold,
  required String dispFont,
  required bool showColorMenu,
  required bool showSizeMenu,
  required bool showFontMenu,
  required bool showPresetMenu,
  required bool showCardBgMenu,
  required VoidCallback onCloseMenus,
  required void Function({
    Color? color,
    double? fontSizePt,
    String? fontFamily,
    bool? forceBold,
  }) onApplyStyle,
  required void Function({Color? bgColor, Color? borderColor, required bool clear}) onApplyCardStyle,
}) {
  return [
    if (showColorMenu)
      Positioned(
        left: pillLeft,
        top: subMenuTop,
        child: _SubPopover(
          bg: pillBg,
          tokens: tokens,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final col in [
                const Color(0xFF161618),
                Colors.white,
                ...kInkPalette.skip(1),
              ])
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 4),
                  child: InkWell(
                    borderRadius: BorderRadius.circular(16),
                    onTap: () {
                      onApplyStyle(color: col);
                      onCloseMenus();
                    },
                    child: Container(
                      width: 25,
                      height: 25,
                      decoration: BoxDecoration(
                        color: col,
                        shape: BoxShape.circle,
                        border: Border.all(
                          color: dispColor == col ? redAccent : Colors.grey.shade400,
                          width: dispColor == col ? 2.4 : 1.0,
                        ),
                      ),
                    ),
                  ),
                ),
            ],
          ),
        ),
      ),
    if (showSizeMenu)
      Positioned(
        left: (pillLeft + 48).clamp(10.0, math.max(10.0, maxW - 350.0)).toDouble(),
        top: subMenuTop,
        child: _SubPopover(
          bg: pillBg,
          tokens: tokens,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              _BarIconBtn(
                tooltip: 'Smaller',
                active: false,
                tokens: tokens,
                fg: pillFg,
                onTap: () => onApplyStyle(
                  fontSizePt: (dispPt - 2).clamp(8.0, 96.0),
                ),
                iconBuilder: (col) => Icon(Icons.remove_rounded, size: 18, color: col),
              ),
              for (final sz in [12.0, 14.0, 16.0, 20.0, 24.0, 32.0, 40.0])
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 2),
                  child: _PopoverChoiceBtn(
                    label: '${sz.round()}',
                    selected: (dispPt - sz).abs() < 0.5,
                    tokens: tokens,
                    fg: pillFg,
                    onTap: () {
                      onApplyStyle(fontSizePt: sz);
                      onCloseMenus();
                    },
                  ),
                ),
              _BarIconBtn(
                tooltip: 'Larger',
                active: false,
                tokens: tokens,
                fg: pillFg,
                onTap: () => onApplyStyle(
                  fontSizePt: (dispPt + 2).clamp(8.0, 96.0),
                ),
                iconBuilder: (col) => Icon(Icons.add_rounded, size: 18, color: col),
              ),
            ],
          ),
        ),
      ),
    if (showFontMenu)
      Positioned(
        left: (pillLeft + 100).clamp(10.0, math.max(10.0, maxW - 290.0)).toDouble(),
        top: subMenuTop,
        child: _SubPopover(
          bg: pillBg,
          tokens: tokens,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final entry in const [
                ('sans', 'Sans'),
                ('handwriting', 'Script'),
                ('serif', 'Serif'),
                ('mono', 'Mono'),
              ])
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 2),
                  child: _PopoverChoiceBtn(
                    label: entry.$2,
                    fontFamily: _resolveFontFamily(entry.$1),
                    selected: dispFont == entry.$1,
                    tokens: tokens,
                    fg: pillFg,
                    onTap: () {
                      onApplyStyle(fontFamily: entry.$1);
                      onCloseMenus();
                    },
                  ),
                ),
            ],
          ),
        ),
      ),
    if (showPresetMenu)
      Positioned(
        left: pillLeft,
        top: subMenuTop,
        child: _SubPopover(
          bg: pillBg,
          tokens: tokens,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final p in const [
                ('Title', 28.0, true),
                ('Heading', 20.0, true),
                ('Body', 16.0, false),
                ('Caption', 12.0, false),
              ])
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 2),
                  child: _PopoverChoiceBtn(
                    label: p.$1,
                    bold: p.$3,
                    selected: (dispPt - p.$2).abs() < 0.5 && dispBold == p.$3,
                    tokens: tokens,
                    fg: pillFg,
                    onTap: () {
                      onApplyStyle(fontSizePt: p.$2, forceBold: p.$3);
                      onCloseMenus();
                    },
                  ),
                ),
            ],
          ),
        ),
      ),
    if (showCardBgMenu)
      Positioned(
        left: (pillLeft + 240).clamp(10.0, math.max(10.0, maxW - 230.0)).toDouble(),
        top: subMenuTop,
        child: _SubPopover(
          bg: pillBg,
          tokens: tokens,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              _CardColorDot(
                color: Colors.transparent,
                border: Colors.grey.shade400,
                accent: redAccent,
                selected: !hasCard,
                isClear: true,
                onTap: () {
                  onApplyCardStyle(clear: true);
                  onCloseMenus();
                },
              ),
              for (final card in const [
                (Color(0xFFFEF3C7), Color(0xFFF59E0B)),
                (Color(0xFFFEE2E2), Color(0xFFEF4444)),
                (Color(0xFFDBEAFE), Color(0xFF60A5FA)),
                (Color(0xFFF3F4F6), Color(0xFF9CA3AF)),
              ])
                _CardColorDot(
                  color: card.$1,
                  border: card.$2,
                  accent: redAccent,
                  selected: model.bgColor == card.$1,
                  isClear: false,
                  onTap: () {
                    onApplyCardStyle(bgColor: card.$1, borderColor: card.$2, clear: false);
                    onCloseMenus();
                  },
                ),
            ],
          ),
        ),
      ),
  ];
}

Widget _pillSep(MiNoteTokens t) => Container(
      width: 1,
      height: 24,
      margin: const EdgeInsets.symmetric(horizontal: 7),
      color: t.isDark ? const Color(0xFF3E3E46) : const Color(0xFFE5E7EB),
    );

class _SideResizeHandle extends StatelessWidget {
  final Color accent;
  final ValueChanged<double> onDragDelta;
  final VoidCallback onDragEnd;

  const _SideResizeHandle({
    required this.accent,
    required this.onDragDelta,
    required this.onDragEnd,
  });

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: SystemMouseCursors.resizeLeftRight,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onHorizontalDragUpdate: (d) => onDragDelta(d.delta.dx),
        onHorizontalDragEnd: (_) => onDragEnd(),
        child: Center(
          child: Container(
            width: 12.5,
            height: 12.5,
            decoration: BoxDecoration(
              color: accent,
              shape: BoxShape.circle,
              border: Border.all(color: Colors.white, width: 2.0),
              boxShadow: const [
                BoxShadow(color: Colors.black26, blurRadius: 3),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _BarIconBtn extends StatefulWidget {
  final String tooltip;
  final bool active;
  final MiNoteTokens tokens;
  final Color fg;
  final VoidCallback onTap;
  final Widget Function(Color effectiveFg) iconBuilder;

  const _BarIconBtn({
    required this.tooltip,
    required this.active,
    required this.tokens,
    required this.fg,
    required this.onTap,
    required this.iconBuilder,
  });

  @override
  State<_BarIconBtn> createState() => _BarIconBtnState();
}

class _BarIconBtnState extends State<_BarIconBtn> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final lightRed = t.isDark ? t.accent.withValues(alpha: 0.24) : t.accent.withValues(alpha: 0.14);
    final bg = widget.active ? t.accent : (_hovered ? lightRed : Colors.transparent);
    final effFg = widget.active ? Colors.white : (_hovered ? t.accent : widget.fg);

    return Tooltip(
      message: widget.tooltip,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 130),
            width: 36,
            height: 36,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: bg,
              borderRadius: BorderRadius.circular(9),
            ),
            child: widget.iconBuilder(effFg),
          ),
        ),
      ),
    );
  }
}

class _SizePillButton extends StatefulWidget {
  final String label;
  final bool active;
  final MiNoteTokens tokens;
  final Color fg;
  final VoidCallback onTap;

  const _SizePillButton({
    required this.label,
    required this.active,
    required this.tokens,
    required this.fg,
    required this.onTap,
  });

  @override
  State<_SizePillButton> createState() => _SizePillButtonState();
}

class _SizePillButtonState extends State<_SizePillButton> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final lightRed = t.isDark ? t.accent.withValues(alpha: 0.24) : t.accent.withValues(alpha: 0.15);
    final bg = widget.active
        ? t.accent
        : (_hovered
            ? lightRed
            : (t.isDark ? const Color(0xFF32323A) : const Color(0xFFF3F4F6)));
    final fg = widget.active ? Colors.white : (_hovered ? t.accent : widget.fg);
    return Tooltip(
      message: 'Font Size',
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 130),
            constraints: const BoxConstraints(minWidth: 42, minHeight: 34),
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
            decoration: BoxDecoration(
              color: bg,
              borderRadius: BorderRadius.circular(9),
            ),
            alignment: Alignment.center,
            child: Text(
              widget.label,
              style: TextStyle(
                color: fg,
                fontSize: 14,
                fontWeight: FontWeight.w700,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _PopoverChoiceBtn extends StatefulWidget {
  final String label;
  final String? fontFamily;
  final bool bold;
  final bool selected;
  final MiNoteTokens tokens;
  final Color fg;
  final VoidCallback onTap;

  const _PopoverChoiceBtn({
    required this.label,
    this.fontFamily,
    this.bold = true,
    required this.selected,
    required this.tokens,
    required this.fg,
    required this.onTap,
  });

  @override
  State<_PopoverChoiceBtn> createState() => _PopoverChoiceBtnState();
}

class _PopoverChoiceBtnState extends State<_PopoverChoiceBtn> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final lightRed = t.isDark ? t.accent.withValues(alpha: 0.24) : t.accent.withValues(alpha: 0.14);
    final bg = widget.selected ? t.accent : (_hovered ? lightRed : Colors.transparent);
    final fg = widget.selected ? Colors.white : (_hovered ? t.accent : widget.fg);
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 120),
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(8),
          ),
          child: Text(
            widget.label,
            style: TextStyle(
              fontFamily: widget.fontFamily,
              color: fg,
              fontSize: 13,
              fontWeight: widget.bold ? FontWeight.w700 : FontWeight.w500,
            ),
          ),
        ),
      ),
    );
  }
}

class _SubPopover extends StatelessWidget {
  final Color bg;
  final MiNoteTokens tokens;
  final Widget child;

  const _SubPopover({
    required this.bg,
    required this.tokens,
    required this.child,
  });

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(
          color: tokens.isDark ? const Color(0xFF3A3A42) : const Color(0xFFE4E4EA),
        ),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withValues(alpha: tokens.isDark ? 0.42 : 0.15),
            blurRadius: 14,
            offset: const Offset(0, 4),
          ),
        ],
      ),
      child: child,
    );
  }
}

class _CardColorDot extends StatelessWidget {
  final Color color;
  final Color border;
  final Color accent;
  final bool selected;
  final bool isClear;
  final VoidCallback onTap;

  const _CardColorDot({
    required this.color,
    required this.border,
    required this.accent,
    required this.selected,
    required this.isClear,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4),
      child: InkWell(
        borderRadius: BorderRadius.circular(8),
        onTap: onTap,
        child: Container(
          width: 25,
          height: 25,
          decoration: BoxDecoration(
            color: color,
            borderRadius: BorderRadius.circular(7),
            border: Border.all(
              color: selected ? accent : border,
              width: selected ? 2.2 : 1.0,
            ),
          ),
          child: isClear ? Icon(Icons.close_rounded, size: 14, color: border) : null,
        ),
      ),
    );
  }
}
