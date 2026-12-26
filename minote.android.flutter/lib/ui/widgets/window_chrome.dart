import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';
import 'lucide_icons.dart';

Duration miMotionDuration(BuildContext context, int milliseconds) =>
    MediaQuery.disableAnimationsOf(context)
        ? Duration.zero
        : Duration(milliseconds: milliseconds);

class MiAccessibleTap extends StatefulWidget {
  final String label;
  final bool enabled;
  final bool selected;
  final bool? toggled;
  final VoidCallback? onTap;
  final Color focusColor;
  final BorderRadius borderRadius;
  final Widget Function(BuildContext context, bool hovered, bool focused) builder;

  const MiAccessibleTap({
    super.key,
    required this.label,
    required this.focusColor,
    required this.builder,
    this.enabled = true,
    this.selected = false,
    this.toggled,
    this.onTap,
    this.borderRadius = const BorderRadius.all(Radius.circular(8)),
  });

  @override
  State<MiAccessibleTap> createState() => _MiAccessibleTapState();
}

class _MiAccessibleTapState extends State<MiAccessibleTap> {
  bool _hovered = false;
  bool _focused = false;

  @override
  Widget build(BuildContext context) {
    final child = widget.builder(context, _hovered, _focused);
    return Semantics(
      button: true,
      enabled: widget.enabled,
      selected: widget.selected,
      toggled: widget.toggled,
      label: widget.label,
      child: FocusableActionDetector(
        enabled: widget.enabled,
        mouseCursor: widget.enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
        onShowHoverHighlight: (v) {
          if (_hovered != v) setState(() => _hovered = v);
        },
        onShowFocusHighlight: (v) {
          if (_focused != v) setState(() => _focused = v);
        },
        shortcuts: const <ShortcutActivator, Intent>{
          SingleActivator(LogicalKeyboardKey.enter): ActivateIntent(),
          SingleActivator(LogicalKeyboardKey.space): ActivateIntent(),
        },
        actions: <Type, Action<Intent>>{
          ActivateIntent: CallbackAction<ActivateIntent>(
            onInvoke: (_) {
              if (widget.enabled) widget.onTap?.call();
              return null;
            },
          ),
        },
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: widget.enabled ? widget.onTap : null,
          child: _focused
              ? DecoratedBox(
                  position: DecorationPosition.foreground,
                  decoration: BoxDecoration(
                    borderRadius: widget.borderRadius,
                    border: Border.all(color: widget.focusColor, width: 1.8),
                  ),
                  child: child,
                )
              : child,
        ),
      ),
    );
  }
}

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
    final dur = miMotionDuration(context, 220);
    return Tooltip(
      message: isDark ? 'Switch to Light Mode' : 'Switch to Dark Mode',
      child: MiAccessibleTap(
        label: isDark ? 'Dark mode enabled, switch to Light mode' : 'Light mode enabled, switch to Dark mode',
        toggled: isDark,
        focusColor: tokens.accent,
        borderRadius: BorderRadius.circular(16),
        onTap: onToggle,
        builder: (ctx, _, _) => AnimatedContainer(
          duration: dur,
          curve: Curves.easeOutCubic,
          width: 64,
          height: 32,
          padding: const EdgeInsets.all(3),
          decoration: BoxDecoration(
            color: tokens.surface,
            borderRadius: BorderRadius.circular(16),
            border: Border.all(color: tokens.border),
          ),
          child: Stack(
            children: [
              AnimatedAlign(
                duration: dur,
                curve: Curves.easeOutCubic,
                alignment: isDark ? Alignment.centerRight : Alignment.centerLeft,
                child: Container(
                  width: 26,
                  height: 24,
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

class AnimatedIconBtn extends StatelessWidget {
  final IconData? icon;
  final MiIcon? lucideIcon;
  final String? tooltip;
  final bool active;
  final bool enabled;
  final MiNoteTokens tokens;
  final VoidCallback? onTap;
  final double size;
  final double iconSize;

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
    this.iconSize = 17,
  }) : assert(icon != null || lucideIcon != null);

  @override
  Widget build(BuildContext context) {
    final t = tokens;
    final lightRedHover = t.isDark
        ? t.accent.withValues(alpha: 0.22)
        : t.accent.withValues(alpha: 0.14);
    final hitSize = size < 32 ? 32.0 : size;

    final child = MiAccessibleTap(
      label: tooltip ?? 'Button',
      enabled: enabled,
      selected: active,
      focusColor: t.accent,
      borderRadius: BorderRadius.circular(8),
      onTap: onTap,
      builder: (ctx, hovered, _) {
        final bg = active
            ? t.accent
            : (hovered && enabled ? lightRedHover : Colors.transparent);
        final fg = !enabled
            ? t.textSecondary.withValues(alpha: 0.45)
            : (active ? Colors.white : (hovered ? t.accent : t.textPrimary));
        return AnimatedContainer(
          duration: miMotionDuration(ctx, 140),
          curve: Curves.easeOutCubic,
          width: hitSize,
          height: hitSize,
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(8),
            border: active ? Border.all(color: t.accent) : null,
          ),
          alignment: Alignment.center,
          child: lucideIcon != null
              ? LucideIcon(lucideIcon!, size: iconSize, color: fg)
              : Icon(icon, size: iconSize, color: fg),
        );
      },
    );

    if (tooltip != null) {
      return Tooltip(message: tooltip!, child: child);
    }
    return child;
  }
}

class MiNoteBrowserTabStrip extends StatelessWidget {
  final MiNoteTokens tokens;
  final List<TabModel> tabs;
  final bool homeActive;
  final VoidCallback onHomeTap;
  final ValueChanged<String> onSwitchTab;
  final ValueChanged<String> onCloseTab;
  final VoidCallback onNewTab;
  final void Function(String id, String title)? onRenameTab;

  const MiNoteBrowserTabStrip({
    super.key,
    required this.tokens,
    required this.tabs,
    required this.homeActive,
    required this.onHomeTap,
    required this.onSwitchTab,
    required this.onCloseTab,
    required this.onNewTab,
    this.onRenameTab,
  });

  void _showCompactTabsSheet(BuildContext context) {
    final t = tokens;
    showModalBottomSheet<void>(
      context: context,
      backgroundColor: t.surface,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(20)),
      ),
      builder: (sheetCtx) => SafeArea(
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 10),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 6),
                child: Row(
                  children: [
                    Text(
                      'Open Tabs (${tabs.length})',
                      style: TextStyle(
                        color: t.textPrimary,
                        fontSize: 16,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                    const Spacer(),
                    TextButton.icon(
                      onPressed: () {
                        Navigator.of(sheetCtx).pop();
                        onNewTab();
                      },
                      icon: Icon(Icons.add_rounded, size: 18, color: t.accent),
                      label: Text('New', style: TextStyle(color: t.accent)),
                    ),
                  ],
                ),
              ),
              Divider(color: t.border, height: 1),
              Flexible(
                child: ListView.builder(
                  shrinkWrap: true,
                  itemCount: tabs.length,
                  itemBuilder: (_, idx) {
                    final tab = tabs[idx];
                    final active = !homeActive && tab.active;
                    return ListTile(
                      leading: Icon(
                        tab.isPdf ? Icons.picture_as_pdf_rounded : Icons.book_outlined,
                        size: 20,
                        color: active ? t.accent : t.textSecondary,
                      ),
                      title: Text(
                        tab.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          color: active ? t.accent : t.textPrimary,
                          fontWeight: active ? FontWeight.w700 : FontWeight.w500,
                        ),
                      ),
                      trailing: IconButton(
                        icon: Icon(Icons.close_rounded, size: 19, color: t.textSecondary),
                        onPressed: () {
                          Navigator.of(sheetCtx).pop();
                          onCloseTab(tab.id);
                        },
                      ),
                      onTap: () {
                        Navigator.of(sheetCtx).pop();
                        onSwitchTab(tab.id);
                      },
                    );
                  },
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final t = tokens;
    final stripBg = t.isDark ? const Color(0xFF0A0A0D) : t.sidebar;
    final isPhone = MediaQuery.sizeOf(context).width < 600;

    if (isPhone) {
      TabModel? activeTab;
      for (final tab in tabs) {
        if (tab.active) {
          activeTab = tab;
          break;
        }
      }
      activeTab ??= tabs.isNotEmpty ? tabs.first : null;
      return Container(
        height: 46,
        padding: const EdgeInsets.symmetric(horizontal: 8),
        decoration: BoxDecoration(
          color: stripBg,
          border: Border(bottom: BorderSide(color: t.border)),
        ),
        child: Row(
          children: [
            AnimatedIconBtn(
              icon: Icons.home_outlined,
              tokens: t,
              size: 38,
              active: homeActive,
              tooltip: 'Library Home',
              onTap: onHomeTap,
            ),
            const SizedBox(width: 6),
            Expanded(
              child: InkWell(
                borderRadius: BorderRadius.circular(10),
                onTap: () => _showCompactTabsSheet(context),
                child: Container(
                  height: 34,
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  decoration: BoxDecoration(
                    color: t.surface,
                    borderRadius: BorderRadius.circular(10),
                    border: Border.all(color: t.border),
                  ),
                  child: Row(
                    children: [
                      Expanded(
                        child: Text(
                          homeActive
                              ? '${tabs.length} open ${tabs.length == 1 ? "tab" : "tabs"}'
                              : (activeTab?.title ?? 'Tabs'),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: t.textPrimary,
                            fontSize: 13,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                      const SizedBox(width: 6),
                      Container(
                        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                        decoration: BoxDecoration(
                          color: t.selection,
                          borderRadius: BorderRadius.circular(6),
                        ),
                        child: Text(
                          '${tabs.length}',
                          style: TextStyle(
                            color: t.accent,
                            fontSize: 11,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
            const SizedBox(width: 4),
            AnimatedIconBtn(
              icon: Icons.add_rounded,
              tokens: t,
              size: 38,
              tooltip: 'New Notebook',
              onTap: onNewTab,
            ),
          ],
        ),
      );
    }

    return Container(
      height: 42,
      decoration: BoxDecoration(
        color: stripBg,
        border: Border(bottom: BorderSide(color: t.border)),
      ),
      child: Row(
        children: [
          if (!homeActive) ...[
            const SizedBox(width: 10),
            MiNoteBrandMark(size: 24, tokens: t),
            const SizedBox(width: 8),
          ] else
            const SizedBox(width: 6),
          Tooltip(
            message: 'Library Home',
            child: MiAccessibleTap(
              label: 'Library Home',
              selected: homeActive,
              focusColor: t.accent,
              borderRadius: const BorderRadius.vertical(top: Radius.circular(10)),
              onTap: onHomeTap,
              builder: (ctx, hovered, _) => AnimatedContainer(
                duration: miMotionDuration(ctx, 160),
                curve: Curves.easeOutCubic,
                width: 44,
                height: 36,
                margin: const EdgeInsets.only(top: 6),
                decoration: BoxDecoration(
                  color: homeActive
                      ? t.surface
                      : (hovered ? t.hover.withValues(alpha: 0.6) : Colors.transparent),
                  borderRadius: const BorderRadius.vertical(top: Radius.circular(10)),
                  border: homeActive
                      ? Border(
                          top: BorderSide(color: t.border),
                          left: BorderSide(color: t.border),
                          right: BorderSide(color: t.border),
                        )
                      : null,
                ),
                alignment: Alignment.center,
                child: Icon(
                  Icons.home_outlined,
                  size: 20,
                  color: homeActive ? t.textPrimary : t.textSecondary,
                ),
              ),
            ),
          ),
          Expanded(
            child: Stack(
              alignment: Alignment.bottomLeft,
              children: [
                Row(
                  crossAxisAlignment: CrossAxisAlignment.end,
                  children: [
                    Flexible(
                      child: SingleChildScrollView(
                        scrollDirection: Axis.horizontal,
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.end,
                          children: [
                            for (final tab in tabs)
                              _BrowserTabTile(
                                tab: tab,
                                active: !homeActive && tab.active,
                                tokens: t,
                                onTap: () => onSwitchTab(tab.id),
                                onClose: () => onCloseTab(tab.id),
                                onRename: onRenameTab == null
                                    ? null
                                    : (title) => onRenameTab!(tab.id, title),
                              ),
                          ],
                        ),
                      ),
                    ),
                    Padding(
                      padding: const EdgeInsets.only(left: 4, bottom: 5),
                      child: AnimatedIconBtn(
                        icon: Icons.add_rounded,
                        tokens: t,
                        size: 30,
                        tooltip: 'New Notebook Tab',
                        onTap: onNewTab,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(width: 8),
        ],
      ),
    );
  }
}

class _BrowserTabTile extends StatefulWidget {
  final TabModel tab;
  final bool active;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  final VoidCallback onClose;
  final ValueChanged<String>? onRename;
  const _BrowserTabTile({
    required this.tab,
    required this.active,
    required this.tokens,
    required this.onTap,
    required this.onClose,
    this.onRename,
  });

  @override
  State<_BrowserTabTile> createState() => _BrowserTabTileState();
}

class _BrowserTabTileState extends State<_BrowserTabTile> {
  bool _hovered = false;
  bool _editing = false;
  late final TextEditingController _ctrl =
      TextEditingController(text: widget.tab.title);
  late final FocusNode _focusNode = FocusNode(
    onKeyEvent: (node, ev) {
      if (ev is KeyDownEvent && ev.logicalKey == LogicalKeyboardKey.escape) {
        _cancelRename();
        return KeyEventResult.handled;
      }
      return KeyEventResult.ignored;
    },
  )..addListener(_handleFocusChange);

  @override
  void didUpdateWidget(covariant _BrowserTabTile oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!_editing && oldWidget.tab.title != widget.tab.title) {
      _ctrl.text = widget.tab.title;
    }
  }

  @override
  void dispose() {
    _focusNode.removeListener(_handleFocusChange);
    _focusNode.dispose();
    _ctrl.dispose();
    super.dispose();
  }

  void _handleFocusChange() {
    if (!_focusNode.hasFocus && _editing) {
      _commitRename();
    }
  }

  void _startInlineRename() {
    if (widget.onRename == null) return;
    _ctrl.text = widget.tab.title;
    _ctrl.selection = TextSelection(
      baseOffset: 0,
      extentOffset: _ctrl.text.length,
    );
    setState(() => _editing = true);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _focusNode.requestFocus();
    });
  }

  void _commitRename() {
    if (!_editing) return;
    final next = _ctrl.text.trim();
    setState(() => _editing = false);
    if (next.isNotEmpty && next != widget.tab.title) {
      widget.onRename?.call(next);
    }
  }

  void _cancelRename() {
    if (!_editing) return;
    _ctrl.text = widget.tab.title;
    setState(() => _editing = false);
  }

  Future<void> _showTabMenu(BuildContext context, Offset globalPos) async {
    final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
    final t = widget.tokens;
    final position = RelativeRect.fromRect(
      Rect.fromLTWH(globalPos.dx, globalPos.dy, 1, 1),
      Offset.zero & overlay.size,
    );

    final picked = await showMenu<String>(
      context: context,
      position: position,
      color: t.surface,
      elevation: 10,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
        side: BorderSide(color: t.border),
      ),
      items: [
        PopupMenuItem<String>(
          enabled: false,
          height: 36,
          child: SizedBox(
            width: 240,
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    'Last edit',
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(color: t.textPrimary, fontSize: 13),
                  ),
                ),
                const SizedBox(width: 12),
                Text(
                  widget.tab.lastEdit,
                  style: TextStyle(color: t.textSecondary, fontSize: 12.5),
                ),
              ],
            ),
          ),
        ),
        PopupMenuItem<String>(
          enabled: false,
          height: 36,
          child: SizedBox(
            width: 240,
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    'Saved for offline',
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(color: t.textPrimary, fontSize: 13),
                  ),
                ),
                const SizedBox(width: 12),
                const Text(
                  'Ready',
                  style: TextStyle(
                    color: Color(0xFF22C55E),
                    fontSize: 12.5,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ],
            ),
          ),
        ),
        const PopupMenuDivider(height: 8),
        PopupMenuItem<String>(
          value: 'rename',
          height: 38,
          child: Row(
            children: [
              Icon(Icons.edit_outlined, size: 18, color: t.textPrimary),
              const SizedBox(width: 10),
              Text(
                'Rename',
                style: TextStyle(
                  color: t.textPrimary,
                  fontSize: 13.5,
                  fontWeight: FontWeight.w500,
                ),
              ),
            ],
          ),
        ),
      ],
    );

    if (picked == 'rename' && mounted) {
      _startInlineRename();
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final active = widget.active;
    final bg = active
        ? t.surface
        : (_hovered ? t.hover.withValues(alpha: 0.7) : Colors.transparent);
    final fg = active ? t.textPrimary : t.textSecondary;

    return Semantics(
      selected: active,
      label: widget.tab.title,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          onTap: _editing ? null : widget.onTap,
          onSecondaryTapDown: (d) => _showTabMenu(context, d.globalPosition),
          child: AnimatedContainer(
            duration: miMotionDuration(context, 150),
          curve: Curves.easeOutCubic,
          constraints: const BoxConstraints(minWidth: 175, maxWidth: 245),
          height: 36,
          margin: const EdgeInsets.only(top: 6),
          padding: const EdgeInsets.symmetric(horizontal: 12),
          decoration: BoxDecoration(
            color: bg,
            borderRadius: active
                ? const BorderRadius.vertical(top: Radius.circular(10))
                : BorderRadius.circular(8),
            border: active
                ? Border(
                    top: BorderSide(color: t.border),
                    left: BorderSide(color: t.border),
                    right: BorderSide(color: t.border),
                  )
                : Border(
                    right: BorderSide(color: t.border.withValues(alpha: 0.55)),
                  ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(
                widget.tab.isPdf ? Icons.picture_as_pdf_outlined : Icons.note_outlined,
                size: 16,
                color: active ? t.accent : fg,
              ),
              const SizedBox(width: 8),
              Flexible(
                child: _editing
                    ? TextField(
                        controller: _ctrl,
                        focusNode: _focusNode,
                        autofocus: true,
                        style: TextStyle(
                          color: t.textPrimary,
                          fontSize: 12.5,
                          fontWeight: FontWeight.w600,
                        ),
                        decoration: const InputDecoration(
                          isDense: true,
                          border: InputBorder.none,
                          contentPadding: EdgeInsets.symmetric(vertical: 4),
                        ),
                        onSubmitted: (_) => _commitRename(),
                      )
                    : GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onDoubleTap: (active && widget.onRename != null)
                            ? _startInlineRename
                            : null,
                        child: Text(
                          widget.tab.title,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: fg,
                            fontSize: 12.5,
                            fontWeight: active ? FontWeight.w600 : FontWeight.w500,
                          ),
                        ),
                      ),
              ),
              const SizedBox(width: 8),
              if (active && !_editing)
                Builder(
                  builder: (btnCtx) => GestureDetector(
                    onTap: () {
                      final box = btnCtx.findRenderObject() as RenderBox;
                      final pos = box.localToGlobal(Offset(0, box.size.height + 4));
                      _showTabMenu(context, pos);
                    },
                    child: Padding(
                      padding: const EdgeInsets.only(right: 4),
                      child: Icon(
                        Icons.keyboard_arrow_down_rounded,
                        size: 17,
                        color: fg,
                      ),
                    ),
                  ),
                ),
              Semantics(
                button: true,
                label: 'Close tab ${widget.tab.title}',
                child: GestureDetector(
                  onTap: widget.onClose,
                  child: Padding(
                    padding: const EdgeInsets.all(4),
                    child: Icon(Icons.close_rounded, size: 15, color: fg),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
      ),
    );
  }
}
