import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';

String _resolveFontFamily(String key) {
  switch (key) {
    case 'handwriting':
      return 'Segoe Print';
    case 'serif':
      return 'Georgia';
    case 'mono':
      return 'Consolas';
    default:
      return 'Segoe UI';
  }
}

/// Custom controller that renders per-range `TextRunModel` styles live inside `TextField` while
/// preserving full IME composition support.
class _RichSpanTextController extends TextEditingController {
  EditingTextModel? model;
  double scale = 1.0;

  @override
  TextSpan buildTextSpan({
    required BuildContext context,
    TextStyle? style,
    required bool withComposing,
  }) {
    final base = style ?? const TextStyle();
    final m = model;
    final raw = text;
    if (m == null || m.spans.isEmpty || raw.isEmpty) {
      return super.buildTextSpan(context: context, style: base, withComposing: withComposing);
    }

    final len = raw.length;
    final cuts = <int>{0, len};
    for (final r in m.spans) {
      cuts.add(r.start.clamp(0, len));
      cuts.add(r.end.clamp(0, len));
    }
    if (withComposing && value.composing.isValid && !value.composing.isCollapsed) {
      cuts.add(value.composing.start.clamp(0, len));
      cuts.add(value.composing.end.clamp(0, len));
    }
    final sorted = cuts.toList()..sort();
    final children = <InlineSpan>[];
    for (var i = 0; i + 1 < sorted.length; i++) {
      final a = sorted[i];
      final b = sorted[i + 1];
      if (b <= a) continue;
      var segColor = m.color;
      var segPt = m.fontSizePt;
      var segBold = m.bold;
      var segItalic = m.italic;
      var segFont = m.fontFamily;
      for (final run in m.spans) {
        if (run.start <= a && run.end >= b) {
          if (run.color != null) segColor = run.color!;
          if (run.fontSizePt != null) segPt = run.fontSizePt!;
          if (run.bold != null) segBold = run.bold!;
          if (run.italic != null) segItalic = run.italic!;
          if (run.fontFamily != null) segFont = run.fontFamily!;
        }
      }
      final isComposing = withComposing &&
          value.composing.isValid &&
          !value.composing.isCollapsed &&
          a >= value.composing.start &&
          b <= value.composing.end;
      children.add(
        TextSpan(
          text: raw.substring(a, b),
          style: base.copyWith(
            fontFamily: _resolveFontFamily(segFont),
            color: segColor,
            fontSize: (segPt * scale).clamp(8.0, 144.0),
            fontWeight: segBold ? FontWeight.w700 : FontWeight.w400,
            fontStyle: segItalic ? FontStyle.italic : FontStyle.normal,
            decoration: isComposing ? TextDecoration.underline : TextDecoration.none,
          ),
        ),
      );
    }
    return TextSpan(style: base, children: children);
  }
}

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

  TextAlign _flutterAlign(String align) {
    switch (align) {
      case 'center':
        return TextAlign.center;
      case 'right':
        return TextAlign.right;
      default:
        return TextAlign.left;
    }
  }

  (double, double) _boxPaddings(EditingTextModel e, double scale) {
    final hasCard = e.bgColor != null || e.borderColor != null;
    if (hasCard) {
      return (
        (e.fontSizePt * scale * 0.45).clamp(4.0, 12.0),
        (e.fontSizePt * scale * 0.35).clamp(4.0, 10.0),
      );
    }
    final s = scale.clamp(0.5, 3.0);
    return (6.0 * s, 4.0 * s);
  }

  double _measureBoxHeight(EditingTextModel e, double sw, double scale) {
    final (padX, padY) = _boxPaddings(e, scale);
    var maxPt = e.fontSizePt;
    for (final sp in e.spans) {
      if (sp.fontSizePt != null && sp.fontSizePt! > maxPt) {
        maxPt = sp.fontSizePt!;
      }
    }
    final raw = _textCtrl.text;
    final sample = raw.isEmpty ? 'A' : (raw.endsWith('\n') ? '$raw ' : raw);
    _textCtrl
      ..model = e
      ..scale = scale;
    final span = sample == raw && raw.isNotEmpty
        ? _textCtrl.buildTextSpan(
            context: context,
            style: TextStyle(
              fontFamily: _resolveFontFamily(e.fontFamily),
              fontSize: (e.fontSizePt * scale).clamp(8.0, 144.0),
              fontWeight: e.bold ? FontWeight.w700 : FontWeight.w400,
              fontStyle: e.italic ? FontStyle.italic : FontStyle.normal,
              height: 1.25,
            ),
            withComposing: false,
          )
        : TextSpan(
            text: sample,
            style: TextStyle(
              fontFamily: _resolveFontFamily(e.fontFamily),
              fontSize: (maxPt * scale).clamp(8.0, 144.0),
              fontWeight: e.bold ? FontWeight.w700 : FontWeight.w400,
              fontStyle: e.italic ? FontStyle.italic : FontStyle.normal,
              height: 1.25,
            ),
          );
    final tp = TextPainter(
      text: span,
      textAlign: _flutterAlign(e.align),
      textDirection: TextDirection.ltr,
    )..layout(maxWidth: (sw - padX * 2).clamp(24.0, 2400.0));
    final minH = math.max(30.0, maxPt * scale * 1.45 + padY * 2);
    return math.max(minH, tp.height + padY * 2 + 4.0);
  }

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

  static List<TextRunModel> _shiftSpansOnTextEdit(
    String oldText,
    String newText,
    List<TextRunModel> spans,
  ) {
    if (spans.isEmpty || oldText == newText) return spans;
    var prefix = 0;
    final minLen = math.min(oldText.length, newText.length);
    while (prefix < minLen && oldText.codeUnitAt(prefix) == newText.codeUnitAt(prefix)) {
      prefix++;
    }
    var oldEnd = oldText.length;
    var newEnd = newText.length;
    while (oldEnd > prefix &&
        newEnd > prefix &&
        oldText.codeUnitAt(oldEnd - 1) == newText.codeUnitAt(newEnd - 1)) {
      oldEnd--;
      newEnd--;
    }
    final delta = newText.length - oldText.length;
    final out = <TextRunModel>[];
    for (final r in spans) {
      int s = r.start;
      int e = r.end;
      if (e <= prefix) {
        // Unchanged before edit
      } else if (s >= oldEnd) {
        s += delta;
        e += delta;
      } else {
        if (s > prefix) s = prefix;
        e = (e + delta).clamp(s, newText.length);
      }
      s = s.clamp(0, newText.length);
      e = e.clamp(0, newText.length);
      if (e > s && !r.isEmptyStyle) {
        out.add(r.copyWith(start: s, end: e));
      }
    }
    return out;
  }

  /// Applies a formatting mutation strictly to `[selStart, selEnd]` if highlighted, or across the
  /// entire text box when no text range is highlighted.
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
    final len = _textCtrl.text.length;
    final hasRange = sel.isValid && !sel.isCollapsed && sel.start >= 0 && sel.end <= len;

    if (!hasRange) {
      final nextBold = forceBold ?? (toggleBold ? !e.bold : e.bold);
      final nextItalic = toggleItalic ? !e.italic : e.italic;
      final cleanedSpans = e.spans
          .map(
            (r) => r.copyWith(
              clearColor: color != null,
              clearFontSizePt: fontSizePt != null,
              clearBold: toggleBold || forceBold != null,
              clearItalic: toggleItalic,
              clearFontFamily: fontFamily != null,
            ),
          )
          .where((r) => !r.isEmptyStyle && r.end > r.start)
          .toList();
      final next = e.copyWith(
        color: color,
        fontSizePt: fontSizePt,
        bold: nextBold,
        italic: nextItalic,
        fontFamily: fontFamily,
        spans: cleanedSpans,
      );
      _textCtrl.model = next;
      final h = _measureBoxHeight(next, sw, scale);
      _syncHeightToModel(next, h, scale);
      return;
    }

    final a = sel.start.clamp(0, len);
    final b = sel.end.clamp(0, len);
    if (b <= a) return;

    // Determine effective bold/italic across [a, b] so toggling un-bolds if already all bold
    bool allBold = true;
    bool allItalic = true;
    for (var pos = a; pos < b; pos++) {
      var chBold = e.bold;
      var chItalic = e.italic;
      for (final r in e.spans) {
        if (pos >= r.start && pos < r.end) {
          if (r.bold != null) chBold = r.bold!;
          if (r.italic != null) chItalic = r.italic!;
        }
      }
      if (!chBold) allBold = false;
      if (!chItalic) allItalic = false;
    }
    final targetBold = forceBold ?? (toggleBold ? !allBold : null);
    final targetItalic = toggleItalic ? !allItalic : null;

    // Slice existing spans around [a, b] and apply override on [a, b]
    final cuts = <int>{0, a, b, len};
    for (final r in e.spans) {
      cuts.add(r.start.clamp(0, len));
      cuts.add(r.end.clamp(0, len));
    }
    final sorted = cuts.toList()..sort();
    final nextSpans = <TextRunModel>[];
    for (var i = 0; i + 1 < sorted.length; i++) {
      final s0 = sorted[i];
      final s1 = sorted[i + 1];
      if (s1 <= s0) continue;
      Color? cCol;
      double? cPt;
      bool? cBld;
      bool? cItl;
      String? cFam;
      for (final r in e.spans) {
        if (r.start <= s0 && r.end >= s1) {
          if (r.color != null) cCol = r.color;
          if (r.fontSizePt != null) cPt = r.fontSizePt;
          if (r.bold != null) cBld = r.bold;
          if (r.italic != null) cItl = r.italic;
          if (r.fontFamily != null) cFam = r.fontFamily;
        }
      }
      if (s0 >= a && s1 <= b) {
        if (color != null) cCol = color;
        if (fontSizePt != null) cPt = fontSizePt;
        if (targetBold != null) cBld = targetBold;
        if (targetItalic != null) cItl = targetItalic;
        if (fontFamily != null) cFam = fontFamily;
      }
      final cand = TextRunModel(
        start: s0,
        end: s1,
        color: cCol,
        fontSizePt: cPt,
        bold: cBld,
        italic: cItl,
        fontFamily: cFam,
      );
      if (!cand.isEmptyStyle) {
        if (nextSpans.isNotEmpty &&
            nextSpans.last.end == cand.start &&
            nextSpans.last.color == cand.color &&
            nextSpans.last.fontSizePt == cand.fontSizePt &&
            nextSpans.last.bold == cand.bold &&
            nextSpans.last.italic == cand.italic &&
            nextSpans.last.fontFamily == cand.fontFamily) {
          nextSpans[nextSpans.length - 1] = nextSpans.last.copyWith(end: cand.end);
        } else {
          nextSpans.add(cand);
        }
      }
    }

    final next = e.copyWith(spans: nextSpans);
    _textCtrl.model = next;
    // Force TextEditingController notification to repaint updated rich spans while keeping selection
    _textCtrl.value = _textCtrl.value.copyWith(selection: TextSelection(baseOffset: a, extentOffset: b));
    final h = _measureBoxHeight(next, sw, scale);
    _syncHeightToModel(next, h, scale);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _focusNode.requestFocus();
    });
  }

  Future<void> _cutSelectedRange() async {
    final e = widget.controller.editingText;
    if (e == null) return;
    final sel = _textCtrl.selection;
    final raw = _textCtrl.text;
    if (!sel.isValid || sel.isCollapsed || sel.start < 0 || sel.end > raw.length) return;
    final a = sel.start;
    final b = sel.end;
    final cutStr = raw.substring(a, b);
    await Clipboard.setData(ClipboardData(text: cutStr));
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
    final nextBullet = !e.bulletList;
    final oldText = _textCtrl.text;
    final lines = oldText.split('\n');
    final nextLines = lines.map((line) {
      if (nextBullet) {
        final tr = line.trimLeft();
        if (tr.isEmpty || tr.startsWith('• ')) return line;
        return '• $line';
      } else {
        return line.startsWith('• ') ? line.substring(2) : line;
      }
    }).toList();
    final nextText = nextLines.join('\n');
    final nextSpans = _shiftSpansOnTextEdit(oldText, nextText, e.spans);
    _prevText = nextText;
    final next = e.copyWith(text: nextText, bulletList: nextBullet, spans: nextSpans);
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

  /// Effective style at current selection/caret for toolbar badge reflection.
  (Color, double, bool, bool, String) _activeSelectionStyle(EditingTextModel e) {
    final sel = _textCtrl.selection;
    if (!sel.isValid || e.spans.isEmpty || _textCtrl.text.isEmpty) {
      return (e.color, e.fontSizePt, e.bold, e.italic, e.fontFamily);
    }
    final probe = sel.isCollapsed
        ? (sel.start - 1).clamp(0, _textCtrl.text.length - 1)
        : sel.start.clamp(0, _textCtrl.text.length - 1);
    var col = e.color;
    var pt = e.fontSizePt;
    var bld = e.bold;
    var itl = e.italic;
    var fam = e.fontFamily;
    for (final r in e.spans) {
      if (probe >= r.start && probe < r.end) {
        if (r.color != null) col = r.color!;
        if (r.fontSizePt != null) pt = r.fontSizePt!;
        if (r.bold != null) bld = r.bold!;
        if (r.italic != null) itl = r.italic!;
        if (r.fontFamily != null) fam = r.fontFamily!;
      }
    }
    return (col, pt, bld, itl, fam);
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
        final (dispColor, dispPt, dispBold, dispItalic, dispFont) = _activeSelectionStyle(e);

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

        final floatingPillWidget = Container(
          height: pillH,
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
                          active: _showPresetMenu,
                          tokens: t,
                          fg: pillFg,
                          onTap: () => setState(() {
                            final next = !_showPresetMenu;
                            _closeSubMenus();
                            _showPresetMenu = next;
                          }),
                          iconBuilder: (col) => Icon(Icons.auto_awesome_outlined, size: 20, color: col),
                        ),
                        const SizedBox(width: 4),
                        // 2. Text Color circle + chevron
                        Tooltip(
                          message: _hasSelection ? 'Selection Color' : 'Text Color',
                          child: InkWell(
                            borderRadius: BorderRadius.circular(18),
                            onTap: () => setState(() {
                              final next = !_showColorMenu;
                              _closeSubMenus();
                              _showColorMenu = next;
                            }),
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
                                    color: _showColorMenu
                                        ? redAccent
                                        : (t.isDark ? Colors.white38 : Colors.black26),
                                    width: _showColorMenu ? 2.0 : 1.2,
                                  ),
                                ),
                                child: Icon(
                                  Icons.keyboard_arrow_down_rounded,
                                  size: 16,
                                  color: dispColor.computeLuminance() > 0.55
                                      ? Colors.black87
                                      : Colors.white,
                                ),
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(width: 5),
                        // 3. Font Size pill
                        _SizePillButton(
                          label: '${dispPt.round()}',
                          active: _showSizeMenu,
                          tokens: t,
                          fg: pillFg,
                          onTap: () => setState(() {
                            final next = !_showSizeMenu;
                            _closeSubMenus();
                            _showSizeMenu = next;
                          }),
                        ),
                        const SizedBox(width: 5),
                        // 4. Font Family (Aa)
                        _BarIconBtn(
                          tooltip: 'Font Family',
                          active: _showFontMenu,
                          tokens: t,
                          fg: pillFg,
                          onTap: () => setState(() {
                            final next = !_showFontMenu;
                            _closeSubMenus();
                            _showFontMenu = next;
                          }),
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
                          tooltip: _hasSelection ? 'Bold Selection' : 'Bold',
                          active: dispBold,
                          tokens: t,
                          fg: pillFg,
                          onTap: () {
                            _closeSubMenus();
                            _applyStylePatch(toggleBold: true);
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
                          tooltip: _hasSelection ? 'Italic Selection' : 'Italic',
                          active: dispItalic,
                          tokens: t,
                          fg: pillFg,
                          onTap: () {
                            _closeSubMenus();
                            _applyStylePatch(toggleItalic: true);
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
                            _closeSubMenus();
                            final cur = c.editingText ?? e;
                            final nextAlign = cur.align == 'left'
                                ? 'center'
                                : (cur.align == 'center' ? 'right' : 'left');
                            c.updateEditingTextLocal(cur.copyWith(align: nextAlign));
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
                            _closeSubMenus();
                            _toggleBulletList(c.editingText ?? e);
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
                          active: _showCardBgMenu || hasCard,
                          tokens: t,
                          fg: pillFg,
                          onTap: () => setState(() {
                            final next = !_showCardBgMenu;
                            _closeSubMenus();
                            _showCardBgMenu = next;
                          }),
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
                        if (_hasSelection) ...[
                          _BarIconBtn(
                            tooltip: 'Cut Selected Text',
                            active: false,
                            tokens: t,
                            fg: pillFg,
                            onTap: () {
                              _closeSubMenus();
                              _cutSelectedRange();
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
                            _closeSubMenus();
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
                          iconBuilder: (col) =>
                              Icon(Icons.control_point_duplicate_outlined, size: 20, color: col),
                        ),
                        const SizedBox(width: 2),
                        _BarIconBtn(
                          tooltip: 'Delete Text Box',
                          active: false,
                          tokens: t,
                          fg: redAccent,
                          onTap: () => c.deleteEditingText(),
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
                          onSelected: (act) async {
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
                  child: floatingPillWidget,
                ),

                // Popovers above/below the Pill
                if (_showColorMenu)
                  Positioned(
                    left: pillLeft,
                    top: subMenuTop,
                    child: _SubPopover(
                      bg: pillBg,
                      tokens: t,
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
                                  _applyStylePatch(color: col);
                                  setState(() => _showColorMenu = false);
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
                if (_showSizeMenu)
                  Positioned(
                    left: (pillLeft + 48).clamp(10.0, math.max(10.0, maxW - 350.0)).toDouble(),
                    top: subMenuTop,
                    child: _SubPopover(
                      bg: pillBg,
                      tokens: t,
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          _BarIconBtn(
                            tooltip: 'Smaller',
                            active: false,
                            tokens: t,
                            fg: pillFg,
                            onTap: () => _applyStylePatch(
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
                                tokens: t,
                                fg: pillFg,
                                onTap: () {
                                  _applyStylePatch(fontSizePt: sz);
                                  setState(() => _showSizeMenu = false);
                                },
                              ),
                            ),
                          _BarIconBtn(
                            tooltip: 'Larger',
                            active: false,
                            tokens: t,
                            fg: pillFg,
                            onTap: () => _applyStylePatch(
                              fontSizePt: (dispPt + 2).clamp(8.0, 96.0),
                            ),
                            iconBuilder: (col) => Icon(Icons.add_rounded, size: 18, color: col),
                          ),
                        ],
                      ),
                    ),
                  ),
                if (_showFontMenu)
                  Positioned(
                    left: (pillLeft + 100).clamp(10.0, math.max(10.0, maxW - 290.0)).toDouble(),
                    top: subMenuTop,
                    child: _SubPopover(
                      bg: pillBg,
                      tokens: t,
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
                                tokens: t,
                                fg: pillFg,
                                onTap: () {
                                  _applyStylePatch(fontFamily: entry.$1);
                                  setState(() => _showFontMenu = false);
                                },
                              ),
                            ),
                        ],
                      ),
                    ),
                  ),
                if (_showPresetMenu)
                  Positioned(
                    left: pillLeft,
                    top: subMenuTop,
                    child: _SubPopover(
                      bg: pillBg,
                      tokens: t,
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
                                tokens: t,
                                fg: pillFg,
                                onTap: () {
                                  _applyStylePatch(fontSizePt: p.$2, forceBold: p.$3);
                                  setState(() => _showPresetMenu = false);
                                },
                              ),
                            ),
                        ],
                      ),
                    ),
                  ),
                if (_showCardBgMenu)
                  Positioned(
                    left: (pillLeft + 240).clamp(10.0, math.max(10.0, maxW - 230.0)).toDouble(),
                    top: subMenuTop,
                    child: _SubPopover(
                      bg: pillBg,
                      tokens: t,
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
                              final cur = c.editingText ?? e;
                              c.updateEditingTextLocal(
                                cur.copyWith(clearBgColor: true, clearBorderColor: true),
                              );
                              setState(() => _showCardBgMenu = false);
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
                              selected: e.bgColor == card.$1,
                              isClear: false,
                              onTap: () {
                                final cur = c.editingText ?? e;
                                c.updateEditingTextLocal(
                                  cur.copyWith(bgColor: card.$1, borderColor: card.$2),
                                );
                                setState(() => _showCardBgMenu = false);
                              },
                            ),
                        ],
                      ),
                    ),
                  ),
              ],
            );
          },
        );
      },
    );
  }

  Widget _pillSep(MiNoteTokens t) => Container(
        width: 1,
        height: 24,
        margin: const EdgeInsets.symmetric(horizontal: 7),
        color: t.isDark ? const Color(0xFF3E3E46) : const Color(0xFFE5E7EB),
      );
}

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
