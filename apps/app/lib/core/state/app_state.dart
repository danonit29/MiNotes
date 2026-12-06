import 'dart:async';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';

import '../bridge/minote_ffi.dart';
import '../theme/design_tokens.dart';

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
  final List<Offset> points;
  final Color color;
  final double width;
  final bool isHighlighter;
  const LivePreviewStroke({
    required this.points,
    required this.color,
    required this.width,
    required this.isHighlighter,
  });
}

class MiNoteController extends ChangeNotifier {
  late final MiNoteFfi _ffi;
  Timer? _pollTimer;
  Timer? _autosaveTimer;
  bool _rendering = false;
  bool _pendingRedraw = false;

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
  bool windowsInkAvailable = true;
  bool wintabDetected = false;
  double livePenPressure = 0.0;
  double livePenTiltX = 0.0;
  double livePenTiltY = 0.0;
  bool livePenHover = false;
  String statusMessage = 'Ready';

  // Local UI Animation & Shell State
  bool sidebarCollapsed = false;
  bool editorDrawerOpen = true;
  String editorSidebarTab = 'pages'; // pages | bookmarks | outline | search
  bool focusMode = false;
  String libraryStatus = 'loading'; // loading | empty | success | error
  String? libraryError;

  // Canvas & Thumbnail Images
  ui.Image? canvasImage;
  final Map<int, ui.Image> pageThumbs = {};
  String? _thumbsDocId;
  LivePreviewStroke? liveStroke;
  final List<Offset> _livePoints = [];

  MiNoteController() {
    final dataDir = _resolveDataDir();
    _ffi = MiNoteFfi.open(dataDir);
    _applySnapshot(_ffi.dispatch({'cmd': 'get_state'}));
    _pollTimer = Timer.periodic(const Duration(milliseconds: 16), (_) {
      if (activeDocId != null && !activeIsTextDoc && _ffi.pollPdf()) {
        requestCanvasRender();
      }
    });
    _autosaveTimer = Timer.periodic(const Duration(seconds: 15), (_) {
      _ffi.dispatch({'cmd': 'save_all'});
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

  void dispatch(Map<String, dynamic> cmd, {bool refreshCanvas = true, bool refreshThumbs = false}) {
    try {
      final snap = _ffi.dispatch(cmd);
      _applySnapshot(snap);
      if (refreshThumbs) {
        _refreshThumbnails();
      }
      if (refreshCanvas && inEditor && !activeIsTextDoc) {
        requestCanvasRender();
      }
      notifyListeners();
    } catch (e) {
      libraryStatus = 'error';
      libraryError = e.toString();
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
      if (activeDocId != null) {
        _refreshThumbnails();
        requestCanvasRender();
      } else {
        canvasImage?.dispose();
        canvasImage = null;
      }
    }
  }

  void toggleSidebar() {
    sidebarCollapsed = !sidebarCollapsed;
    notifyListeners();
  }

  void toggleEditorDrawer() {
    editorDrawerOpen = !editorDrawerOpen;
    notifyListeners();
  }

  void setEditorSidebarTab(String tab) {
    editorSidebarTab = tab;
    if (!editorDrawerOpen) editorDrawerOpen = true;
    notifyListeners();
  }

  void toggleFocusMode() {
    focusMode = !focusMode;
    notifyListeners();
  }

  void resizeCanvas(double w, double h) {
    if (_ffi.resizeCanvas(w, h)) {
      requestCanvasRender();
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
    final eraser = event.kind == PointerDeviceKind.invertedStylus;

    if (kindCode == 0) {
      livePenPressure = normPressure;
      livePenTiltX = tiltX;
      livePenTiltY = tiltY;
      livePenHover = false;
      if (_isInkTool(activeTool) && !eraser && !barrel) {
        _livePoints
          ..clear()
          ..add(event.localPosition);
        liveStroke = LivePreviewStroke(
          points: List.unmodifiable(_livePoints),
          color: kInkPalette[activeColorIndex],
          width: strokeWidthPt * (zoomPercent / 100.0) * (activeTool == 'highlighter' ? 4.2 : 1.0),
          isHighlighter: activeTool == 'highlighter',
        );
      }
    } else if (kindCode == 1) {
      livePenPressure = normPressure;
      livePenTiltX = tiltX;
      livePenTiltY = tiltY;
      if (liveStroke != null) {
        _livePoints.add(event.localPosition);
        liveStroke = LivePreviewStroke(
          points: List.unmodifiable(_livePoints),
          color: liveStroke!.color,
          width: liveStroke!.width,
          isHighlighter: liveStroke!.isHighlighter,
        );
        notifyListeners();
      }
    } else if (kindCode == 2) {
      _livePoints.clear();
      liveStroke = null;
    } else if (kindCode == 3 && isPen) {
      livePenHover = true;
      livePenTiltX = tiltX;
      livePenTiltY = tiltY;
    }

    final dirty = _ffi.penInput(
      kindCode: kindCode,
      x: event.localPosition.dx,
      y: event.localPosition.dy,
      pressure: normPressure,
      tiltX: tiltX,
      tiltY: tiltY,
      hover: kindCode == 3,
      barrel: barrel,
      eraser: eraser,
      pointerKind: ptrKind,
      timestampUs: event.timeStamp.inMicroseconds,
    );

    if (kindCode == 2) {
      _applySnapshot(_ffi.dispatch({'cmd': 'get_state'}));
      _refreshPageThumb(currentPage);
      requestCanvasRender();
      notifyListeners();
    } else if (dirty && liveStroke == null) {
      requestCanvasRender();
    }
  }

  void handleScroll(double dx, double dy, bool ctrl, Offset pos) {
    if (_ffi.scroll(dx: dx, dy: dy, ctrl: ctrl, x: pos.dx, y: pos.dy)) {
      _applySnapshot(_ffi.dispatch({'cmd': 'get_state'}));
      requestCanvasRender();
      notifyListeners();
    }
  }

  bool _isInkTool(String t) =>
      t == 'fountain' ||
      t == 'ballpoint' ||
      t == 'pencil' ||
      t == 'brush' ||
      t == 'highlighter';

  void requestCanvasRender() {
    if (_rendering) {
      _pendingRedraw = true;
      return;
    }
    _rendering = true;
    final buf = _ffi.renderFrame();
    if (buf == null) {
      _rendering = false;
      return;
    }
    ui.decodeImageFromPixels(
      buf.rgba,
      buf.width,
      buf.height,
      ui.PixelFormat.rgba8888,
      (img) {
        final old = canvasImage;
        canvasImage = img;
        old?.dispose();
        _rendering = false;
        notifyListeners();
        if (_pendingRedraw) {
          _pendingRedraw = false;
          requestCanvasRender();
        }
      },
    );
  }

  void _refreshThumbnails() {
    if (_thumbsDocId != activeDocId) {
      for (final img in pageThumbs.values) {
        img.dispose();
      }
      pageThumbs.clear();
      _thumbsDocId = activeDocId;
    }
    final limit = math.min(pageCount, 32);
    for (var i = 0; i < limit; i++) {
      _refreshPageThumb(i);
    }
  }

  void _refreshPageThumb(int pageIndex) {
    const w = 112;
    const h = 140;
    final bytes = _ffi.renderThumbnail(pageIndex, w, h);
    if (bytes == null) return;
    ui.decodeImageFromPixels(bytes, w, h, ui.PixelFormat.rgba8888, (img) {
      final old = pageThumbs[pageIndex];
      pageThumbs[pageIndex] = img;
      old?.dispose();
      notifyListeners();
    });
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _autosaveTimer?.cancel();
    canvasImage?.dispose();
    for (final img in pageThumbs.values) {
      img.dispose();
    }
    _ffi.dispose();
    super.dispose();
  }
}
