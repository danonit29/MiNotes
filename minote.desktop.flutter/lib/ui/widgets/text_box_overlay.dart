import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';

/// Interactive inline Text Box (blue border + left/right midpoint handles) with a contextual
/// floating style & action pill positioned directly above the selected box.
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
  final TextEditingController _textCtrl = TextEditingController();
  final FocusNode _focusNode = FocusNode();
  String? _syncedId;
  bool _showColorMenu = false;
  bool _showSizeMenu = false;
  bool _showCardBgMenu = false;
  bool _showPresetMenu = false;
  bool _showFontMenu = false;

  @override
  void dispose() {
    _textCtrl.dispose();
    _focusNode.dispose();
    super.dispose();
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

  String _fontFamilyName(String key) {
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

  double _measureBoxHeight(EditingTextModel e, double sw, double scale) {
    final hasCard = e.bgColor != null || e.borderColor != null;
    final padX = hasCard ? (e.fontSizePt * scale * 0.45).clamp(4.0, 12.0) : 6.0;
    final padY = hasCard ? (e.fontSizePt * scale * 0.35).clamp(4.0, 10.0) : 4.0;
    final sample = _textCtrl.text.isEmpty
        ? 'A'
        : (_textCtrl.text.endsWith('\n') ? '${_textCtrl.text} ' : _textCtrl.text);
    final tp = TextPainter(
      text: TextSpan(
        text: sample,
        style: TextStyle(
          fontFamily: _fontFamilyName(e.fontFamily),
          fontSize: (e.fontSizePt * scale).clamp(8.0, 128.0),
          fontWeight: e.bold ? FontWeight.w700 : FontWeight.w400,
          fontStyle: e.italic ? FontStyle.italic : FontStyle.normal,
          height: 1.25,
        ),
      ),
      textAlign: _flutterAlign(e.align),
      textDirection: TextDirection.ltr,
    )..layout(maxWidth: (sw - padX * 2).clamp(24.0, 2400.0));
    final minH = math.max(30.0, e.fontSizePt * scale * 1.45 + padY * 2);
    return math.max(minH, tp.height + padY * 2 + 4.0);
  }

  void _syncHeightToModel(EditingTextModel e, double boxH, double scale) {
    final nextY1 = e.rectPt[1] + boxH / scale.clamp(0.25, 10.0);
    if ((e.rectPt[3] - nextY1).abs() > 1.5) {
      final updated = e.copyWith(
        rectPt: [e.rectPt[0], e.rectPt[1], e.rectPt[2], nextY1],
        screenRect: [e.screenRect[0], e.screenRect[1], e.screenRect[2], boxH, scale],
      );
      widget.controller.updateEditingTextLocal(updated);
    }
  }

  void _applyMoveDelta(EditingTextModel e, Offset deltaScreen) {
    final scale = e.screenRect[4].clamp(0.25, 10.0);
    final dxPt = deltaScreen.dx / scale;
    final dyPt = deltaScreen.dy / scale;
    final nextRect = [
      e.rectPt[0] + dxPt,
      e.rectPt[1] + dyPt,
      e.rectPt[2] + dxPt,
      e.rectPt[3] + dyPt,
    ];
    final nextScreen = [
      e.screenRect[0] + deltaScreen.dx,
      e.screenRect[1] + deltaScreen.dy,
      e.screenRect[2],
      e.screenRect[3],
      e.screenRect[4],
    ];
    widget.controller.updateEditingTextLocal(e.copyWith(rectPt: nextRect, screenRect: nextScreen));
  }

  void _applyResizeEdge(EditingTextModel e, bool isLeft, double dxScreen) {
    final scale = e.screenRect[4].clamp(0.25, 10.0);
    final dxPt = dxScreen / scale;
    const minW = 72.0;
    var x0 = e.rectPt[0];
    var x1 = e.rectPt[2];
    if (isLeft) {
      x0 = (x0 + dxPt).clamp(-2000.0, x1 - minW);
    } else {
      x1 = (x1 + dxPt).clamp(x0 + minW, 4000.0);
    }
    final newW = (x1 - x0) * scale;
    final newSx = isLeft ? e.screenRect[0] + (x0 - e.rectPt[0]) * scale : e.screenRect[0];
    final nextScreen = [newSx, e.screenRect[1], newW, e.screenRect[3], e.screenRect[4]];
    final updated = e.copyWith(
      rectPt: [x0, e.rectPt[1], x1, e.rectPt[3]],
      screenRect: nextScreen,
    );
    final newH = _measureBoxHeight(updated, newW, scale);
    final finalRect = [x0, e.rectPt[1], x1, e.rectPt[1] + newH / scale];
    widget.controller.updateEditingTextLocal(
      updated.copyWith(
        rectPt: finalRect,
        screenRect: [newSx, e.screenRect[1], newW, newH, scale],
      ),
    );
  }

  void _toggleBulletList(EditingTextModel e) {
    final nextBullet = !e.bulletList;
    final lines = _textCtrl.text.split('\n');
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
    _textCtrl.text = nextText;
    _textCtrl.selection = TextSelection.collapsed(offset: nextText.length);
    widget.controller.updateEditingTextLocal(
      e.copyWith(text: nextText, bulletList: nextBullet),
    );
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
          return const SizedBox.shrink();
        }
        if (_syncedId != e.id) {
          _syncedId = e.id;
          _textCtrl.text = e.text;
          _textCtrl.selection = TextSelection.collapsed(offset: e.text.length);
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

        final sx = e.screenRect[0];
        final sy = e.screenRect[1];
        final sw = e.screenRect[2].clamp(72.0, 2400.0);
        final scale = e.screenRect[4].clamp(0.25, 10.0);
        final boxH = _measureBoxHeight(e, sw, scale);
        final hasCard = e.bgColor != null || e.borderColor != null;
        final padX = hasCard ? (e.fontSizePt * scale * 0.45).clamp(4.0, 12.0) : 6.0;
        final padY = hasCard ? (e.fontSizePt * scale * 0.35).clamp(4.0, 10.0) : 4.0;

        const handlePad = 12.0;
        const pillEstimatedW = 468.0;
        const pillH = 44.0;
        final maxW = widget.viewportSize.width;
        final pillLeft = (sx + sw * 0.5 - pillEstimatedW * 0.5)
            .clamp(10.0, math.max(10.0, maxW - pillEstimatedW - 10.0))
            .toDouble();
        final flipPillBelow = sy < 68.0;
        final pillTop = flipPillBelow ? (sy + boxH + 10.0) : (sy - pillH - 12.0);
        final subMenuTop =
            (flipPillBelow ? (pillTop + pillH + 6.0) : (pillTop - 48.0).clamp(6.0, 9999.0))
                .toDouble();

        const blueAccent = Color(0xFF2563EB);
        final t = widget.tokens;
        final pillBg = t.isDark ? const Color(0xFF232328) : Colors.white;
        final pillFg = t.isDark ? Colors.white : const Color(0xFF1E1E24);

        return Stack(
          clipBehavior: Clip.none,
          children: [
            // Blue selection box + left/right midpoint circular handles
            Positioned(
              left: sx - handlePad,
              top: sy - 6.0,
              width: sw + handlePad * 2,
              height: boxH + 12.0,
              child: Transform.rotate(
                angle: e.rotationRad,
                child: Stack(
                  clipBehavior: Clip.none,
                  children: [
                    Positioned(
                      left: handlePad,
                      top: 6.0,
                      width: sw,
                      height: boxH,
                      child: Container(
                        decoration: BoxDecoration(
                          color: e.bgColor ?? Colors.transparent,
                          borderRadius: hasCard ? BorderRadius.circular(6) : BorderRadius.zero,
                          border: Border.all(color: blueAccent, width: 1.5),
                        ),
                        padding: EdgeInsets.symmetric(horizontal: padX, vertical: padY),
                        child: CallbackShortcuts(
                          bindings: {
                            const SingleActivator(LogicalKeyboardKey.escape): () =>
                                c.commitEditingText(),
                          },
                          child: TextField(
                          controller: _textCtrl,
                          focusNode: _focusNode,
                          maxLines: null,
                          textAlign: _flutterAlign(e.align),
                          style: TextStyle(
                            fontFamily: _fontFamilyName(e.fontFamily),
                            color: e.color,
                            fontSize: (e.fontSizePt * scale).clamp(8.0, 128.0),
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
                            _closeSubMenus();
                            final next = e.copyWith(text: val);
                            final h = _measureBoxHeight(next, sw, scale);
                            final nextRectPt = [
                              next.rectPt[0],
                              next.rectPt[1],
                              next.rectPt[2],
                              next.rectPt[1] + h / scale,
                            ];
                            c.updateEditingTextLocal(
                              next.copyWith(
                                rectPt: nextRectPt,
                                screenRect: [sx, sy, sw, h, scale],
                              ),
                            );
                          },
                        ),
                      ),
                    ),
                    ),
                    // Top & Bottom border drag strips to move the box smoothly
                    Positioned(
                      left: handlePad + 8,
                      top: 0,
                      width: math.max(24.0, sw - 16),
                      height: 10,
                      child: MouseRegion(
                        cursor: SystemMouseCursors.move,
                        child: GestureDetector(
                          behavior: HitTestBehavior.translucent,
                          onPanUpdate: (d) => _applyMoveDelta(e, d.delta),
                          onPanEnd: (_) {
                            final latest = c.editingText;
                            if (latest != null) {
                              c.updateEditingTextLocal(latest, syncBounds: true);
                            }
                          },
                        ),
                      ),
                    ),
                    Positioned(
                      left: handlePad + 8,
                      bottom: 0,
                      width: math.max(24.0, sw - 16),
                      height: 10,
                      child: MouseRegion(
                        cursor: SystemMouseCursors.move,
                        child: GestureDetector(
                          behavior: HitTestBehavior.translucent,
                          onPanUpdate: (d) => _applyMoveDelta(e, d.delta),
                          onPanEnd: (_) {
                            final latest = c.editingText;
                            if (latest != null) {
                              c.updateEditingTextLocal(latest, syncBounds: true);
                            }
                          },
                        ),
                      ),
                    ),
                    // Left midpoint circular handle
                    Positioned(
                      left: handlePad - 11,
                      top: 6.0 + boxH * 0.5 - 11,
                      width: 22,
                      height: 22,
                      child: _SideResizeHandle(
                        onDragDelta: (dx) => _applyResizeEdge(e, true, dx),
                        onDragEnd: () {
                          final latest = c.editingText;
                          if (latest != null) {
                            c.updateEditingTextLocal(latest, syncBounds: true);
                          }
                        },
                      ),
                    ),
                    // Right midpoint circular handle
                    Positioned(
                      left: handlePad + sw - 11,
                      top: 6.0 + boxH * 0.5 - 11,
                      width: 22,
                      height: 22,
                      child: _SideResizeHandle(
                        onDragDelta: (dx) => _applyResizeEdge(e, false, dx),
                        onDragEnd: () {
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

            // Contextual floating Pill toolbar right above the Text Box (matches reference screenshot)
            Positioned(
              left: pillLeft,
              top: pillTop.clamp(6.0, math.max(6.0, widget.viewportSize.height - 54.0)),
              child: Container(
                height: pillH,
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 5),
                decoration: BoxDecoration(
                  color: pillBg,
                  borderRadius: BorderRadius.circular(14),
                  border: Border.all(
                    color: t.isDark ? const Color(0xFF3A3A42) : const Color(0xFFE4E4EA),
                  ),
                  boxShadow: [
                    BoxShadow(
                      color: Colors.black.withValues(alpha: t.isDark ? 0.42 : 0.14),
                      blurRadius: 16,
                      offset: const Offset(0, 6),
                    ),
                  ],
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    // 1. Style Preset (Star/AI style)
                    _BarIconBtn(
                      tooltip: 'Text Presets',
                      active: _showPresetMenu,
                      fg: pillFg,
                      onTap: () => setState(() {
                        final next = !_showPresetMenu;
                        _closeSubMenus();
                        _showPresetMenu = next;
                      }),
                      child: Icon(Icons.auto_awesome_outlined, size: 18, color: pillFg),
                    ),
                    const SizedBox(width: 2),
                    // 2. Text Color circle + chevron
                    Tooltip(
                      message: 'Text Color',
                      child: InkWell(
                        borderRadius: BorderRadius.circular(14),
                        onTap: () => setState(() {
                          final next = !_showColorMenu;
                          _closeSubMenus();
                          _showColorMenu = next;
                        }),
                        child: Container(
                          width: 28,
                          height: 28,
                          alignment: Alignment.center,
                          child: Container(
                            width: 22,
                            height: 22,
                            decoration: BoxDecoration(
                              color: e.color,
                              shape: BoxShape.circle,
                              border: Border.all(
                                color: t.isDark ? Colors.white38 : Colors.black12,
                              ),
                            ),
                            child: Icon(
                              Icons.keyboard_arrow_down_rounded,
                              size: 14,
                              color: e.color.computeLuminance() > 0.55
                                  ? Colors.black87
                                  : Colors.white,
                            ),
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 4),
                    // 3. Font Size pill
                    Tooltip(
                      message: 'Font Size',
                      child: InkWell(
                        borderRadius: BorderRadius.circular(8),
                        onTap: () => setState(() {
                          final next = !_showSizeMenu;
                          _closeSubMenus();
                          _showSizeMenu = next;
                        }),
                        child: Container(
                          constraints: const BoxConstraints(minWidth: 34, minHeight: 28),
                          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                          decoration: BoxDecoration(
                            color: _showSizeMenu
                                ? blueAccent.withValues(alpha: 0.14)
                                : (t.isDark
                                    ? const Color(0xFF32323A)
                                    : const Color(0xFFF3F4F6)),
                            borderRadius: BorderRadius.circular(8),
                          ),
                          alignment: Alignment.center,
                          child: Text(
                            '${e.fontSizePt.round()}',
                            style: TextStyle(
                              color: pillFg,
                              fontSize: 13,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 4),
                    // 4. Font Family (Aa)
                    _BarIconBtn(
                      tooltip: 'Font Family',
                      active: _showFontMenu,
                      fg: pillFg,
                      onTap: () => setState(() {
                        final next = !_showFontMenu;
                        _closeSubMenus();
                        _showFontMenu = next;
                      }),
                      child: Text(
                        'Aa',
                        style: TextStyle(
                          fontFamily: _fontFamilyName(e.fontFamily),
                          color: pillFg,
                          fontSize: 14,
                          fontWeight: FontWeight.w600,
                          decoration: TextDecoration.underline,
                        ),
                      ),
                    ),
                    // 5. Bold & Italic
                    _BarIconBtn(
                      tooltip: 'Bold',
                      active: e.bold,
                      fg: pillFg,
                      onTap: () {
                        _closeSubMenus();
                        final next = e.copyWith(bold: !e.bold);
                        final h = _measureBoxHeight(next, sw, scale);
                        c.updateEditingTextLocal(next);
                        _syncHeightToModel(next, h, scale);
                      },
                      child: Text(
                        'B',
                        style: TextStyle(
                          color: e.bold ? blueAccent : pillFg,
                          fontSize: 15,
                          fontWeight: FontWeight.w800,
                        ),
                      ),
                    ),
                    _BarIconBtn(
                      tooltip: 'Italic',
                      active: e.italic,
                      fg: pillFg,
                      onTap: () {
                        _closeSubMenus();
                        final next = e.copyWith(italic: !e.italic);
                        c.updateEditingTextLocal(next);
                      },
                      child: Text(
                        'I',
                        style: TextStyle(
                          color: e.italic ? blueAccent : pillFg,
                          fontSize: 15,
                          fontWeight: FontWeight.w600,
                          fontStyle: FontStyle.italic,
                          fontFamily: 'Georgia',
                        ),
                      ),
                    ),
                    // 6. Alignment
                    _BarIconBtn(
                      tooltip: 'Text Alignment',
                      active: false,
                      fg: pillFg,
                      onTap: () {
                        _closeSubMenus();
                        final nextAlign = e.align == 'left'
                            ? 'center'
                            : (e.align == 'center' ? 'right' : 'left');
                        c.updateEditingTextLocal(e.copyWith(align: nextAlign));
                      },
                      child: Icon(
                        e.align == 'center'
                            ? Icons.format_align_center_rounded
                            : (e.align == 'right'
                                ? Icons.format_align_right_rounded
                                : Icons.format_align_left_rounded),
                        size: 18,
                        color: pillFg,
                      ),
                    ),
                    // 7. Bullet List
                    _BarIconBtn(
                      tooltip: 'Bullet List',
                      active: e.bulletList,
                      fg: pillFg,
                      onTap: () {
                        _closeSubMenus();
                        _toggleBulletList(e);
                      },
                      child: Icon(
                        Icons.format_list_bulleted_rounded,
                        size: 18,
                        color: e.bulletList ? blueAccent : pillFg,
                      ),
                    ),
                    _pillSep(t),
                    // 8. Box Background / Border
                    _BarIconBtn(
                      tooltip: 'Box Background',
                      active: _showCardBgMenu || hasCard,
                      fg: pillFg,
                      onTap: () => setState(() {
                        final next = !_showCardBgMenu;
                        _closeSubMenus();
                        _showCardBgMenu = next;
                      }),
                      child: Container(
                        width: 22,
                        height: 22,
                        decoration: BoxDecoration(
                          color: e.bgColor ??
                              (t.isDark ? const Color(0xFF32323A) : const Color(0xFFF3F4F6)),
                          borderRadius: BorderRadius.circular(5),
                          border: Border.all(
                            color: e.borderColor ??
                                (t.isDark ? Colors.white24 : const Color(0xFFD1D5DB)),
                          ),
                        ),
                        child: e.bgColor == null
                            ? Icon(Icons.close_rounded, size: 13, color: pillFg.withValues(alpha: 0.7))
                            : null,
                      ),
                    ),
                    _pillSep(t),
                    // 9. Cut, Duplicate, Delete, More
                    _BarIconBtn(
                      tooltip: 'Cut Text Box',
                      active: false,
                      fg: pillFg,
                      onTap: () async {
                        await Clipboard.setData(ClipboardData(text: _textCtrl.text));
                        c.deleteEditingText();
                      },
                      child: Icon(Icons.content_cut_rounded, size: 17, color: pillFg),
                    ),
                    _BarIconBtn(
                      tooltip: 'Duplicate Text Box',
                      active: false,
                      fg: pillFg,
                      onTap: () {
                        _closeSubMenus();
                        final h = _measureBoxHeight(e, sw, scale);
                        final synced = e.copyWith(
                          text: _textCtrl.text,
                          rectPt: [e.rectPt[0], e.rectPt[1], e.rectPt[2], e.rectPt[1] + h / scale],
                        );
                        c.updateEditingTextLocal(synced);
                        c.duplicateEditingText();
                      },
                      child: Icon(Icons.control_point_duplicate_outlined, size: 18, color: pillFg),
                    ),
                    _BarIconBtn(
                      tooltip: 'Delete Text Box',
                      active: false,
                      fg: const Color(0xFFD33240),
                      onTap: () => c.deleteEditingText(),
                      child: const Icon(
                        Icons.delete_outline_rounded,
                        size: 18,
                        color: Color(0xFFD33240),
                      ),
                    ),
                    const SizedBox(width: 2),
                    PopupMenuButton<String>(
                      tooltip: 'More Options',
                      color: pillBg,
                      onSelected: (act) async {
                        switch (act) {
                          case 'copy':
                            await Clipboard.setData(ClipboardData(text: _textCtrl.text));
                          case 'rot15':
                            c.updateEditingTextLocal(
                              e.copyWith(rotationRad: e.rotationRad + math.pi / 12.0),
                            );
                          case 'rot0':
                            c.updateEditingTextLocal(e.copyWith(rotationRad: 0.0));
                          case 'done':
                            c.commitEditingText();
                        }
                      },
                      itemBuilder: (_) => [
                        PopupMenuItem(
                          value: 'copy',
                          child: Text('Copy Text', style: TextStyle(color: pillFg, fontSize: 13)),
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
                          child: Text('Done', style: TextStyle(color: blueAccent, fontSize: 13)),
                        ),
                      ],
                      child: Container(
                        width: 26,
                        height: 26,
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          border: Border.all(
                            color: pillFg.withValues(alpha: 0.55),
                            width: 1.4,
                          ),
                        ),
                        alignment: Alignment.center,
                        child: Icon(Icons.more_horiz_rounded, size: 15, color: pillFg),
                      ),
                    ),
                  ],
                ),
              ),
            ),

            // Optional Popovers above/below the Pill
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
                          padding: const EdgeInsets.symmetric(horizontal: 3),
                          child: InkWell(
                            borderRadius: BorderRadius.circular(14),
                            onTap: () {
                              c.updateEditingTextLocal(e.copyWith(color: col));
                              setState(() => _showColorMenu = false);
                            },
                            child: Container(
                              width: 22,
                              height: 22,
                              decoration: BoxDecoration(
                                color: col,
                                shape: BoxShape.circle,
                                border: Border.all(
                                  color: e.color == col ? blueAccent : Colors.grey.shade400,
                                  width: e.color == col ? 2.2 : 1.0,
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
                left: (pillLeft + 44).clamp(10.0, math.max(10.0, maxW - 310.0)).toDouble(),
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
                        fg: pillFg,
                        onTap: () {
                          final next = e.copyWith(fontSizePt: (e.fontSizePt - 2).clamp(8.0, 96.0));
                          final h = _measureBoxHeight(next, sw, scale);
                          c.updateEditingTextLocal(next);
                          _syncHeightToModel(next, h, scale);
                        },
                        child: Icon(Icons.remove_rounded, size: 16, color: pillFg),
                      ),
                      for (final sz in [12.0, 14.0, 16.0, 20.0, 24.0, 32.0])
                        InkWell(
                          borderRadius: BorderRadius.circular(6),
                          onTap: () {
                            final next = e.copyWith(fontSizePt: sz);
                            final h = _measureBoxHeight(next, sw, scale);
                            c.updateEditingTextLocal(next);
                            _syncHeightToModel(next, h, scale);
                            setState(() => _showSizeMenu = false);
                          },
                          child: Container(
                            padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 4),
                            decoration: BoxDecoration(
                              color: (e.fontSizePt - sz).abs() < 0.5
                                  ? blueAccent.withValues(alpha: 0.16)
                                  : Colors.transparent,
                              borderRadius: BorderRadius.circular(6),
                            ),
                            child: Text(
                              '${sz.round()}',
                              style: TextStyle(
                                color: (e.fontSizePt - sz).abs() < 0.5 ? blueAccent : pillFg,
                                fontSize: 12,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ),
                        ),
                      _BarIconBtn(
                        tooltip: 'Larger',
                        active: false,
                        fg: pillFg,
                        onTap: () {
                          final next = e.copyWith(fontSizePt: (e.fontSizePt + 2).clamp(8.0, 96.0));
                          final h = _measureBoxHeight(next, sw, scale);
                          c.updateEditingTextLocal(next);
                          _syncHeightToModel(next, h, scale);
                        },
                        child: Icon(Icons.add_rounded, size: 16, color: pillFg),
                      ),
                    ],
                  ),
                ),
              ),
            if (_showFontMenu)
              Positioned(
                left: (pillLeft + 92).clamp(10.0, math.max(10.0, maxW - 260.0)).toDouble(),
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
                        InkWell(
                          borderRadius: BorderRadius.circular(7),
                          onTap: () {
                            final next = e.copyWith(fontFamily: entry.$1);
                            c.updateEditingTextLocal(next);
                            setState(() => _showFontMenu = false);
                          },
                          child: Container(
                            padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 5),
                            decoration: BoxDecoration(
                              color: e.fontFamily == entry.$1
                                  ? blueAccent.withValues(alpha: 0.16)
                                  : Colors.transparent,
                              borderRadius: BorderRadius.circular(7),
                            ),
                            child: Text(
                              entry.$2,
                              style: TextStyle(
                                fontFamily: _fontFamilyName(entry.$1),
                                color: e.fontFamily == entry.$1 ? blueAccent : pillFg,
                                fontSize: 12,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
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
                        InkWell(
                          borderRadius: BorderRadius.circular(7),
                          onTap: () {
                            final next = e.copyWith(fontSizePt: p.$2, bold: p.$3);
                            final h = _measureBoxHeight(next, sw, scale);
                            c.updateEditingTextLocal(next);
                            _syncHeightToModel(next, h, scale);
                            setState(() => _showPresetMenu = false);
                          },
                          child: Padding(
                            padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 5),
                            child: Text(
                              p.$1,
                              style: TextStyle(
                                color: pillFg,
                                fontSize: 12,
                                fontWeight: p.$3 ? FontWeight.w700 : FontWeight.w500,
                              ),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            if (_showCardBgMenu)
              Positioned(
                left: (pillLeft + 210).clamp(10.0, math.max(10.0, maxW - 220.0)).toDouble(),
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
                        selected: !hasCard,
                        isClear: true,
                        onTap: () {
                          c.updateEditingTextLocal(
                            e.copyWith(clearBgColor: true, clearBorderColor: true),
                          );
                          setState(() => _showCardBgMenu = false);
                        },
                      ),
                      for (final card in const [
                        (Color(0xFFFEF3C7), Color(0xFFF59E0B)),
                        (Color(0xFFDBEAFE), Color(0xFF60A5FA)),
                        (Color(0xFFFCE7F3), Color(0xFFF472B6)),
                        (Color(0xFFF3F4F6), Color(0xFF9CA3AF)),
                      ])
                        _CardColorDot(
                          color: card.$1,
                          border: card.$2,
                          selected: e.bgColor == card.$1,
                          isClear: false,
                          onTap: () {
                            c.updateEditingTextLocal(
                              e.copyWith(bgColor: card.$1, borderColor: card.$2),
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
  }

  Widget _pillSep(MiNoteTokens t) => Container(
        width: 1,
        height: 20,
        margin: const EdgeInsets.symmetric(horizontal: 5),
        color: t.isDark ? const Color(0xFF3E3E46) : const Color(0xFFE5E7EB),
      );
}

class _SideResizeHandle extends StatelessWidget {
  final ValueChanged<double> onDragDelta;
  final VoidCallback onDragEnd;

  const _SideResizeHandle({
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
            width: 11,
            height: 11,
            decoration: BoxDecoration(
              color: const Color(0xFF2563EB),
              shape: BoxShape.circle,
              border: Border.all(color: Colors.white, width: 1.8),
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

class _BarIconBtn extends StatelessWidget {
  final String tooltip;
  final bool active;
  final Color fg;
  final VoidCallback onTap;
  final Widget child;

  const _BarIconBtn({
    required this.tooltip,
    required this.active,
    required this.fg,
    required this.onTap,
    required this.child,
  });

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: InkWell(
        borderRadius: BorderRadius.circular(8),
        onTap: onTap,
        child: Container(
          width: 28,
          height: 28,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: active ? const Color(0xFF2563EB).withValues(alpha: 0.14) : Colors.transparent,
            borderRadius: BorderRadius.circular(8),
          ),
          child: child,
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
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(11),
        border: Border.all(
          color: tokens.isDark ? const Color(0xFF3A3A42) : const Color(0xFFE4E4EA),
        ),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withValues(alpha: tokens.isDark ? 0.40 : 0.14),
            blurRadius: 12,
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
  final bool selected;
  final bool isClear;
  final VoidCallback onTap;

  const _CardColorDot({
    required this.color,
    required this.border,
    required this.selected,
    required this.isClear,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 3),
      child: InkWell(
        borderRadius: BorderRadius.circular(7),
        onTap: onTap,
        child: Container(
          width: 22,
          height: 22,
          decoration: BoxDecoration(
            color: color,
            borderRadius: BorderRadius.circular(6),
            border: Border.all(
              color: selected ? const Color(0xFF2563EB) : border,
              width: selected ? 2.0 : 1.0,
            ),
          ),
          child: isClear ? Icon(Icons.close_rounded, size: 13, color: border) : null,
        ),
      ),
    );
  }
}
