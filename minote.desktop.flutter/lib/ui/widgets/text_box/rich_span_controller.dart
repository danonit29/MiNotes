part of '../text_box_overlay.dart';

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

double _measureRichBoxHeight(
  BuildContext context,
  _RichSpanTextController textCtrl,
  EditingTextModel e,
  double sw,
  double scale,
) {
  final (padX, padY) = _boxPaddings(e, scale);
  var maxPt = e.fontSizePt;
  for (final sp in e.spans) {
    if (sp.fontSizePt != null && sp.fontSizePt! > maxPt) {
      maxPt = sp.fontSizePt!;
    }
  }
  final raw = textCtrl.text;
  final sample = raw.isEmpty ? 'A' : (raw.endsWith('\n') ? '$raw ' : raw);
  textCtrl
    ..model = e
    ..scale = scale;
  final span = sample == raw && raw.isNotEmpty
      ? textCtrl.buildTextSpan(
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

List<TextRunModel> _shiftSpansOnTextEdit(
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
    } else if (s >= prefix && e <= oldEnd) {
      // Span entirely inside replaced range -> dropped
      continue;
    } else if (s >= prefix) {
      // Edit cuts the start of the span -> keep span starting after inserted text
      s = newEnd;
      e = (e + delta).clamp(s, newText.length);
    } else if (e <= oldEnd) {
      // Edit cuts the end of the span -> keep span ending before inserted text
      e = prefix;
    } else {
      // Edit strictly inside span -> adjust end by delta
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

/// Computes the next `EditingTextModel` after applying a style mutation either strictly to the
/// highlighted range `[sel.start, sel.end]` or across the entire text box when collapsed.
(EditingTextModel, TextSelection?) _computeStylePatch({
  required EditingTextModel e,
  required int textLength,
  required TextSelection sel,
  Color? color,
  double? fontSizePt,
  bool toggleBold = false,
  bool toggleItalic = false,
  String? fontFamily,
  bool? forceBold,
}) {
  final hasRange = sel.isValid && !sel.isCollapsed && sel.start >= 0 && sel.end <= textLength;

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
    return (next, null);
  }

  final a = sel.start.clamp(0, textLength);
  final b = sel.end.clamp(0, textLength);
  if (b <= a) return (e, null);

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
  final cuts = <int>{0, a, b, textLength};
  for (final r in e.spans) {
    cuts.add(r.start.clamp(0, textLength));
    cuts.add(r.end.clamp(0, textLength));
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

  return (e.copyWith(spans: nextSpans), TextSelection(baseOffset: a, extentOffset: b));
}

(EditingTextModel, String) _computeBulletToggle(String oldText, EditingTextModel e) {
  final nextBullet = !e.bulletList;
  final lines = oldText.split('\n');
  final nextLines = <String>[];
  final edits = <(int, int, int)>[]; // (oldStart, oldLen, newLen)
  var offset = 0;
  for (var i = 0; i < lines.length; i++) {
    final line = lines[i];
    final trimmed = line.trimLeft();
    final leadLen = line.length - trimmed.length;
    if (nextBullet) {
      if (trimmed.isEmpty || trimmed.startsWith('• ')) {
        nextLines.add(line);
      } else {
        edits.add((offset + leadLen, 0, 2));
        nextLines.add('${line.substring(0, leadLen)}• $trimmed');
      }
    } else {
      if (trimmed.startsWith('• ')) {
        edits.add((offset + leadLen, 2, 0));
        nextLines.add('${line.substring(0, leadLen)}${trimmed.substring(2)}');
      } else {
        nextLines.add(line);
      }
    }
    offset += line.length + 1;
  }
  final nextText = nextLines.join('\n');
  final List<TextRunModel> nextSpans;
  if (e.spans.isEmpty || edits.isEmpty) {
    nextSpans = e.spans;
  } else {
    nextSpans = <TextRunModel>[];
    for (final r in e.spans) {
      final s = r.start;
      final end = r.end;
      var sShift = 0;
      var eShift = 0;
      for (final ed in edits) {
        final editOldStart = ed.$1;
        final editOldEnd = ed.$1 + ed.$2;
        final editDelta = ed.$3 - ed.$2;
        if (ed.$2 == 0) {
          if (s >= editOldStart) sShift += editDelta;
          if (end > editOldStart) eShift += editDelta;
        } else {
          if (s >= editOldEnd) {
            sShift += editDelta;
          } else if (s > editOldStart) {
            sShift += editOldStart - s;
          }
          if (end >= editOldEnd) {
            eShift += editDelta;
          } else if (end > editOldStart) {
            eShift += editOldStart - end;
          }
        }
      }
      final ns = (s + sShift).clamp(0, nextText.length);
      final ne = (end + eShift).clamp(0, nextText.length);
      if (ne > ns && !r.isEmptyStyle) {
        nextSpans.add(r.copyWith(start: ns, end: ne));
      }
    }
  }
  return (e.copyWith(text: nextText, bulletList: nextBullet, spans: nextSpans), nextText);
}

/// Effective style at current selection/caret for toolbar badge reflection.
(Color, double, bool, bool, String) _computeActiveSelectionStyle(
  _RichSpanTextController textCtrl,
  EditingTextModel e,
) {
  final sel = textCtrl.selection;
  if (!sel.isValid || e.spans.isEmpty || textCtrl.text.isEmpty) {
    return (e.color, e.fontSizePt, e.bold, e.italic, e.fontFamily);
  }
  final probe = sel.isCollapsed
      ? (sel.start - 1).clamp(0, textCtrl.text.length - 1)
      : sel.start.clamp(0, textCtrl.text.length - 1);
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
