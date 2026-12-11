import 'dart:async';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:material_ui/material_ui.dart';

import '../bridge/minote_ffi.dart';
import '../bridge/win32_window.dart';
import '../theme/design_tokens.dart';

class UiChannel extends ChangeNotifier {
  void emit() => notifyListeners();
}

class FolderModel {
  final String id;
  final String name;
  final int count;
  const FolderModel({required this.id, required this.name, required this.count});
  factory FolderModel.fromJson(Map<String, dynamic> j) => FolderModel(
        id: j['id'] as String? ?? '',
        name: j['name'] as String? ?? '',
        count: (j['count'] as num?)?.toInt() ?? 0,
      );
}

class DocCardModel {
  final String id;
  final String title;
  final String subtitle;
  final String kind;
  final bool isPdf;
  final bool isFavorite;
  final bool isTrashed;
  final Color spineColor;
  final String? folderId;

  const DocCardModel({
    required this.id,
    required this.title,
    required this.subtitle,
    required this.kind,
    required this.isPdf,
    required this.isFavorite,
    required this.isTrashed,
    required this.spineColor,
    required this.folderId,
  });

  factory DocCardModel.fromJson(Map<String, dynamic> j) => DocCardModel(
        id: j['id'] as String? ?? '',
        title: j['title'] as String? ?? '',
        subtitle: j['subtitle'] as String? ?? '',
        kind: j['kind'] as String? ?? 'notebook',
        isPdf: j['is_pdf'] as bool? ?? false,
        isFavorite: j['is_favorite'] as bool? ?? false,
        isTrashed: j['is_trashed'] as bool? ?? false,
        spineColor: Color.fromARGB(
          255,
          (j['spine_r'] as num?)?.toInt() ?? 211,
          (j['spine_g'] as num?)?.toInt() ?? 50,
          (j['spine_b'] as num?)?.toInt() ?? 64,
        ),
        folderId: j['folder_id'] as String?,
      );
}

class TabModel {
  final String id;
  final String title;
  final bool isPdf;
  final bool active;
  const TabModel({
    required this.id,
    required this.title,
    required this.isPdf,
    required this.active,
  });
  factory TabModel.fromJson(Map<String, dynamic> j) => TabModel(
        id: j['id'] as String? ?? '',
        title: j['title'] as String? ?? '',
        isPdf: j['is_pdf'] as bool? ?? false,
        active: j['active'] as bool? ?? false,
      );
}

class PageMetaModel {
  final int index;
  final String label;
  final bool isPdf;
  final bool bookmarked;
  const PageMetaModel({
    required this.index,
    required this.label,
    required this.isPdf,
    required this.bookmarked,
  });
  factory PageMetaModel.fromJson(Map<String, dynamic> j) => PageMetaModel(
        index: (j['index'] as num?)?.toInt() ?? 0,
        label: j['label'] as String? ?? '1',
        isPdf: j['is_pdf'] as bool? ?? false,
        bookmarked: j['bookmarked'] as bool? ?? false,
      );
}

class OutlineModel {
  final String title;
  final int pageIndex;
  final int indent;
  const OutlineModel({required this.title, required this.pageIndex, required this.indent});
  factory OutlineModel.fromJson(Map<String, dynamic> j) => OutlineModel(
        title: j['title'] as String? ?? '',
        pageIndex: (j['page_index'] as num?)?.toInt() ?? -1,
        indent: (j['indent'] as num?)?.toInt() ?? 0,
      );
}

class SearchHitModel {
  final int pageIndex;
  final String snippet;
  const SearchHitModel({required this.pageIndex, required this.snippet});
  factory SearchHitModel.fromJson(Map<String, dynamic> j) => SearchHitModel(
        pageIndex: (j['page_index'] as num?)?.toInt() ?? 0,
        snippet: j['snippet'] as String? ?? '',
      );
}

class LivePreviewStroke {
  final ui.Path path = ui.Path();
  final Color color;
  final double width;
  final bool isHighlighter;
  Offset? _lastPoint;
  int pointCount = 0;
  Float32List? modeledPoints;
  ui.Vertices? cachedVertices;
  int? committedAtGen;

  LivePreviewStroke({
    required Offset start,
    required this.color,
    required this.width,
    required this.isHighlighter,
  }) {
    path.moveTo(start.dx, start.dy);
    path.lineTo(start.dx + 0.1, start.dy + 0.1);
    _lastPoint = start;
    pointCount = 1;
  }

  void updateFromModeled(Float32List? pts) {
    modeledPoints = pts;
    cachedVertices?.dispose();
    cachedVertices = null;
    if (pts != null && pts.length >= 3) {
      pointCount = pts.length ~/ 3;
    }
  }

  void dispose() {
    cachedVertices?.dispose();
    cachedVertices = null;
  }

  /// Appends a stylus point incrementally with sub-pixel jitter filtering and midpoint Bezier fallback.
  bool addPoint(Offset p) {
    final prev = _lastPoint;
    if (prev == null) {
      path.moveTo(p.dx, p.dy);
      _lastPoint = p;
      pointCount = 1;
      return true;
    }
    final dx = p.dx - prev.dx;
    final dy = p.dy - prev.dy;
    if (dx * dx + dy * dy < 0.25) {
      return false;
    }
    final midX = (prev.dx + p.dx) * 0.5;
    final midY = (prev.dy + p.dy) * 0.5;
    path.quadraticBezierTo(prev.dx, prev.dy, midX, midY);
    _lastPoint = p;
    pointCount++;
    return true;
  }
}

class MiNoteController extends ChangeNotifier {
  late final MiNoteFfi _ffi;
  Timer? _pollTimer;
  Timer? _autosaveTimer;
  Timer? _resizeDebounceTimer;
  Timer? _thumbDelayTimer;
  Timer? _thumbSingleTimer;
  bool _rendering = false;
  bool _overlayScheduled = false;
  bool _disposed = false;
  bool _hwndAttached = false;
  double _boundX = 0.0;
  double _boundY = 0.0;
  double _boundW = 0.0;
  double _boundH = 0.0;
  double _lastCanvasW = 0.0;
  double _lastCanvasH = 0.0;

  // Granular rebuild channels to avoid rebuilding MaterialApp at 60-144 FPS
  final UiChannel shellNotifier = UiChannel();
  final UiChannel libraryNotifier = UiChannel();
  final UiChannel hudNotifier = UiChannel();
  final UiChannel canvasNotifier = UiChannel();
  final UiChannel overlayNotifier = UiChannel();
  final UiChannel thumbsNotifier = UiChannel();

  // Engine Snapshot Fields
  bool isDark = true;
  String themeMode = 'dark';
  String libraryFilter = 'all';
  String activeFolderId = '';
  String searchQuery = '';
  List<FolderModel> folders = const [];
  List<DocCardModel> documents = const [];
  List<TabModel> openTabs = const [];
  String? activeDocId;
  String activeDocTitle = '';
  bool activeIsPdf = false;
  bool activeIsTextDoc = false;
  String textDocBody = '';
  String activeTool = 'fountain';
  int activeColorIndex = 1;
  double strokeWidthPt = 3.0;
  bool canUndo = false;
  bool canRedo = false;
  bool rulerVisible = false;
  int zoomPercent = 100;
  int currentPage = 0;
  int pageCount = 1;
  String layoutMode = 'continuous';
  bool showGaps = true;
  String readingMode = 'original';
  List<PageMetaModel> pagesMeta = const [];
  List<OutlineModel> outline = const [];
  List<SearchHitModel> searchHits = const [];

  // Pen & Settings
  String penBackend = 'auto';
  double pressureGamma = 1.0;
  bool palmRejection = true;
  bool strokePrediction = true;
  double smoothingStrength = 0.55;
  String barrelAction = 'eraser';
  String activeShapeKind = 'rectangle';
  bool shapeFillEnabled = false;
  bool windowsInkAvailable = true;

  String get stabilizationLabel {
    if (smoothingStrength <= 0.08) return 'Off';
    if (smoothingStrength <= 0.38) return 'Low';
    if (smoothingStrength <= 0.72) return 'Medium';
    return 'High';
  }
  bool wintabDetected = false;
  double livePenPressure = 0.0;
  double livePenTiltX = 0.0;
  double livePenTiltY = 0.0;
  bool livePenHover = false;
  String statusMessage = 'Ready';

  // Local UI Animation & Shell State
  bool sidebarCollapsed = false;
  bool editorDrawerOpen = true;
  String editorSidebarTab = 'pages';
  bool focusMode = false;
  String libraryStatus = 'loading';
  String? libraryError;

  // Canvas & Thumbnail Images
  ui.Image? canvasImage;
  final Map<int, ui.Image> pageThumbs = {};
  String? _thumbsDocId;
  int _thumbJobGen = 0;

  // High-frequency GPU overlay state (0 widget rebuilds during pen/hover)
  LivePreviewStroke? liveStroke;
  final List<LivePreviewStroke> pendingCommittedStrokes = [];
  int? _activePointerId;
  int overlayVersion = 0;
  Offset? hoverCursorPos;
  double hoverCursorRadius = 4.0;
  bool hoverIsEraser = false;
  bool hoverIsLaser = false;

  MiNoteController() {
    final dataDir = _resolveDataDir();
    _ffi = MiNoteFfi.open(dataDir);
    _applySnapshot(_ffi.dispatch({'cmd': 'get_state'}));
    _pollTimer = Timer.periodic(const Duration(milliseconds: 16), (_) {
      if (activeDocId != null && !activeIsTextDoc && liveStroke == null) {
        if (_ffi.pollPdf()) {
          requestCanvasRender();
          if (inEditor) {
            _scheduleThumbnails(immediate: false);
          }
        }
        _pollAsyncRenderedFrame();
      }
    });
    _autosaveTimer = Timer.periodic(const Duration(seconds: 15), (_) {
      if (activeDocId != null && liveStroke == null && pendingCommittedStrokes.isEmpty) {
        _ffi.dispatch({'cmd': 'save_all_quiet'});
      }
    });
  }

  static String _resolveDataDir() {
    final envDir = Platform.environment['MINOTE_DATA_DIR'];
    if (envDir != null && envDir.trim().isNotEmpty) return envDir;
    final devDir = Directory('J:\\MiNotes\\MiNoteData');
    if (Directory('J:\\MiNotes').existsSync()) return devDir.path;
    return '${File(Platform.resolvedExecutable).parent.path}${Platform.pathSeparator}MiNoteData';
  }

  MiNoteTokens get tokens => MiNoteTokens.of(isDark);

  bool get inEditor => activeDocId != null;

  void dispatch(
    Map<String, dynamic> cmd, {
    bool refreshCanvas = true,
    bool refreshThumbs = false,
  }) {
    try {
      final prevInEditor = inEditor;
      final prevIsDark = isDark;
      final prevThemeMode = themeMode;
      final snap = _ffi.dispatch(cmd);
      _applySnapshot(snap);

      if (refreshThumbs && inEditor && !activeIsTextDoc) {
        _scheduleThumbnails(immediate: true);
      }
      if (refreshCanvas && inEditor && !activeIsTextDoc) {
        requestCanvasRender();
      }

      if (prevInEditor != inEditor || prevIsDark != isDark || prevThemeMode != themeMode) {
        shellNotifier.emit();
      }
      if (inEditor) {
        hudNotifier.emit();
      } else {
        libraryNotifier.emit();
      }
      notifyListeners();
    } catch (e) {
      libraryStatus = 'error';
      libraryError = e.toString();
      libraryNotifier.emit();
      notifyListeners();
    }
  }

  void _applySnapshot(Map<String, dynamic> s) {
    if (s.isEmpty) return;
    themeMode = s['theme_mode'] as String? ?? 'dark';
    isDark = s['is_dark'] as bool? ?? true;
    libraryFilter = s['library_filter'] as String? ?? 'all';
    activeFolderId = s['active_folder_id'] as String? ?? '';
    searchQuery = s['search_query'] as String? ?? '';

    folders = ((s['folders'] as List?) ?? const [])
        .map((e) => FolderModel.fromJson(e as Map<String, dynamic>))
        .toList();
    documents = ((s['documents'] as List?) ?? const [])
        .map((e) => DocCardModel.fromJson(e as Map<String, dynamic>))
        .toList();
    openTabs = ((s['open_tabs'] as List?) ?? const [])
        .map((e) => TabModel.fromJson(e as Map<String, dynamic>))
        .toList();

    final prevDoc = activeDocId;
    activeDocId = s['active_doc_id'] as String?;
    activeDocTitle = s['active_doc_title'] as String? ?? '';
    activeIsPdf = s['active_is_pdf'] as bool? ?? false;
    activeIsTextDoc = s['active_is_text_doc'] as bool? ?? false;
    textDocBody = s['text_doc_body'] as String? ?? '';
    activeTool = s['active_tool'] as String? ?? 'fountain';
    activeColorIndex = (s['active_color_index'] as num?)?.toInt() ?? 1;
    strokeWidthPt = (s['stroke_width_pt'] as num?)?.toDouble() ?? 3.0;
    canUndo = s['can_undo'] as bool? ?? false;
    canRedo = s['can_redo'] as bool? ?? false;
    rulerVisible = s['ruler_visible'] as bool? ?? false;
    zoomPercent = (s['zoom_percent'] as num?)?.toInt() ?? 100;
    currentPage = (s['current_page'] as num?)?.toInt() ?? 0;
    pageCount = (s['page_count'] as num?)?.toInt() ?? 1;
    layoutMode = s['layout_mode'] as String? ?? 'continuous';
    showGaps = s['show_gaps'] as bool? ?? true;
    readingMode = s['reading_mode'] as String? ?? 'original';

    pagesMeta = ((s['pages_meta'] as List?) ?? const [])
        .map((e) => PageMetaModel.fromJson(e as Map<String, dynamic>))
        .toList();
    outline = ((s['outline'] as List?) ?? const [])
        .map((e) => OutlineModel.fromJson(e as Map<String, dynamic>))
        .toList();
    searchHits = ((s['search_hits'] as List?) ?? const [])
        .map((e) => SearchHitModel.fromJson(e as Map<String, dynamic>))
        .toList();

    penBackend = s['pen_backend'] as String? ?? 'auto';
    pressureGamma = (s['pressure_gamma'] as num?)?.toDouble() ?? 1.0;
    palmRejection = s['palm_rejection'] as bool? ?? true;
    strokePrediction = s['stroke_prediction'] as bool? ?? true;
    smoothingStrength = (s['smoothing_strength'] as num?)?.toDouble() ?? 0.55;
    barrelAction = s['barrel_action'] as String? ?? 'eraser';
    activeShapeKind = s['active_shape_kind'] as String? ?? 'rectangle';
    shapeFillEnabled = s['shape_fill_enabled'] as bool? ?? false;
    windowsInkAvailable = s['windows_ink_available'] as bool? ?? true;
    wintabDetected = s['wintab_detected'] as bool? ?? false;
    livePenPressure = (s['live_pen_pressure'] as num?)?.toDouble() ?? 0.0;
    livePenTiltX = (s['live_pen_tilt_x'] as num?)?.toDouble() ?? 0.0;
    livePenTiltY = (s['live_pen_tilt_y'] as num?)?.toDouble() ?? 0.0;
    livePenHover = s['live_pen_hover'] as bool? ?? false;
    statusMessage = s['status_message'] as String? ?? 'Ready';

    libraryStatus = documents.isEmpty ? 'empty' : 'success';
    libraryError = null;

    if (activeDocId != prevDoc) {
      _lastCanvasW = 0.0;
      _lastCanvasH = 0.0;
      liveStroke?.dispose();
      liveStroke = null;
      for (final s in pendingCommittedStrokes) {
        s.dispose();
      }
      pendingCommittedStrokes.clear();
      _resizeDebounceTimer?.cancel();
      _thumbDelayTimer?.cancel();
      _thumbJobGen++;
      if (activeDocId != null) {
        requestCanvasRender();
        // Defer thumbnail batch until after AnimatedSwitcher 220ms transition completes
        _scheduleThumbnails(immediate: false);
      } else {
        updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
        canvasImage?.dispose();
    liveStroke?.dispose();
    for (final s in pendingCommittedStrokes) {
      s.dispose();
    }
    pendingCommittedStrokes.clear();
        canvasImage = null;
        canvasNotifier.emit();
      }
    }
  }

  void _applyHud(Map<String, dynamic> h) {
    if (h.isEmpty) return;
    final prevUndo = canUndo;
    final prevRedo = canRedo;
    final prevZoom = zoomPercent;
    final prevPage = currentPage;
    final prevCount = pageCount;

    canUndo = h['can_undo'] as bool? ?? canUndo;
    canRedo = h['can_redo'] as bool? ?? canRedo;
    rulerVisible = h['ruler_visible'] as bool? ?? rulerVisible;
    zoomPercent = (h['zoom_percent'] as num?)?.toInt() ?? zoomPercent;
    currentPage = (h['current_page'] as num?)?.toInt() ?? currentPage;
    pageCount = (h['page_count'] as num?)?.toInt() ?? pageCount;
    activeTool = h['active_tool'] as String? ?? activeTool;
    activeColorIndex = (h['active_color_index'] as num?)?.toInt() ?? activeColorIndex;
    strokeWidthPt = (h['stroke_width_pt'] as num?)?.toDouble() ?? strokeWidthPt;
    livePenPressure = (h['live_pen_pressure'] as num?)?.toDouble() ?? livePenPressure;
    livePenTiltX = (h['live_pen_tilt_x'] as num?)?.toDouble() ?? livePenTiltX;
    livePenTiltY = (h['live_pen_tilt_y'] as num?)?.toDouble() ?? livePenTiltY;
    livePenHover = h['live_pen_hover'] as bool? ?? livePenHover;

    if (prevUndo != canUndo ||
        prevRedo != canRedo ||
        prevZoom != zoomPercent ||
        prevPage != currentPage ||
        prevCount != pageCount) {
      hudNotifier.emit();
    }
  }

  void toggleSidebar() {
    sidebarCollapsed = !sidebarCollapsed;
    libraryNotifier.emit();
  }

  void toggleEditorDrawer() {
    editorDrawerOpen = !editorDrawerOpen;
    hudNotifier.emit();
  }

  void setEditorSidebarTab(String tab) {
    editorSidebarTab = tab;
    if (!editorDrawerOpen) editorDrawerOpen = true;
    hudNotifier.emit();
  }

  void toggleFocusMode() {
    focusMode = !focusMode;
    hudNotifier.emit();
  }

  double _lastDpiScale = 1.0;

  void setDpiScale(double dpr) {
    if (_disposed || !inEditor || activeIsTextDoc) return;
    final clamped = dpr.clamp(1.0, 3.0);
    if ((_lastDpiScale - clamped).abs() < 0.01) return;
    _lastDpiScale = clamped;
    _ffi.dispatch({'cmd': 'set_dpi_scale', 'dpi_scale': clamped});
    requestCanvasRender();
  }

  void resizeCanvas(double w, double h) {
    if (_disposed || !inEditor || activeIsTextDoc) return;
    if ((_lastCanvasW - w).abs() < 0.5 && (_lastCanvasH - h).abs() < 0.5) return;

    final firstMeasure = _lastCanvasW <= 0.0;
    _lastCanvasW = w;
    _lastCanvasH = h;

    if (firstMeasure) {
      if (_ffi.resizeCanvas(w, h)) {
        _applyHud(_ffi.getHud());
        requestCanvasRender();
      }
      return;
    }

    // Coalesce intermediate frames during 220ms drawer/window animations so slides stay 60-144 FPS
    _resizeDebounceTimer?.cancel();
    _resizeDebounceTimer = Timer(const Duration(milliseconds: 36), () {
      if (_disposed || !inEditor || activeIsTextDoc) return;
      if (_ffi.resizeCanvas(_lastCanvasW, _lastCanvasH)) {
        _applyHud(_ffi.getHud());
        requestCanvasRender();
      }
    });
  }

  void _scheduleOverlayEmit() {
    overlayVersion++;
    if (_overlayScheduled || _disposed) return;
    _overlayScheduled = true;
    SchedulerBinding.instance.scheduleFrameCallback((_) {
      _overlayScheduled = false;
      if (!_disposed) {
        overlayNotifier.emit();
      }
    });
  }

  void clearHoverCursor() {
    if (hoverCursorPos != null) {
      hoverCursorPos = null;
      _scheduleOverlayEmit();
    }
  }

  void handlePointer(int kindCode, PointerEvent event) {
    final pRange = (event.pressureMax - event.pressureMin).abs();
    final normPressure = event.kind == PointerDeviceKind.mouse
        ? 0.68
        : (pRange > 1e-4 ? ((event.pressure - event.pressureMin) / pRange).clamp(0.05, 1.0) : 0.7);
    final tiltX = math.sin(event.tilt) * math.cos(event.orientation);
    final tiltY = math.sin(event.tilt) * math.sin(event.orientation);
    final isPen = event.kind == PointerDeviceKind.stylus ||
        event.kind == PointerDeviceKind.invertedStylus;
    final ptrKind = isPen ? 1 : (event.kind == PointerDeviceKind.touch ? 2 : 0);
    final barrel = (event.buttons & kSecondaryStylusButton) != 0;
    final eraser = event.kind == PointerDeviceKind.invertedStylus ||
        activeTool == 'partial_eraser' ||
        activeTool == 'whole_eraser';

    // Update GPU hover/cursor overlay without triggering CPU canvas render
    hoverCursorPos = event.localPosition;
    hoverIsEraser = eraser || (barrel && barrelAction == 'eraser');
    hoverIsLaser = activeTool == 'laser';
    hoverCursorRadius = hoverIsEraser
        ? 12.0
        : (strokeWidthPt * (zoomPercent / 100.0) * 0.65).clamp(3.0, 26.0);

    if (kindCode == 3) {
      livePenHover = isPen;
      livePenTiltX = tiltX;
      livePenTiltY = tiltY;
      _scheduleOverlayEmit();
      return;
    }

    if (kindCode == 0) {
      if (_activePointerId != null && _activePointerId != event.pointer) {
        // Force-close previous unclosed stroke so multi-pointer / missed-up never bridges strokes
        if (liveStroke != null) {
          pendingCommittedStrokes.add(liveStroke!);
          liveStroke = null;
          _scheduleOverlayEmit();
        }
        _ffi.penInput(
          kindCode: 2,
          x: event.localPosition.dx,
          y: event.localPosition.dy,
          pressure: normPressure,
          tiltX: tiltX,
          tiltY: tiltY,
          hover: false,
          barrel: barrel,
          eraser: eraser,
          pointerKind: ptrKind,
          timestampUs: event.timeStamp.inMicroseconds,
        );
      }
      _activePointerId = event.pointer;
      livePenPressure = normPressure;
      livePenTiltX = tiltX;
      livePenTiltY = tiltY;
      livePenHover = false;
      final barrelOverridesInk = barrel && barrelAction != 'none';
      if (_isInkTool(activeTool) && !eraser && !barrelOverridesInk) {
        liveStroke = LivePreviewStroke(
          start: event.localPosition,
          color: kInkPalette[activeColorIndex],
          width: strokeWidthPt * (zoomPercent / 100.0) * (activeTool == 'highlighter' ? 4.2 : 1.0),
          isHighlighter: activeTool == 'highlighter',
        );
        _scheduleOverlayEmit();
      }
    } else if (kindCode == 1) {
      if (_activePointerId != event.pointer || event.buttons == 0) {
        return;
      }
      final prevP = livePenPressure;
      livePenPressure = normPressure;
      livePenTiltX = tiltX;
      livePenTiltY = tiltY;
      if (liveStroke != null) {
        final moved = liveStroke!.addPoint(event.localPosition);
        if (!moved && !isPen && (normPressure - prevP).abs() < 0.01) {
          return;
        }
        _scheduleOverlayEmit();
      }
    } else if (kindCode == 2) {
      if (_activePointerId != null && _activePointerId != event.pointer) {
        return;
      }
      _activePointerId = null;
      // Keep finished stroke in GPU overlay until the decoded canvasImage includes it.
      if (liveStroke != null) {
        pendingCommittedStrokes.add(liveStroke!);
        liveStroke = null;
        _scheduleOverlayEmit();
      }
    }

    final dirty = _ffi.penInput(
      kindCode: kindCode,
      x: event.localPosition.dx,
      y: event.localPosition.dy,
      pressure: normPressure,
      tiltX: tiltX,
      tiltY: tiltY,
      hover: false,
      barrel: barrel,
      eraser: eraser,
      pointerKind: ptrKind,
      timestampUs: event.timeStamp.inMicroseconds,
    );

    if (kindCode == 0 && barrel && barrelAction == 'color_cycle') {
      _applyHud(_ffi.getHud());
    }

    if ((kindCode == 0 || kindCode == 1) && liveStroke != null) {
      liveStroke!.updateFromModeled(_ffi.getLiveStrokePoints());
      _scheduleOverlayEmit();
    }

    if (kindCode == 2) {
      _applyHud(_ffi.getHud());
      requestCanvasRender();
      final pageToRefresh = currentPage;
      _thumbSingleTimer?.cancel();
      _thumbSingleTimer = Timer(const Duration(milliseconds: 1500), () {
        if (!_disposed && inEditor && !activeIsTextDoc && liveStroke == null) {
          _refreshPageThumb(pageToRefresh);
        }
      });
    } else if (dirty && liveStroke == null) {
      requestCanvasRender();
    }
  }

  void handleScroll(double dx, double dy, bool ctrl, Offset pos) {
    if (_ffi.scroll(dx: dx, dy: dy, ctrl: ctrl, x: pos.dx, y: pos.dy)) {
      _applyHud(_ffi.getHud());
      requestCanvasRender();
    }
  }

  bool _isInkTool(String t) =>
      t == 'fountain' ||
      t == 'ballpoint' ||
      t == 'pencil' ||
      t == 'brush' ||
      t == 'highlighter';

  void ensureHwPenAttached() {
    if (_hwndAttached || !Platform.isWindows) return;
    final hwnd = Win32WindowControls.activeHwnd();
    if (hwnd != 0) {
      _ffi.attachHwnd(hwnd);
      _hwndAttached = true;
    }
  }

  void updateCanvasBounds(double x, double y, double w, double h) {
    if ((_boundX - x).abs() < 0.5 &&
        (_boundY - y).abs() < 0.5 &&
        (_boundW - w).abs() < 0.5 &&
        (_boundH - h).abs() < 0.5) {
      return;
    }
    _boundX = x;
    _boundY = y;
    _boundW = w;
    _boundH = h;
    _ffi.setCanvasBounds(x, y, w, h);
  }

  void requestCanvasRender() {
    if (_disposed) return;
    final gen = _ffi.requestRenderAsync();
    if (gen > 0 && pendingCommittedStrokes.isNotEmpty) {
      for (final s in pendingCommittedStrokes) {
        s.committedAtGen ??= gen;
      }
    }
    _pollAsyncRenderedFrame();
    SchedulerBinding.instance.scheduleFrameCallback((_) {
      if (!_disposed) {
        _pollAsyncRenderedFrame();
      }
    });
  }

  void _pollAsyncRenderedFrame() {
    if (_disposed || _rendering || liveStroke != null) return;
    final buf = _ffi.pollRenderedFrame();
    if (buf == null) return;
    _rendering = true;
    ui.decodeImageFromPixels(
      buf.rgba,
      buf.width,
      buf.height,
      ui.PixelFormat.rgba8888,
      (img) {
        if (_disposed) {
          img.dispose();
          return;
        }
        final old = canvasImage;
        canvasImage = img;
        old?.dispose();
        _rendering = false;
        if (pendingCommittedStrokes.isNotEmpty) {
          final before = pendingCommittedStrokes.length;
          pendingCommittedStrokes.removeWhere((s) {
            final done = s.committedAtGen != null && s.committedAtGen! <= buf.generation;
            if (done) {
              s.dispose();
            }
            return done;
          });
          if (pendingCommittedStrokes.length != before) {
            overlayVersion++;
            overlayNotifier.emit();
          }
        }
        canvasNotifier.emit();
        _pollAsyncRenderedFrame();
      },
    );
  }

  void _scheduleThumbnails({required bool immediate}) {
    _thumbDelayTimer?.cancel();
    final gen = ++_thumbJobGen;
    if (immediate) {
      unawaited(_runThumbBatch(gen));
      return;
    }
    _thumbDelayTimer = Timer(const Duration(milliseconds: 240), () {
      if (!_disposed && gen == _thumbJobGen && inEditor && !activeIsTextDoc) {
        unawaited(_runThumbBatch(gen));
      }
    });
  }

  Future<void> _runThumbBatch(int gen) async {
    if (_thumbsDocId != activeDocId) {
      for (final img in pageThumbs.values) {
        img.dispose();
      }
      pageThumbs.clear();
      _thumbsDocId = activeDocId;
    }

    final limit = math.min(pageCount, 32);
    // Prioritize current page first, then load in small chunks across frames
    final order = <int>[
      if (currentPage >= 0 && currentPage < limit) currentPage,
      for (var i = 0; i < limit; i++)
        if (i != currentPage) i,
    ];

    var countInBatch = 0;
    for (final pageIdx in order) {
      if (_disposed || gen != _thumbJobGen || !inEditor) return;
      _refreshPageThumb(pageIdx, notifyImmediately: false);
      countInBatch++;
      if (countInBatch >= 4) {
        countInBatch = 0;
        thumbsNotifier.emit();
        await Future<void>.delayed(Duration.zero);
      }
    }
    if (!_disposed && gen == _thumbJobGen) {
      thumbsNotifier.emit();
    }
  }

  void _refreshPageThumb(int pageIndex, {bool notifyImmediately = true}) {
    if (_disposed) return;
    const w = 112;
    const h = 140;
    final bytes = _ffi.renderThumbnail(pageIndex, w, h);
    if (bytes == null) return;
    ui.decodeImageFromPixels(bytes, w, h, ui.PixelFormat.rgba8888, (img) {
      if (_disposed) {
        img.dispose();
        return;
      }
      final old = pageThumbs[pageIndex];
      pageThumbs[pageIndex] = img;
      old?.dispose();
      if (notifyImmediately) {
        thumbsNotifier.emit();
      }
    });
  }

  @override
  void dispose() {
    _disposed = true;
    _pollTimer?.cancel();
    _autosaveTimer?.cancel();
    _resizeDebounceTimer?.cancel();
    _thumbDelayTimer?.cancel();
    _thumbSingleTimer?.cancel();
    canvasImage?.dispose();
    liveStroke?.dispose();
    for (final s in pendingCommittedStrokes) {
      s.dispose();
    }
    pendingCommittedStrokes.clear();
    for (final img in pageThumbs.values) {
      img.dispose();
    }
    shellNotifier.dispose();
    libraryNotifier.dispose();
    hudNotifier.dispose();
    canvasNotifier.dispose();
    overlayNotifier.dispose();
    thumbsNotifier.dispose();
    _ffi.dispose();
    super.dispose();
  }
}
