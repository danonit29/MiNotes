import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';

part 'text_box/rich_span_controller.dart';
part 'text_box/text_box_style_pill.dart';

/// Interactive inline Text Box (red accent border + left/right midpoint handles + top grab bar)
/// with a large contextual floating style & action pill positioned directly above the box.
class TextBoxOverlay extends StatefulWidget {
  final MiNoteController controller;
  final MiNoteTokens tokens;
  final Size viewportSize;

  const TextBoxOverlay({
    super.key,
    required this.controller,
    required this.tokens,
    required this.viewportSize,
  });

  @override
  State<TextBoxOverlay> createState() => _TextBoxOverlayState();
}

class _TextBoxOverlayState extends State<TextBoxOverlay> {
  final _RichSpanTextController _textCtrl = _RichSpanTextController();
  final FocusNode _focusNode = FocusNode();
  final ValueNotifier<Offset> _dragOffset = ValueNotifier<Offset>(Offset.zero);
  final ValueNotifier<List<double>?> _liveBoxOverride = ValueNotifier<List<double>?>(null);
  String? _syncedId;
  String _prevText = '';
  TextSelection _lastValidSelection = const TextSelection.collapsed(offset: 0);
  bool _hasSelection = false;
  bool _showColorMenu = false;
  bool _showSizeMenu = false;
  bool _showCardBgMenu = false;
  bool _showPresetMenu = false;
  bool _showFontMenu = false;

  @override
  void initState() {
    super.initState();
    _textCtrl.addListener(_handleSelectionChange);
  }

  @override
  void dispose() {
    _textCtrl.removeListener(_handleSelectionChange);
    _textCtrl.dispose();
    _focusNode.dispose();
    _dragOffset.dispose();
    _liveBoxOverride.dispose();
    super.dispose();
  }

  void _handleSelectionChange() {
    final sel = _textCtrl.selection;
    if (sel.isValid) {
      _lastValidSelection = sel;
    }
    final nextHas = sel.isValid && !sel.isCollapsed && sel.start < sel.end;
    if (nextHas != _hasSelection && mounted) {
      setState(() => _hasSelection = nextHas);
    }
  }

  KeyEventResult _handleBoxKeyEvent(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    final keys = HardwareKeyboard.instance.logicalKeysPressed;
    final ctrl = keys.contains(LogicalKeyboardKey.controlLeft) ||
        keys.contains(LogicalKeyboardKey.controlRight);
    if (!ctrl) return KeyEventResult.ignored;

    final c = widget.controller;
    final sel = _textCtrl.selection;
    final collapsed = !sel.isValid || sel.isCollapsed;
    if (event.logicalKey == LogicalKeyboardKey.keyC && collapsed) {
      c.copyActiveTextBox();
      return KeyEventResult.handled;
    }
    if (event.logicalKey == LogicalKeyboardKey.keyV &&
        collapsed &&
        c.copiedTextBox != null &&
        _textCtrl.text == c.copiedTextBox!.text) {
      c.pasteTextBox();
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  void _closeSubMenus() {
    if (_showColorMenu || _showSizeMenu || _showCardBgMenu || _showPresetMenu || _showFontMenu) {
      setState(() {
        _showColorMenu = false;
        _showSizeMenu = false;
        _showCardBgMenu = false;
        _showPresetMenu = false;
        _showFontMenu = false;
      });
    }
  }

  void _toggleSubMenu(String key) {
    setState(() {
      final wasOpen = switch (key) {
        'preset' => _showPresetMenu,
        'color' => _showColorMenu,
        'size' => _showSizeMenu,
        'font' => _showFontMenu,
        'cardBg' => _showCardBgMenu,
        _ => false,
      };
      _showColorMenu = false;
      _showSizeMenu = false;
      _showCardBgMenu = false;
      _showPresetMenu = false;
      _showFontMenu = false;
      if (!wasOpen) {
        switch (key) {
          case 'preset':
            _showPresetMenu = true;
          case 'color':
            _showColorMenu = true;
          case 'size':
            _showSizeMenu = true;
          case 'font':
            _showFontMenu = true;
          case 'cardBg':
            _showCardBgMenu = true;
        }
      }
    });
  }

  double _measureBoxHeight(EditingTextModel e, double sw, double scale) =>
      _measureRichBoxHeight(context, _textCtrl, e, sw, scale);

  void _syncHeightToModel(EditingTextModel e, double boxH, double scale) {
    final nextY1 = e.rectPt[1] + boxH / scale.clamp(0.25, 10.0);
    final updated = e.copyWith(
      rectPt: [e.rectPt[0], e.rectPt[1], e.rectPt[2], nextY1],
      screenRect: [e.screenRect[0], e.screenRect[1], e.screenRect[2], boxH, scale],
    );
    widget.controller.updateEditingTextLocal(updated, syncBounds: true);
  }

  void _commitDragMove() {
    final delta = _dragOffset.value;
    _dragOffset.value = Offset.zero;
    if (delta == Offset.zero) return;
    final latest = widget.controller.editingText;
    if (latest == null) return;
    final scale = latest.screenRect[4].clamp(0.25, 10.0);
    final dxPt = delta.dx / scale;
    final dyPt = delta.dy / scale;
    final nextRect = [
      latest.rectPt[0] + dxPt,
      latest.rectPt[1] + dyPt,
      latest.rectPt[2] + dxPt,
      latest.rectPt[3] + dyPt,
    ];
    final nextScreen = [
      latest.screenRect[0] + delta.dx,
      latest.screenRect[1] + delta.dy,
      latest.screenRect[2],
      latest.screenRect[3],
      latest.screenRect[4],
    ];
    widget.controller.updateEditingTextLocal(
      latest.copyWith(rectPt: nextRect, screenRect: nextScreen),
      syncBounds: true,
    );
  }

  void _applyResizeEdge(bool isLeft, double dxScreen) {
    final sw = Stopwatch()..start();
    final latest = widget.controller.editingText;
    if (latest == null) return;
    final scale = latest.screenRect[4].clamp(0.25, 10.0);
    final dxPt = dxScreen / scale;
    const minW = 72.0;
    var x0 = latest.rectPt[0];
    var x1 = latest.rectPt[2];
    if (isLeft) {
      x0 = (x0 + dxPt).clamp(-2000.0, x1 - minW);
    } else {
      x1 = (x1 + dxPt).clamp(x0 + minW, 4000.0);
    }
    final newW = (x1 - x0) * scale;
    final newSx =
        isLeft ? latest.screenRect[0] + (x0 - latest.rectPt[0]) * scale : latest.screenRect[0];
    final updated = latest.copyWith(
      rectPt: [x0, latest.rectPt[1], x1, latest.rectPt[3]],
      screenRect: [newSx, latest.screenRect[1], newW, latest.screenRect[3], scale],
    );
    final newH = _measureBoxHeight(updated, newW, scale);
    widget.controller.updateEditingTextLocal(
      updated.copyWith(
        rectPt: [x0, latest.rectPt[1], x1, latest.rectPt[1] + newH / scale],
        screenRect: [newSx, latest.screenRect[1], newW, newH, scale],
      ),
      notify: false,
    );
    _liveBoxOverride.value = [newSx, latest.screenRect[1], newW, newH];
    widget.controller.metrics.recordDragSlip(sw.elapsedMicroseconds / 1000.0);
  }

  void _applyStylePatch({
    Color? color,
    double? fontSizePt,
    bool toggleBold = false,
    bool toggleItalic = false,
    String? fontFamily,
    bool? forceBold,
  }) {
    final e = widget.controller.editingText;
    if (e == null) return;
    final sw = e.screenRect[2].clamp(72.0, 2400.0);
    final scale = e.screenRect[4].clamp(0.25, 10.0);
    final sel = _textCtrl.selection.isValid ? _textCtrl.selection : _lastValidSelection;
    final (next, keepSel) = _computeStylePatch(
      e: e,
      textLength: _textCtrl.text.length,
      sel: sel,
      color: color,
      fontSizePt: fontSizePt,
      toggleBold: toggleBold,
      toggleItalic: toggleItalic,
      fontFamily: fontFamily,
      forceBold: forceBold,
    );
    _textCtrl.model = next;
    if (keepSel != null) {
      // Force TextEditingController notification to repaint updated rich spans while keeping selection
      _textCtrl.value = _textCtrl.value.copyWith(selection: keepSel);
    }
    final h = _measureBoxHeight(next, sw, scale);
    _syncHeightToModel(next, h, scale);
    if (keepSel != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _focusNode.requestFocus();
      });
    }
  }

  Future<void> _cutSelectedRange() async {
    final e = widget.controller.editingText;
    if (e == null) return;
    final sel = _textCtrl.selection;
    final raw = _textCtrl.text;
    if (!sel.isValid || sel.isCollapsed || sel.start < 0 || sel.end > raw.length) return;
    final a = sel.start;
    final b = sel.end;
    await Clipboard.setData(ClipboardData(text: raw.substring(a, b)));
    final nextText = raw.replaceRange(a, b, '');
    final nextSpans = _shiftSpansOnTextEdit(raw, nextText, e.spans);
    _prevText = nextText;
    final next = e.copyWith(text: nextText, spans: nextSpans);
    _textCtrl
      ..model = next
      ..value = TextEditingValue(
        text: nextText,
        selection: TextSelection.collapsed(offset: a),
      );
    final sw = e.screenRect[2].clamp(72.0, 2400.0);
    final scale = e.screenRect[4].clamp(0.25, 10.0);
    final h = _measureBoxHeight(next, sw, scale);
    _syncHeightToModel(next, h, scale);
    _focusNode.requestFocus();
  }

  void _toggleBulletList(EditingTextModel e) {
    final (next, nextText) = _computeBulletToggle(_textCtrl.text, e);
    _prevText = nextText;
    _textCtrl
      ..model = next
      ..value = TextEditingValue(
        text: nextText,
        selection: TextSelection.collapsed(offset: nextText.length),
      );
    final sw = e.screenRect[2].clamp(72.0, 2400.0);
    final scale = e.screenRect[4].clamp(0.25, 10.0);
    final h = _measureBoxHeight(next, sw, scale);
    _syncHeightToModel(next, h, scale);
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    return ListenableBuilder(
      listenable: c.textEditorNotifier,
      builder: (context, _) {
        final e = c.editingText;
        if (e == null) {
          _syncedId = null;
          _dragOffset.value = Offset.zero;
          _liveBoxOverride.value = null;
          return const SizedBox.shrink();
        }
        final scale = e.screenRect[4].clamp(0.25, 10.0);
        _textCtrl
          ..model = e
          ..scale = scale;

        if (_syncedId != e.id) {
          _syncedId = e.id;
          _prevText = e.text;
          _dragOffset.value = Offset.zero;
          _liveBoxOverride.value = null;
          _textCtrl.value = TextEditingValue(
            text: e.text,
            selection: TextSelection.collapsed(offset: e.text.length),
          );
          _hasSelection = false;
          _showColorMenu = false;
          _showSizeMenu = false;
          _showCardBgMenu = false;
          _showPresetMenu = false;
          _showFontMenu = false;
          WidgetsBinding.instance.addPostFrameCallback((_) {
            if (mounted && c.editingText?.id == e.id) {
              _focusNode.requestFocus();
            }
          });
        }

        final baseSx = e.screenRect[0];
        final baseSy = e.screenRect[1];
        final sw = e.screenRect[2].clamp(72.0, 2400.0);
        final boxH = _measureBoxHeight(e, sw, scale);
        _liveBoxOverride.value = null;
        final hasCard = e.bgColor != null || e.borderColor != null;
        final (padX, padY) = _boxPaddings(e, scale);
        final (dispColor, dispPt, dispBold, dispItalic, dispFont) =
            _computeActiveSelectionStyle(_textCtrl, e);

        final t = widget.tokens;
        final redAccent = t.accent;
        final pillBg = t.isDark ? const Color(0xFF232328) : Colors.white;
        final pillFg = t.isDark ? Colors.white : const Color(0xFF1E1E24);

        const handlePad = 14.0;
        const topGrabPad = 14.0;
        const pillEstimatedW = 540.0;
        const pillH = 54.0;
        final maxW = widget.viewportSize.width;

        final textFieldChild = Container(
          decoration: BoxDecoration(
            color: e.bgColor ?? Colors.transparent,
            borderRadius: hasCard ? BorderRadius.circular(6) : BorderRadius.zero,
            border: Border.all(color: redAccent, width: 1.6),
          ),
          padding: EdgeInsets.symmetric(horizontal: padX, vertical: padY),
          child: Focus(
            onKeyEvent: _handleBoxKeyEvent,
            child: CallbackShortcuts(
              bindings: {
                const SingleActivator(LogicalKeyboardKey.escape): () => c.commitEditingText(),
              },
              child: TextField(
                controller: _textCtrl,
                focusNode: _focusNode,
                maxLines: null,
                textAlign: _flutterAlign(e.align),
                cursorColor: redAccent,
                style: TextStyle(
                  fontFamily: _resolveFontFamily(e.fontFamily),
                  color: e.color,
                  fontSize: (e.fontSizePt * scale).clamp(8.0, 144.0),
                  fontWeight: e.bold ? FontWeight.w700 : FontWeight.w400,
                  fontStyle: e.italic ? FontStyle.italic : FontStyle.normal,
                  height: 1.25,
                ),
                decoration: InputDecoration(
                  hintText: 'Type text...',
                  hintStyle: TextStyle(
                    color: e.color.withValues(alpha: 0.35),
                  ),
                  isDense: true,
                  contentPadding: EdgeInsets.zero,
                  border: InputBorder.none,
                ),
                onChanged: (val) {
                  final swIme = Stopwatch()..start();
                  _closeSubMenus();
                  final cur = c.editingText ?? e;
                  final curRect = _liveBoxOverride.value;
                  final curSx = curRect != null ? curRect[0] : baseSx;
                  final curSy = curRect != null ? curRect[1] : baseSy;
                  final curSw = curRect != null ? curRect[2] : sw;
                  final shifted = _shiftSpansOnTextEdit(_prevText, val, cur.spans);
                  _prevText = val;
                  final next = cur.copyWith(text: val, spans: shifted);
                  _textCtrl.model = next;
                  final h = _measureBoxHeight(next, curSw, scale);
                  final nextRectPt = [
                    next.rectPt[0],
                    next.rectPt[1],
                    next.rectPt[2],
                    next.rectPt[1] + h / scale,
                  ];
                  c.updateEditingTextLocal(
                    next.copyWith(
                      rectPt: nextRectPt,
                      screenRect: [curSx, curSy, curSw, h, scale],
                    ),
                    notify: false,
                  );
                  _liveBoxOverride.value = [curSx, curSy, curSw, h];
                  c.metrics.recordImeK2p(swIme.elapsedMicroseconds / 1000.0);
                },
              ),
            ),
          ),
        );

        final floatingPillWidget = _TextBoxFloatingPill(
          height: pillH,
          pillBg: pillBg,
          pillFg: pillFg,
          redAccent: redAccent,
          tokens: t,
          model: e,
          hasSelection: _hasSelection,
          hasCard: hasCard,
          dispColor: dispColor,
          dispPt: dispPt,
          dispBold: dispBold,
          dispItalic: dispItalic,
          dispFont: dispFont,
          showPresetMenu: _showPresetMenu,
          showColorMenu: _showColorMenu,
          showSizeMenu: _showSizeMenu,
          showFontMenu: _showFontMenu,
          showCardBgMenu: _showCardBgMenu,
          onToggleMenu: _toggleSubMenu,
          onCloseMenus: _closeSubMenus,
          onToggleBold: () => _applyStylePatch(toggleBold: true),
          onToggleItalic: () => _applyStylePatch(toggleItalic: true),
          onCycleAlign: () {
            final cur = c.editingText ?? e;
            final nextAlign =
                cur.align == 'left' ? 'center' : (cur.align == 'center' ? 'right' : 'left');
            c.updateEditingTextLocal(cur.copyWith(align: nextAlign));
          },
          onToggleBullet: () => _toggleBulletList(c.editingText ?? e),
          onCut: _cutSelectedRange,
          onDuplicate: () {
            final cur = c.editingText ?? e;
            final h = _measureBoxHeight(cur, sw, scale);
            final synced = cur.copyWith(
              text: _textCtrl.text,
              rectPt: [
                cur.rectPt[0],
                cur.rectPt[1],
                cur.rectPt[2],
                cur.rectPt[1] + h / scale,
              ],
            );
            c.updateEditingTextLocal(synced);
            c.duplicateEditingText();
          },
          onDelete: () => c.deleteEditingText(),
          onMoreAction: (act) async {
            final cur = c.editingText ?? e;
            switch (act) {
              case 'copy_box':
                await c.copyActiveTextBox();
              case 'copy_text':
                await Clipboard.setData(ClipboardData(text: _textCtrl.text));
              case 'rot15':
                c.updateEditingTextLocal(
                  cur.copyWith(rotationRad: cur.rotationRad + math.pi / 12.0),
                );
              case 'rot0':
                c.updateEditingTextLocal(cur.copyWith(rotationRad: 0.0));
              case 'done':
                c.commitEditingText();
            }
          },
        );

        return ListenableBuilder(
          listenable: Listenable.merge([_dragOffset, _liveBoxOverride]),
          builder: (context, _) {
            final dragOff = _dragOffset.value;
            final ov = _liveBoxOverride.value;
            final activeSx = (ov != null ? ov[0] : baseSx) + dragOff.dx;
            final activeSy = (ov != null ? ov[1] : baseSy) + dragOff.dy;
            final activeSw = ov != null ? ov[2] : sw;
            final activeBoxH = ov != null ? ov[3] : boxH;
            final pillLeft = (activeSx + activeSw * 0.5 - pillEstimatedW * 0.5)
                .clamp(10.0, math.max(10.0, maxW - pillEstimatedW - 10.0))
                .toDouble();
            final flipPillBelow = activeSy < 78.0;
            final pillTop =
                flipPillBelow ? (activeSy + activeBoxH + 14.0) : (activeSy - pillH - 14.0);
            final subMenuTop =
                (flipPillBelow ? (pillTop + pillH + 6.0) : (pillTop - 54.0).clamp(6.0, 9999.0))
                    .toDouble();

            return Stack(
              clipBehavior: Clip.none,
              children: [
                // Red selection box + top drag bar + left/right midpoint circular handles
                Positioned(
                  left: activeSx - handlePad,
                  top: activeSy - topGrabPad,
                  width: activeSw + handlePad * 2,
                  height: activeBoxH + topGrabPad + 10.0,
                  child: Transform.rotate(
                    angle: e.rotationRad,
                    child: Stack(
                      clipBehavior: Clip.none,
                      children: [
                        Positioned(
                          left: handlePad,
                          top: topGrabPad,
                          width: activeSw,
                          height: activeBoxH,
                          child: textFieldChild,
                        ),
                        // Top Drag Bar + Visual Red Grab Pill (144 FPS zero-rebuild drag)
                        Positioned(
                          left: handlePad,
                          top: 0,
                          width: activeSw,
                          height: topGrabPad + 5.0,
                          child: MouseRegion(
                            cursor: SystemMouseCursors.move,
                            child: GestureDetector(
                              behavior: HitTestBehavior.opaque,
                              onPanStart: (_) => _closeSubMenus(),
                              onPanUpdate: (d) => _dragOffset.value += d.delta,
                              onPanEnd: (_) => _commitDragMove(),
                              child: Align(
                                alignment: Alignment.bottomCenter,
                                child: Container(
                                  width: 34,
                                  height: 5,
                                  margin: const EdgeInsets.only(bottom: 3),
                                  decoration: BoxDecoration(
                                    color: redAccent,
                                    borderRadius: BorderRadius.circular(4),
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
                        // Bottom border drag strip
                        Positioned(
                          left: handlePad,
                          bottom: 0,
                          width: activeSw,
                          height: 13,
                          child: MouseRegion(
                            cursor: SystemMouseCursors.move,
                            child: GestureDetector(
                              behavior: HitTestBehavior.opaque,
                              onPanStart: (_) => _closeSubMenus(),
                              onPanUpdate: (d) => _dragOffset.value += d.delta,
                              onPanEnd: (_) => _commitDragMove(),
                            ),
                          ),
                        ),
                        // Left midpoint circular handle (Red + white border)
                        Positioned(
                          left: handlePad - 12,
                          top: topGrabPad + activeBoxH * 0.5 - 12,
                          width: 24,
                          height: 24,
                          child: _SideResizeHandle(
                            accent: redAccent,
                            onDragDelta: (dx) => _applyResizeEdge(true, dx),
                            onDragEnd: () {
                              _liveBoxOverride.value = null;
                              final latest = c.editingText;
                              if (latest != null) {
                                c.updateEditingTextLocal(latest, syncBounds: true);
                              }
                            },
                          ),
                        ),
                        // Right midpoint circular handle (Red + white border)
                        Positioned(
                          left: handlePad + activeSw - 12,
                          top: topGrabPad + activeBoxH * 0.5 - 12,
                          width: 24,
                          height: 24,
                          child: _SideResizeHandle(
                            accent: redAccent,
                            onDragDelta: (dx) => _applyResizeEdge(false, dx),
                            onDragEnd: () {
                              _liveBoxOverride.value = null;
                              final latest = c.editingText;
                              if (latest != null) {
                                c.updateEditingTextLocal(latest, syncBounds: true);
                              }
                            },
                          ),
                        ),
                      ],
                    ),
                  ),
                ),

                // Larger Contextual Floating Pill Toolbar right above the Text Box
                Positioned(
                  left: pillLeft,
                  top: pillTop.clamp(6.0, math.max(6.0, widget.viewportSize.height - 62.0)),
                  child: ConstrainedBox(
                    constraints: BoxConstraints(maxWidth: math.max(0.0, maxW - 20.0)),
                    child: SingleChildScrollView(
                      scrollDirection: Axis.horizontal,
                      child: floatingPillWidget,
                    ),
                  ),
                ),

                // Popovers above/below the Pill
                ..._buildTextBoxSubPopovers(
                  pillLeft: pillLeft,
                  subMenuTop: subMenuTop,
                  maxW: maxW,
                  pillBg: pillBg,
                  pillFg: pillFg,
                  redAccent: redAccent,
                  tokens: t,
                  model: e,
                  hasCard: hasCard,
                  dispColor: dispColor,
                  dispPt: dispPt,
                  dispBold: dispBold,
                  dispFont: dispFont,
                  showColorMenu: _showColorMenu,
                  showSizeMenu: _showSizeMenu,
                  showFontMenu: _showFontMenu,
                  showPresetMenu: _showPresetMenu,
                  showCardBgMenu: _showCardBgMenu,
                  onCloseMenus: _closeSubMenus,
                  onApplyStyle: ({color, fontSizePt, fontFamily, forceBold}) => _applyStylePatch(
                    color: color,
                    fontSizePt: fontSizePt,
                    fontFamily: fontFamily,
                    forceBold: forceBold,
                  ),
                  onApplyCardStyle: ({bgColor, borderColor, required clear}) {
                    final cur = c.editingText ?? e;
                    c.updateEditingTextLocal(
                      clear
                          ? cur.copyWith(clearBgColor: true, clearBorderColor: true)
                          : cur.copyWith(bgColor: bgColor, borderColor: borderColor),
                    );
                  },
                ),
              ],
            );
          },
        );
      },
    );
  }
}
