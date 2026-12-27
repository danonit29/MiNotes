import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/bridge/android_platform.dart';
import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';
import '../dialogs/export_image_dialog.dart';
import '../dialogs/settings_dialog.dart';
import '../widgets/contextual_pills.dart';
import '../widgets/lucide_icons.dart';
import '../widgets/shapes_floating_pill.dart';
import '../widgets/text_box_overlay.dart';
import '../widgets/window_chrome.dart';

part 'editor/editor_painters.dart';
part 'editor/editor_drawer.dart';
part 'editor/editor_toolbar_items.dart';
part 'editor/editor_flyouts.dart';
part 'editor/editor_main_toolbar.dart';
part 'editor/editor_canvas_viewport.dart';

class EditorScreen extends StatefulWidget {
  final MiNoteController controller;
  const EditorScreen({super.key, required this.controller});

  @override
  State<EditorScreen> createState() => _EditorScreenState();
}

class _EditorScreenState extends State<EditorScreen> {
  final TextEditingController _pdfSearchCtrl = TextEditingController();
  final TextEditingController _textDocCtrl = TextEditingController();
  final GlobalKey _canvasViewportKey = GlobalKey();
  final LayerLink _tabsLink = LayerLink();
  final LayerLink _moreLink = LayerLink();
  final LayerLink _exportLink = LayerLink();
  DateTime? _lastCanvasTapAt;
  Offset? _lastCanvasTapPos;
  String? _syncedTextDocId;
  bool _showTabsFlyout = false;
  bool _showMoreTools = false;
  bool _showColorFlyout = false;
  bool _showExportFlyout = false;
  bool _exportDialogOpen = false;
  bool _settingsModalOpen = false;
  bool _toastVisible = false;
  String _toastMessage = '';
  bool _toastIsError = false;
  Timer? _toastTimer;
  double _lastMeasuredCanvasW = 0.0;
  double _lastMeasuredCanvasH = 0.0;
  Offset? _livePillOffset;

  @override
  void initState() {
    super.initState();
    widget.controller.toastNotifier.addListener(_onToastEvent);
    widget.controller.exportMenuNotifier.addListener(_onToggleExportMenu);
  }

  void _onToastEvent() {
    if (!mounted) return;
    final c = widget.controller;
    _toastTimer?.cancel();
    setState(() {
      _toastMessage = c.statusMessage;
      _toastIsError = c.statusIsError;
      _toastVisible = true;
    });
    _toastTimer = Timer(Duration(milliseconds: c.statusIsError ? 4200 : 2800), () {
      if (!mounted) return;
      setState(() => _toastVisible = false);
    });
  }

  void _onToggleExportMenu() {
    if (!mounted) return;
    final c = widget.controller;
    if (c.focusMode || _settingsModalOpen || _exportDialogOpen) return;
    setState(() {
      _showExportFlyout = !_showExportFlyout;
      if (_showExportFlyout) {
        _showTabsFlyout = false;
        _showMoreTools = false;
        _showColorFlyout = false;
      }
    });
  }

  void _closeToolbarFlyouts() {
    if (_showTabsFlyout || _showMoreTools || _showColorFlyout || _showExportFlyout) {
      setState(() {
        _showTabsFlyout = false;
        _showMoreTools = false;
        _showColorFlyout = false;
        _showExportFlyout = false;
      });
    }
  }

  void _handleCanvasMeasure(double cw, double ch, double dpr) {
    if ((_lastMeasuredCanvasW - cw).abs() >= 0.5 ||
        (_lastMeasuredCanvasH - ch).abs() >= 0.5) {
      _lastMeasuredCanvasW = cw;
      _lastMeasuredCanvasH = ch;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        widget.controller.setDpiScale(dpr);
        widget.controller.resizeCanvas(cw, ch);
      });
    }
  }

  bool _checkCanvasDoubleTap(Offset pos) {
    final now = DateTime.now();
    final isDblTap = _lastCanvasTapAt != null &&
        _lastCanvasTapPos != null &&
        now.difference(_lastCanvasTapAt!).inMilliseconds <= 320 &&
        (pos - _lastCanvasTapPos!).distance <= 14.0;
    _lastCanvasTapAt = now;
    _lastCanvasTapPos = pos;
    return isDblTap;
  }

  @override
  void dispose() {
    _toastTimer?.cancel();
    widget.controller.toastNotifier.removeListener(_onToastEvent);
    widget.controller.exportMenuNotifier.removeListener(_onToggleExportMenu);
    widget.controller.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
    _pdfSearchCtrl.dispose();
    _textDocCtrl.dispose();
    super.dispose();
  }

  void _syncHwCanvasBounds() {
    if (!mounted) return;
    final c = widget.controller;
    if (!c.inEditor ||
        c.activeIsTextDoc ||
        c.readOnly ||
        c.activeTool == 'text' ||
        _showTabsFlyout ||
        _showMoreTools ||
        _showColorFlyout ||
        _showExportFlyout ||
        _exportDialogOpen ||
        c.editingText != null ||
        _settingsModalOpen) {
      c.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
      return;
    }
    final box = _canvasViewportKey.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) {
      c.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
      return;
    }
    final topLeft = box.localToGlobal(Offset.zero);
    c.ensureHwPenAttached();
    c.updateCanvasBounds(topLeft.dx, topLeft.dy, box.size.width, box.size.height);
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    return ListenableBuilder(
      listenable: Listenable.merge([c.hudNotifier, c.shellNotifier]),
      builder: (context, _) {
        final t = c.tokens;

        if (c.activeIsTextDoc && _syncedTextDocId != c.activeDocId) {
          _syncedTextDocId = c.activeDocId;
          _textDocCtrl.text = c.textDocBody;
        }
        WidgetsBinding.instance.addPostFrameCallback((_) => _syncHwCanvasBounds());

        final bottomSafe = MediaQuery.paddingOf(context).bottom;
        final kbInset = MediaQuery.viewInsetsOf(context).bottom;
        final pillBottomBase = 14.0 + (kbInset > bottomSafe ? kbInset : bottomSafe);

        return Container(
          color: t.appBg,
          child: Column(
            children: [
              // ==================== SINGLE FLOATING 3-CAPSULE TOP BAR ====================
              AnimatedSize(
                duration: const Duration(milliseconds: 220),
                curve: Curves.easeOutCubic,
                child: c.focusMode
                    ? const SizedBox.shrink()
                    : _EditorFloatingTopBar(
                        controller: c,
                        tokens: t,
                        tabsLink: _tabsLink,
                        moreLink: _moreLink,
                        exportLink: _exportLink,
                        showTabsFlyout: _showTabsFlyout,
                        showMoreTools: _showMoreTools,
                        showExportFlyout: _showExportFlyout,
                        onCloseFlyouts: _closeToolbarFlyouts,
                        onToggleTabsFlyout: () => setState(() {
                          _showTabsFlyout = !_showTabsFlyout;
                          _showMoreTools = false;
                          _showColorFlyout = false;
                          _showExportFlyout = false;
                        }),
                        onToggleMoreTools: () => setState(() {
                          _showMoreTools = !_showMoreTools;
                          _showTabsFlyout = false;
                          _showColorFlyout = false;
                          _showExportFlyout = false;
                        }),
                        onToggleExportFlyout: () => setState(() {
                          _showExportFlyout = !_showExportFlyout;
                          _showTabsFlyout = false;
                          _showMoreTools = false;
                          _showColorFlyout = false;
                        }),
                      ),
              ),

              // ==================== MAIN WORKSPACE BODY ====================
              Expanded(
                child: Stack(
                  children: [
                    // Full-bleed Document Canvas or Text Document Editor
                    Positioned.fill(
                      child: RepaintBoundary(
                        child: c.activeIsTextDoc
                            ? _EditorTextDocumentView(
                                controller: c,
                                tokens: t,
                                textDocCtrl: _textDocCtrl,
                              )
                            : _EditorCanvasViewport(
                                controller: c,
                                tokens: t,
                                canvasViewportKey: _canvasViewportKey,
                                onMeasure: _handleCanvasMeasure,
                                onDismissFlyouts: _closeToolbarFlyouts,
                                onCheckDoubleTap: _checkCanvasDoubleTap,
                              ),
                      ),
                    ),

                    // Overlay Left Drawer (slides with GPU transform: 0 canvas resize / 0 Rust re-render!)
                    if (!c.focusMode && !c.activeIsTextDoc && c.layoutMode != 'infinite')
                      Positioned(
                        left: 12,
                        top: 6,
                        bottom: 14 + bottomSafe,
                        width: 196,
                        child: IgnorePointer(
                          ignoring: !c.editorDrawerOpen,
                          child: RepaintBoundary(
                            child: AnimatedSlide(
                              duration: const Duration(milliseconds: 190),
                              curve: Curves.easeOutCubic,
                              offset: c.editorDrawerOpen
                                  ? Offset.zero
                                  : const Offset(-1.15, 0),
                              child: Container(
                                decoration: BoxDecoration(
                                  color: t.sidebar,
                                  borderRadius: BorderRadius.circular(18),
                                  border: Border.all(color: t.border),
                                  boxShadow: [
                                    BoxShadow(
                                      color: Colors.black.withValues(alpha: t.isDark ? 0.36 : 0.12),
                                      blurRadius: 20,
                                      offset: const Offset(0, 6),
                                    ),
                                  ],
                                ),
                                child: ClipRRect(
                                  borderRadius: BorderRadius.circular(18),
                                  child: _EditorLeftDrawer(
                                    controller: c,
                                    tokens: t,
                                    searchCtrl: _pdfSearchCtrl,
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),

                    // Outside-tap barrier for top bar popovers
                    if ((_showTabsFlyout || _showMoreTools || _showExportFlyout || _showColorFlyout) &&
                        !c.focusMode)
                      Positioned.fill(
                        child: GestureDetector(
                          behavior: HitTestBehavior.translucent,
                          onTap: _closeToolbarFlyouts,
                        ),
                      ),

                    // Open Documents Dropdown Switcher
                    if (_showTabsFlyout && !c.focusMode)
                      Positioned(
                        left: 0,
                        top: 0,
                        child: CompositedTransformFollower(
                          link: _tabsLink,
                          targetAnchor: Alignment.bottomLeft,
                          followerAnchor: Alignment.topLeft,
                          offset: const Offset(0, 8),
                          showWhenUnlinked: false,
                          child: _TabsDropdownFlyout(
                            controller: c,
                            tokens: t,
                            onClose: () => setState(() => _showTabsFlyout = false),
                          ),
                        ),
                      ),

                    // More Tools & Settings Flyout
                    if (_showMoreTools && !c.focusMode)
                      Positioned(
                        left: 0,
                        top: 0,
                        child: CompositedTransformFollower(
                          link: _moreLink,
                          targetAnchor: Alignment.bottomRight,
                          followerAnchor: Alignment.topRight,
                          offset: const Offset(0, 8),
                          showWhenUnlinked: false,
                          child: _MoreToolsFlyout(
                            controller: c,
                            tokens: t,
                            onClose: () => setState(() => _showMoreTools = false),
                            onOpenSettings: () => _openSettings(context),
                          ),
                        ),
                      ),

                    // Contextual Bottom Floating Pill (Selection / Pen / Eraser / Shapes / Tape) — draggable!
                    if (!c.readOnly &&
                        !c.focusMode &&
                        !c.activeIsTextDoc &&
                        (c.hasSelection ||
                            (!c.subBarCollapsed &&
                                (c.activeTool == 'shape' ||
                                    c.activeTool == 'tape' ||
                                    c.activeTool == 'partial_eraser' ||
                                    c.activeTool == 'whole_eraser' ||
                                    _isPenToolFamily(c.activeTool)))))
                      Positioned.fill(
                        child: LayoutBuilder(
                          builder: (context, pillBounds) {
                            final off = _livePillOffset ??
                                Offset(c.pillOffsetX, c.pillOffsetY);
                            final maxX = math.max(0.0, (pillBounds.maxWidth - 220.0) * 0.5);
                            final maxY = math.max(0.0, pillBounds.maxHeight - pillBottomBase - 76.0);
                            final clampedX = off.dx.clamp(-maxX, maxX);
                            final clampedY = off.dy.clamp(-maxY, 0.0);
                            final handleBg = t.isDark
                                ? const Color(0xEE222227)
                                : const Color(0xF6FFFFFF);
                            final handleFg = t.isDark ? Colors.white54 : const Color(0xFF71717A);
                            return Stack(
                              children: [
                                Positioned(
                                  left: 0,
                                  right: 0,
                                  bottom: pillBottomBase - clampedY,
                                  child: Align(
                                    alignment: Alignment.bottomCenter,
                                    child: Transform.translate(
                                      offset: Offset(clampedX, 0),
                                      child: SingleChildScrollView(
                                        scrollDirection: Axis.horizontal,
                                        child: Row(
                                          mainAxisSize: MainAxisSize.min,
                                          crossAxisAlignment: CrossAxisAlignment.end,
                                          children: [
                                            Tooltip(
                                              message: 'Drag to move (double-tap to reset)',
                                              child: GestureDetector(
                                                behavior: HitTestBehavior.opaque,
                                                onPanStart: (_) {
                                                  setState(() {
                                                    _livePillOffset = Offset(clampedX, clampedY);
                                                  });
                                                },
                                                onPanUpdate: (d) {
                                                  final cur = _livePillOffset ??
                                                      Offset(clampedX, clampedY);
                                                  setState(() {
                                                    _livePillOffset = Offset(
                                                      (cur.dx + d.delta.dx).clamp(-maxX, maxX),
                                                      (cur.dy + d.delta.dy).clamp(-maxY, 0.0),
                                                    );
                                                  });
                                                },
                                                onPanEnd: (_) {
                                                  final finalOff = _livePillOffset;
                                                  if (finalOff != null) {
                                                    c.setPillOffset(finalOff.dx, finalOff.dy);
                                                  }
                                                },
                                                onDoubleTap: () {
                                                  AndroidPlatformBridge.hapticSelection();
                                                  setState(() => _livePillOffset = Offset.zero);
                                                  c.resetPillOffset();
                                                },
                                                child: Container(
                                                  width: 32,
                                                  height: 46,
                                                  margin: const EdgeInsets.only(right: 6, bottom: 2),
                                                  decoration: BoxDecoration(
                                                    color: handleBg,
                                                    borderRadius: BorderRadius.circular(14),
                                                    border: Border.all(
                                                      color: t.isDark ? Colors.white12 : t.border,
                                                    ),
                                                    boxShadow: [
                                                      BoxShadow(
                                                        color: Colors.black.withValues(
                                                          alpha: t.isDark ? 0.35 : 0.09,
                                                        ),
                                                        blurRadius: 12,
                                                        offset: const Offset(0, 4),
                                                      ),
                                                    ],
                                                  ),
                                                  alignment: Alignment.center,
                                                  child: Icon(
                                                    Icons.drag_indicator_rounded,
                                                    size: 16,
                                                    color: handleFg,
                                                  ),
                                                ),
                                              ),
                                            ),
                                            _buildEditorContextualPill(
                                              controller: c,
                                              tokens: t,
                                              onToggleColorFlyout: () => setState(
                                                () => _showColorFlyout = !_showColorFlyout,
                                              ),
                                              onOpenMoreShapes: () =>
                                                  setState(() => _showMoreTools = true),
                                            ),
                                          ],
                                        ),
                                      ),
                                    ),
                                  ),
                                ),
                              ],
                            );
                          },
                        ),
                      ),
                    if (_showExportFlyout && !c.focusMode)
                      Positioned(
                        left: 0,
                        top: 0,
                        child: CompositedTransformFollower(
                          link: _exportLink,
                          targetAnchor: Alignment.bottomRight,
                          followerAnchor: Alignment.topRight,
                          offset: const Offset(0, 8),
                          showWhenUnlinked: false,
                          child: _ExportFlyout(
                            controller: c,
                            tokens: t,
                            onExportPdf: () {
                              setState(() => _showExportFlyout = false);
                              c.exportActiveDocument(kind: 'pdf');
                            },
                            onSavePdfDownloads: () {
                              setState(() => _showExportFlyout = false);
                              c.exportActiveDocument(kind: 'pdf', saveToDownloads: true);
                            },
                            onExportImage: () {
                              setState(() => _showExportFlyout = false);
                              _openExportImageDialog(context);
                            },
                            onExportMinote: () {
                              setState(() => _showExportFlyout = false);
                              c.exportActiveDocument(kind: 'minote');
                            },
                            onSaveMinoteDownloads: () {
                              setState(() => _showExportFlyout = false);
                              c.exportActiveDocument(kind: 'minote', saveToDownloads: true);
                            },
                          ),
                        ),
                      ),
                    if (_showColorFlyout && !c.readOnly)
                      Positioned(
                        left: 0,
                        right: 0,
                        bottom: pillBottomBase + 62,
                        child: Align(
                          alignment: Alignment.bottomCenter,
                          child: _ColorPaletteFlyout(
                            controller: c,
                            tokens: t,
                            onClose: () => setState(() => _showColorFlyout = false),
                          ),
                        ),
                      ),

                    // Floating Export / Status Toast Pill (top-right so it never covers bottom pill)
                    Positioned(
                      right: 18,
                      top: 10,
                      child: IgnorePointer(
                        ignoring: !_toastVisible,
                        child: AnimatedOpacity(
                          opacity: _toastVisible ? 1.0 : 0.0,
                          duration: const Duration(milliseconds: 180),
                          curve: Curves.easeOutCubic,
                          child: AnimatedSlide(
                            offset: _toastVisible ? Offset.zero : const Offset(0, 0.25),
                            duration: const Duration(milliseconds: 180),
                            curve: Curves.easeOutCubic,
                            child: Container(
                              constraints: const BoxConstraints(maxWidth: 420),
                              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                              decoration: BoxDecoration(
                                color: _toastIsError ? const Color(0xFF991B1B) : t.surface,
                                borderRadius: BorderRadius.circular(10),
                                border: Border.all(
                                  color: _toastIsError ? const Color(0xFFEF4444) : t.border,
                                ),
                                boxShadow: [
                                  BoxShadow(
                                    color: Colors.black.withValues(alpha: t.isDark ? 0.45 : 0.16),
                                    blurRadius: 16,
                                    offset: const Offset(0, 6),
                                  ),
                                ],
                              ),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  LucideIcon(
                                    _toastIsError ? MiIcon.alertCircle : MiIcon.check,
                                    size: 16,
                                    color: _toastIsError ? Colors.white : t.accent,
                                  ),
                                  const SizedBox(width: 8),
                                  Flexible(
                                    child: Text(
                                      _toastMessage,
                                      maxLines: 2,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        color: _toastIsError ? Colors.white : t.textPrimary,
                                        fontSize: 12.5,
                                        fontWeight: FontWeight.w500,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),

                    // Floating Exit Focus Mode Pill
                    if (c.focusMode)
                      Positioned(
                        right: 16,
                        top: 16,
                        child: Material(
                          color: Colors.transparent,
                          child: InkWell(
                            borderRadius: BorderRadius.circular(20),
                            onTap: c.toggleFocusMode,
                            child: Container(
                              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                              decoration: BoxDecoration(
                                color: t.accent,
                                borderRadius: BorderRadius.circular(20),
                                boxShadow: const [BoxShadow(color: Colors.black38, blurRadius: 12)],
                              ),
                              child: const Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  Icon(Icons.fullscreen_exit_rounded, color: Colors.white, size: 17),
                                  SizedBox(width: 6),
                                  Text(
                                    'Exit Focus',
                                    style: TextStyle(
                                      color: Colors.white,
                                      fontSize: 12.5,
                                      fontWeight: FontWeight.w600,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
            ],
          ),
        );
      },
    );
  }

  void _openExportImageDialog(BuildContext context) {
    final c = widget.controller;
    _exportDialogOpen = true;
    c.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
    showGeneralDialog<ExportImageOptions>(
      context: context,
      barrierDismissible: true,
      barrierLabel: 'Export Image',
      barrierColor: Colors.black54,
      transitionDuration: const Duration(milliseconds: 190),
      transitionBuilder: (ctx, anim, _, child) {
        final curved = CurvedAnimation(parent: anim, curve: Curves.easeOutCubic);
        return FadeTransition(
          opacity: curved,
          child: ScaleTransition(
            scale: Tween(begin: 0.95, end: 1.0).animate(curved),
            child: child,
          ),
        );
      },
      pageBuilder: (_, _, _) => ExportImageDialog(
        tokens: c.tokens,
        currentPage: c.currentPage,
        pageCount: c.pageCount,
        showReadingColorsOption: c.activeIsPdf && c.readingMode != 'original',
        readingModeLabel: c.readingMode,
      ),
    ).then((opts) {
      _exportDialogOpen = false;
      _syncHwCanvasBounds();
      if (opts != null && mounted) {
        c.exportActiveDocument(
          kind: 'image',
          scope: opts.scope,
          format: opts.format,
          dpi: opts.dpi,
          useReadingColors: opts.useReadingColors,
        );
      }
    });
  }

  void _openSettings(BuildContext context) {
    _settingsModalOpen = true;
    widget.controller.updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
    showGeneralDialog(
      context: context,
      barrierDismissible: true,
      barrierLabel: 'Settings',
      barrierColor: Colors.black54,
      transitionDuration: const Duration(milliseconds: 190),
      transitionBuilder: (ctx, anim, _, child) {
        final curved = CurvedAnimation(parent: anim, curve: Curves.easeOutCubic);
        return FadeTransition(
          opacity: curved,
          child: ScaleTransition(
            scale: Tween(begin: 0.95, end: 1.0).animate(curved),
            child: child,
          ),
        );
      },
      pageBuilder: (_, _, _) => SettingsDialog(controller: widget.controller),
    ).then((_) {
      _settingsModalOpen = false;
      _syncHwCanvasBounds();
    });
  }
}
