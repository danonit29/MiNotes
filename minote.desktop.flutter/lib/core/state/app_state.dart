import 'dart:async';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../bridge/minote_ffi.dart';
import '../bridge/win32_window.dart';
import '../theme/design_tokens.dart';

part 'pdf_models.dart';
part 'pen_state.dart';
part 'ux_metrics.dart';

class MiNoteController extends ChangeNotifier {
  final UxMetricsCollector metrics = UxMetricsCollector();
  late final MiNoteFfi _ffi;
  Ticker? _vsyncTicker;
  int _activeAsyncRenderGen = 0;
  DateTime _pdfWatchUntil = DateTime.now().add(const Duration(seconds: 4));
  Stopwatch? _pendingZoomWatch;
  Timer? _autosaveTimer;
  Timer? _resizeDebounceTimer;
  Timer? _textDocSyncTimer;
  Timer? _thumbDelayTimer;
  Timer? _thumbSingleTimer;
  String? _pendingTextDocId;
  String? _pendingTextDocBody;
  bool _rendering = false;
  bool _overlayScheduled = false;
  bool _disposed = false;
  bool _hwndAttached = false;
  bool _windowFocused = true;
  double _pendingPanDx = 0.0;
  double _pendingPanDy = 0.0;
  int _pendingZoomSteps = 0;
  Offset _pendingScrollPos = Offset.zero;
  bool _hasPendingPan = false;
  DateTime _suppressAutosaveUntil = DateTime.fromMillisecondsSinceEpoch(0);
  final Map<String, UndoHistoryController> _textDocUndoCtrls = {};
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
  final UiChannel textEditorNotifier = UiChannel();
  final UiChannel toastNotifier = UiChannel();
  final UiChannel exportMenuNotifier = UiChannel();

  // Engine Snapshot Fields
  bool isDark = true;
  String themeMode = 'dark';
  String libraryFilter = 'all';
  String activeFolderId = '';
  String searchQuery = '';
  List<FolderModel> folders = const [];
  List<DocCardModel> documents = const [];
  List<TreeDocModel> treeDocs = const [];
  List<TabModel> openTabs = const [];
  String? activeDocId;
  String activeDocTitle = '';
  bool activeIsPdf = false;
  bool activeIsTextDoc = false;
  String textDocBody = '';
  String activeTool = 'ballpoint';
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
  bool drawAndHoldEnabled = true;
  int drawAndHoldMs = 500;
  bool autoFixShapesOnLift = false;
  String barrelAction = 'eraser';
  String activeShapeKind = 'rectangle';
  String activeShapeStyle = 'solid';
  bool shapeFillEnabled = false;
  double eraserRadiusPt = 13.0;
  bool straightHighlighter = true;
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
  int statusSeq = 0;
  bool statusIsError = false;

  // Local UI Animation & Shell State
  bool sidebarCollapsed = false;
  bool editorDrawerOpen = true;
  String editorSidebarTab = 'pages';
  bool focusMode = false;
  bool readOnly = false;
  bool subBarCollapsed = false;
  EditingTextModel? editingText;
  EditingTextModel? selectedLassoText;
  EditingTextModel? copiedTextBox;
  int _pasteCascadeSteps = 0;
  String libraryStatus = 'loading';
  String? libraryError;

  // Canvas & Thumbnail Images
  ui.Image? canvasImage;
  PageScreenXform? _snapAnchor;
  double gpuPreviewDx = 0.0;
  double gpuPreviewDy = 0.0;
  double gpuPreviewScale = 1.0;
  double gpuPreviewOverscanX = 0.0;
  double gpuPreviewOverscanY = 0.0;
  List<double>? _latestHudEditRect;
  final Map<int, List<double>> _pendingEditRects = {};
  final Map<int, ui.Image> pageThumbs = {};
  final Map<String, int> _coverThumbRevs = {};
  String? _thumbsDocId;
  int _thumbJobGen = 0;

  // High-frequency GPU overlay state (0 widget rebuilds during pen/hover)
  LivePreviewStroke? liveStroke;
  final List<LivePreviewStroke> pendingCommittedStrokes = [];
  int? _activePointerId;
  Timer? _holdSnapTimer;
  Timer? _snapPulseTimer;
  Offset? _strokeStartPos;
  Offset? _lastHoldCheckPos;
  Offset? _readOnlyPanPos;
  double _totalTravelPx = 0.0;
  bool _straightSnapped = false;
  int overlayVersion = 0;
  bool _overlayNeedsLivePoints = false;
  Offset? hoverCursorPos;
  double hoverCursorRadius = 4.0;
  bool hoverIsEraser = false;
  bool hoverIsLaser = false;

  MiNoteController() {
    final dataDir = _resolveDataDir();
    _ffi = MiNoteFfi.open(dataDir);
    _applySnapshot(_ffi.dispatch({'cmd': 'get_state'}));
    _vsyncTicker = Ticker(_onVsyncTick);
    _syncVsyncTicker();
    _autosaveTimer = Timer.periodic(const Duration(seconds: 15), (_) {
      if (_windowFocused &&
          DateTime.now().isAfter(_suppressAutosaveUntil) &&
          activeDocId != null &&
          liveStroke == null &&
          pendingCommittedStrokes.isEmpty) {
        flushPendingTextDocBody();
        _ffi.dispatch({'cmd': 'save_all_quiet'});
      }
    });
  }

  void _armPdfWatch([Duration duration = const Duration(milliseconds: 1600)]) {
    final target = DateTime.now().add(duration);
    if (target.isAfter(_pdfWatchUntil)) {
      _pdfWatchUntil = target;
    }
    _syncVsyncTicker();
  }

  void _syncVsyncTicker() {
    final ticker = _vsyncTicker;
    if (ticker == null || _disposed) return;
    final hasWork = _windowFocused &&
        (_activeAsyncRenderGen > 0 ||
            _rendering ||
            _hasPendingPan ||
            _pendingZoomSteps != 0 ||
            DateTime.now().isBefore(_pdfWatchUntil));
    if (hasWork) {
      if (!ticker.isActive) {
        ticker.start();
      }
    } else if (ticker.isActive) {
      ticker.stop();
    }
  }

  void _flushPendingScroll() {
    if (!_hasPendingPan && _pendingZoomSteps == 0) return;
    final doPan = _hasPendingPan;
    final panDx = _pendingPanDx;
    final panDy = _pendingPanDy;
    final zoomSteps = _pendingZoomSteps;
    final pos = _pendingScrollPos;
    _hasPendingPan = false;
    _pendingPanDx = 0.0;
    _pendingPanDy = 0.0;
    _pendingZoomSteps = 0;
    if (_disposed || !inEditor || activeIsTextDoc) return;

    var anyChanged = false;
    if (doPan && (panDx != 0.0 || panDy != 0.0)) {
      if (_ffi.scroll(dx: panDx, dy: panDy, ctrl: false, x: pos.dx, y: pos.dy)) {
        anyChanged = true;
      }
    }
    if (zoomSteps != 0) {
      final dy = zoomSteps > 0 ? -120.0 : 120.0;
      final steps = zoomSteps.abs().clamp(1, 8);
      for (var i = 0; i < steps; i++) {
        if (_ffi.scroll(dx: 0.0, dy: dy, ctrl: true, x: pos.dx, y: pos.dy)) {
          anyChanged = true;
        }
      }
      _pendingZoomWatch ??= Stopwatch()..start();
      _pendingZoomWatch!.reset();
      _pendingZoomWatch!.start();
    }
    if (anyChanged) {
      _armPdfWatch();
      _applyHud(_ffi.getHud());
      _updateGpuPreviewTransform();
      canvasNotifier.emit();
      requestCanvasRender();
    }
  }

  void _updateGpuPreviewTransform() {
    final anchor = _snapAnchor;
    if (canvasImage == null || anchor == null || !inEditor || activeIsTextDoc || anchor.scale <= 1e-4) {
      gpuPreviewDx = 0.0;
      gpuPreviewDy = 0.0;
      gpuPreviewScale = 1.0;
      return;
    }
    final nowXform = _ffi.getPageScreenXform(anchor.pageIndex);
    if (nowXform == null) {
      gpuPreviewDx = 0.0;
      gpuPreviewDy = 0.0;
      gpuPreviewScale = 1.0;
      return;
    }
    final ratio = nowXform.scale / anchor.scale;
    gpuPreviewScale = ratio;
    gpuPreviewDx = nowXform.originX - anchor.originX * ratio;
    gpuPreviewDy = nowXform.originY - anchor.originY * ratio;
  }

  void _onVsyncTick(Duration _) {
    if (_disposed || !_windowFocused) {
      _syncVsyncTicker();
      return;
    }
    _flushPendingScroll();
    if (activeDocId != null && !activeIsTextDoc && liveStroke == null) {
      if (_ffi.pollPdf()) {
        _armPdfWatch();
        requestCanvasRender();
        if (inEditor) {
          _scheduleThumbnails(immediate: false);
        }
      }
      _pollAsyncRenderedFrame();
    } else if (activeDocId == null && _ffi.pollPdf()) {
      _armPdfWatch(const Duration(seconds: 3));
      _applySnapshot(_ffi.dispatch({'cmd': 'get_state'}));
      libraryNotifier.emit();
    }
    _syncVsyncTicker();
  }

  void handleAppLifecycleState(AppLifecycleState state) {
    if (_disposed) return;
    final leaving = state == AppLifecycleState.inactive ||
        state == AppLifecycleState.hidden ||
        state == AppLifecycleState.paused;
    if (leaving) {
      if (_windowFocused) {
        _windowFocused = false;
        _holdSnapTimer?.cancel();
        clearHoverCursor();
        if (liveStroke != null) {
          _activePointerId = null;
          _straightSnapped = false;
          liveStroke!.dispose();
          liveStroke = null;
          _scheduleOverlayEmit();
        }
        _syncVsyncTicker();
        if (activeDocId != null) {
          flushPendingTextDocBody();
          _ffi.dispatch({'cmd': 'save_all_quiet'});
        }
      }
    } else if (state == AppLifecycleState.resumed) {
      if (!_windowFocused) {
        _windowFocused = true;
        _suppressAutosaveUntil = DateTime.now().add(const Duration(seconds: 6));
        _syncVsyncTicker();
        if (inEditor && !activeIsTextDoc) {
          _pollAsyncRenderedFrame();
        }
      }
    }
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

  static const Set<String> _commitTextBeforeCommands = {
    'select_tool',
    'select_shape_tool',
    'insert_image',
    'switch_tab',
    'close_tab',
    'go_home',
    'open_document',
    'create_new',
    'undo',
    'redo',
    'delete_selection',
    'insert_blank_page',
    'duplicate_page',
    'export_pdf',
    'export_minote',
    'export_image',
  };

  void requestToggleExportMenu() {
    if (!inEditor) return;
    exportMenuNotifier.emit();
  }

  void exportActiveDocument({
    required String kind,
    String scope = 'current',
    String format = 'png',
    double dpi = 200.0,
    bool useReadingColors = false,
  }) {
    final docId = activeDocId;
    if (docId == null) return;
    commitEditingText();
    flushPendingTextDocBody();
    switch (kind) {
      case 'pdf':
        dispatch({'cmd': 'export_pdf', 'id': docId}, refreshCanvas: false);
      case 'minote':
        dispatch({'cmd': 'export_minote', 'id': docId}, refreshCanvas: false);
      case 'image':
        dispatch(
          {
            'cmd': 'export_image',
            'id': docId,
            'scope': scope,
            'format': format,
            'dpi': dpi,
            'use_reading_colors': useReadingColors,
          },
          refreshCanvas: false,
        );
    }
  }

  void updateTextDocBody(String body) {
    final sw = Stopwatch()..start();
    textDocBody = body;
    _pendingTextDocId = activeDocId;
    _pendingTextDocBody = body;
    _textDocSyncTimer?.cancel();
    _textDocSyncTimer = Timer(const Duration(milliseconds: 200), flushPendingTextDocBody);
    metrics.recordImeK2p(sw.elapsedMicroseconds / 1000.0);
  }

  void flushPendingTextDocBody() {
    _textDocSyncTimer?.cancel();
    _textDocSyncTimer = null;
    final body = _pendingTextDocBody;
    final docId = _pendingTextDocId;
    _pendingTextDocBody = null;
    _pendingTextDocId = null;
    if (_disposed || body == null || docId == null) return;
    if (activeDocId == docId) {
      _ffi.dispatch({'cmd': 'update_text_doc_body', 'body': body});
    }
  }

  void dispatch(
    Map<String, dynamic> cmd, {
    bool refreshCanvas = true,
    bool refreshThumbs = false,
  }) {
    try {
      final cmdName = cmd['cmd'] as String?;
      final opWatch = (cmdName == 'select_tool' ||
              cmdName == 'select_shape_tool' ||
              cmdName == 'open_document')
          ? (Stopwatch()..start())
          : null;
      if (cmdName != 'update_text_doc_body') {
        flushPendingTextDocBody();
      }
      if (editingText != null &&
          cmdName != null &&
          _commitTextBeforeCommands.contains(cmdName)) {
        _ffi.dispatch(_textPayload('commit_text_object', editingText!));
        editingText = null;
        textEditorNotifier.emit();
      }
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

      if (cmdName == 'open_document' ||
          cmdName == 'go_home' ||
          cmdName == 'close_tab' ||
          cmdName == 'create_new' ||
          cmdName == 'go_to_page' ||
          cmdName == 'zoom_fit_page' ||
          cmdName == 'zoom_fit_width' ||
          cmdName == 'toggle_reading_mode') {
        _armPdfWatch(const Duration(seconds: 3));
      }
      if (opWatch != null) {
        final elapsedMs = opWatch.elapsedMicroseconds / 1000.0;
        if (cmdName == 'open_document') {
          metrics.recordTtiDoc(elapsedMs);
        } else {
          metrics.recordToolSwitch(elapsedMs);
        }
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

    final prevDoc = activeDocId;
    final nextActiveDoc = s['active_doc_id'] as String?;
    final hasLibrary = s.containsKey('documents') && s['documents'] != null;
    if (hasLibrary) {
      folders = ((s['folders'] as List?) ?? const [])
          .map((e) => FolderModel.fromJson(e as Map<String, dynamic>))
          .toList();
      documents = ((s['documents'] as List?) ?? const [])
          .map((e) => DocCardModel.fromJson(e as Map<String, dynamic>))
          .toList();
      for (final d in documents) {
        final prevRev = _coverThumbRevs[d.id];
        final justLeftDoc = prevDoc != null && nextActiveDoc == null && d.id == prevDoc;
        if (d.thumbPath != null &&
            ((prevRev != null && prevRev != d.thumbRev) || justLeftDoc)) {
          final provider = FileImage(File(d.thumbPath!));
          provider.evict();
          ResizeImage.resizeIfNeeded(320, null, provider).evict();
          ResizeImage.resizeIfNeeded(96, null, provider).evict();
        }
        _coverThumbRevs[d.id] = d.thumbRev;
      }
      treeDocs = ((s['tree_docs'] as List?) ?? const [])
          .map((e) => TreeDocModel.fromJson(e as Map<String, dynamic>))
          .toList();
      libraryStatus = documents.isEmpty ? 'empty' : 'success';
      libraryError = null;
    }
    openTabs = ((s['open_tabs'] as List?) ?? const [])
        .map((e) => TabModel.fromJson(e as Map<String, dynamic>))
        .toList();
    final openIds = openTabs.map((t) => t.id).toSet();
    _textDocUndoCtrls.removeWhere((id, ctrl) {
      if (id == '__none__' || openIds.contains(id)) return false;
      ctrl.removeListener(_onTextUndoChanged);
      ctrl.dispose();
      return true;
    });

    activeDocId = nextActiveDoc;
    activeDocTitle = s['active_doc_title'] as String? ?? '';
    activeIsPdf = s['active_is_pdf'] as bool? ?? false;
    activeIsTextDoc = s['active_is_text_doc'] as bool? ?? false;
    textDocBody = s['text_doc_body'] as String? ?? '';
    activeTool = s['active_tool'] as String? ?? 'ballpoint';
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
    drawAndHoldEnabled = s['draw_and_hold_enabled'] as bool? ?? true;
    drawAndHoldMs = ((s['draw_and_hold_ms'] as num?)?.toInt() ?? 500).clamp(500, 1000);
    autoFixShapesOnLift = s['auto_fix_shapes_on_lift'] as bool? ?? false;
    barrelAction = s['barrel_action'] as String? ?? 'eraser';
      activeShapeKind = s['active_shape_kind'] as String? ?? 'rectangle';
      activeShapeStyle = s['active_shape_style'] as String? ?? 'solid';
      shapeFillEnabled = s['shape_fill_enabled'] as bool? ?? false;
      eraserRadiusPt = (s['eraser_radius_pt'] as num?)?.toDouble() ?? 13.0;
      straightHighlighter = s['straight_highlighter'] as bool? ?? true;
      windowsInkAvailable = s['windows_ink_available'] as bool? ?? true;
    wintabDetected = s['wintab_detected'] as bool? ?? false;
    livePenPressure = (s['live_pen_pressure'] as num?)?.toDouble() ?? 0.0;
    livePenTiltX = (s['live_pen_tilt_x'] as num?)?.toDouble() ?? 0.0;
    livePenTiltY = (s['live_pen_tilt_y'] as num?)?.toDouble() ?? 0.0;
    livePenHover = s['live_pen_hover'] as bool? ?? false;
    final rawEdit = s['editing_text'];
    editingText = rawEdit is Map<String, dynamic> ? EditingTextModel.fromJson(rawEdit) : null;
    final rawLassoTx = s['selected_text_box'];
    selectedLassoText =
        rawLassoTx is Map<String, dynamic> ? EditingTextModel.fromJson(rawLassoTx) : null;
    textEditorNotifier.emit();
    statusMessage = s['status_message'] as String? ?? 'Ready';
    final nextSeq = (s['status_seq'] as num?)?.toInt() ?? statusSeq;
    final nextIsError = s['status_is_error'] as bool? ?? false;
    if (nextSeq != statusSeq) {
      statusSeq = nextSeq;
      statusIsError = nextIsError;
      toastNotifier.emit();
    }

    if (activeDocId != prevDoc) {
      _hasPendingPan = false;
      _pendingPanDx = 0.0;
      _pendingPanDy = 0.0;
      _pendingZoomSteps = 0;
      _snapAnchor = null;
      gpuPreviewDx = 0.0;
      gpuPreviewDy = 0.0;
      gpuPreviewScale = 1.0;
      gpuPreviewOverscanX = 0.0;
      gpuPreviewOverscanY = 0.0;
      _lastCanvasW = 0.0;
      _lastCanvasH = 0.0;
      _latestHudEditRect = null;
      _pendingEditRects.clear();
      liveStroke?.dispose();
      liveStroke = null;
      for (final st in pendingCommittedStrokes) {
        st.dispose();
      }
      pendingCommittedStrokes.clear();
      _resizeDebounceTimer?.cancel();
      _thumbDelayTimer?.cancel();
      _thumbJobGen++;
      if (activeDocId != null) {
        requestCanvasRender();
        // Defer thumbnail batch until after AnimatedSwitcher transition completes
        _scheduleThumbnails(immediate: false);
      } else {
        updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
        canvasImage?.dispose();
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
    eraserRadiusPt = (h['eraser_radius_pt'] as num?)?.toDouble() ?? eraserRadiusPt;
    activeShapeStyle = h['active_shape_style'] as String? ?? activeShapeStyle;
    straightHighlighter = h['straight_highlighter'] as bool? ?? straightHighlighter;
    livePenPressure = (h['live_pen_pressure'] as num?)?.toDouble() ?? livePenPressure;
    livePenTiltX = (h['live_pen_tilt_x'] as num?)?.toDouble() ?? livePenTiltX;
    livePenTiltY = (h['live_pen_tilt_y'] as num?)?.toDouble() ?? livePenTiltY;
    livePenHover = h['live_pen_hover'] as bool? ?? livePenHover;
    final rawEditRect = h['editing_text_rect'];
    if (editingText != null && rawEditRect is List && rawEditRect.length >= 5) {
      _latestHudEditRect = rawEditRect.map((e) => (e as num).toDouble()).toList();
    } else {
      _latestHudEditRect = null;
    }

    if (prevUndo != canUndo ||
        prevRedo != canRedo ||
        prevZoom != zoomPercent ||
        prevPage != currentPage ||
        prevCount != pageCount) {
      hudNotifier.emit();
    }
  }

  void _onTextUndoChanged() {
    if (!_disposed) hudNotifier.emit();
  }

  UndoHistoryController get textDocUndoController => _textDocUndoCtrls.putIfAbsent(
        activeDocId ?? '__none__',
        () => UndoHistoryController()..addListener(_onTextUndoChanged),
      );

  bool get effectiveCanUndo =>
      activeIsTextDoc ? textDocUndoController.value.canUndo : canUndo;

  bool get effectiveCanRedo =>
      activeIsTextDoc ? textDocUndoController.value.canRedo : canRedo;

  void undo() {
    if (!inEditor || readOnly) return;
    if (activeIsTextDoc) {
      if (textDocUndoController.value.canUndo) {
        textDocUndoController.undo();
      }
      return;
    }
    if (editingText != null) {
      commitEditingText();
    }
    if (liveStroke != null) {
      _holdSnapTimer?.cancel();
      liveStroke?.dispose();
      liveStroke = null;
      _activePointerId = null;
      _scheduleOverlayEmit();
    }
    for (final s in pendingCommittedStrokes) {
      s.dispose();
    }
    pendingCommittedStrokes.clear();
    overlayVersion++;
    overlayNotifier.emit();
    dispatch({'cmd': 'undo'}, refreshThumbs: true);
  }

  void redo() {
    if (!inEditor || readOnly) return;
    if (activeIsTextDoc) {
      if (textDocUndoController.value.canRedo) {
        textDocUndoController.redo();
      }
      return;
    }
    if (editingText != null) {
      commitEditingText();
    }
    dispatch({'cmd': 'redo'}, refreshThumbs: true);
  }

  void toggleSidebar() {
    sidebarCollapsed = !sidebarCollapsed;
    libraryNotifier.emit();
  }

  void updatePenConfig({
    String? backend,
    double? gamma,
    bool? palmRejection,
    bool? strokePrediction,
    double? smoothingStrength,
    String? barrelAction,
    bool? drawAndHoldEnabled,
    int? drawAndHoldMs,
    bool? autoFixShapesOnLift,
  }) {
    dispatch({
      'cmd': 'set_pen_config',
      'backend': backend ?? penBackend,
      'gamma': gamma ?? pressureGamma,
      'palm_rejection': palmRejection ?? this.palmRejection,
      'stroke_prediction': strokePrediction ?? this.strokePrediction,
      'smoothing_strength': smoothingStrength ?? this.smoothingStrength,
      'barrel_action': barrelAction ?? this.barrelAction,
      'draw_and_hold_enabled': drawAndHoldEnabled ?? this.drawAndHoldEnabled,
      'draw_and_hold_ms': (drawAndHoldMs ?? this.drawAndHoldMs).clamp(500, 1000),
      'auto_fix_shapes_on_lift': autoFixShapesOnLift ?? this.autoFixShapesOnLift,
    });
  }

  void setSidebarCollapsed(bool collapsed) {
    if (sidebarCollapsed == collapsed) return;
    sidebarCollapsed = collapsed;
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

  void toggleReadOnly() {
    readOnly = !readOnly;
    if (readOnly) {
      commitEditingText();
      _holdSnapTimer?.cancel();
      _activePointerId = null;
      _readOnlyPanPos = null;
      liveStroke?.dispose();
      liveStroke = null;
      hoverCursorPos = null;
      updateCanvasBounds(0.0, 0.0, 0.0, 0.0);
      overlayNotifier.emit();
    }
    hudNotifier.emit();
  }

  void toggleSubBarCollapsed() {
    subBarCollapsed = !subBarCollapsed;
    hudNotifier.emit();
  }

  void setSubBarCollapsed(bool collapsed) {
    if (subBarCollapsed == collapsed) return;
    subBarCollapsed = collapsed;
    hudNotifier.emit();
  }

  /// Synchronously renders the updated Rust canvas and swaps `canvasImage` + `editingText` on the
  /// exact same frame so editing existing text boxes never ghosts or flickers.
  void _dispatchWithAtomicFrameSwap(Map<String, dynamic> cmd, {bool refreshThumbs = false}) {
    if (_disposed) return;
    final snap = _ffi.dispatch(cmd);
    _finishAtomicFrameSwap(snap, refreshThumbs: refreshThumbs);
  }

  void _finishAtomicFrameSwap(
    Map<String, dynamic> snap, {
    bool refreshThumbs = false,
  }) {
    if (_disposed) return;
    if (!inEditor || activeIsTextDoc) {
      _applySnapshot(snap);
      notifyListeners();
      return;
    }
    final buf = _ffi.renderFrame();
    if (buf == null) {
      _applySnapshot(snap);
      requestCanvasRender();
      hudNotifier.emit();
      notifyListeners();
      return;
    }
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
        _applySnapshot(snap);
        canvasNotifier.emit();
        hudNotifier.emit();
        if (refreshThumbs) {
          _scheduleThumbnails(immediate: false);
        }
        notifyListeners();
      },
    );
  }

  void openTextAt(Offset localPos, {bool onlyExisting = false}) {
    if (readOnly || !inEditor || activeIsTextDoc) return;
    final sw = Stopwatch()..start();
    final snap = _ffi.dispatch({
      'cmd': 'open_text_at',
      'x': localPos.dx,
      'y': localPos.dy,
      'only_existing': onlyExisting,
    });
    final rawEdit = snap['editing_text'];
    if (rawEdit == null || (rawEdit is Map<String, dynamic> && (rawEdit['is_new'] as bool? ?? false))) {
      _applySnapshot(snap);
      hudNotifier.emit();
      notifyListeners();
      if (rawEdit != null) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (!_disposed) metrics.recordTtfc(sw.elapsedMicroseconds / 1000.0);
        });
      }
      return;
    }
    _finishAtomicFrameSwap(snap);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!_disposed) metrics.recordTtfc(sw.elapsedMicroseconds / 1000.0);
    });
  }

  void updateEditingTextLocal(
    EditingTextModel next, {
    bool syncBounds = false,
    bool notify = true,
  }) {
    editingText = next;
    if (notify) {
      textEditorNotifier.emit();
    }
    if (syncBounds) {
      _ffi.dispatch({
        'cmd': 'set_editing_text_bounds',
        'page_index': next.pageIndex,
        'id': next.id,
        'rect_pt': next.rectPt,
      });
    }
  }

  static List<int> _rgbaList(Color c) => [
        (c.r * 255).round().clamp(0, 255),
        (c.g * 255).round().clamp(0, 255),
        (c.b * 255).round().clamp(0, 255),
        (c.a * 255).round().clamp(0, 255),
      ];

  Map<String, dynamic> _textPayload(String cmd, EditingTextModel e) => {
        'cmd': cmd,
        'page_index': e.pageIndex,
        'id': e.id,
        'rect_pt': e.rectPt,
        'text': e.text,
        'color_rgba': _rgbaList(e.color),
        'font_size_pt': e.fontSizePt,
        'bold': e.bold,
        'italic': e.italic,
        'align': e.align,
        'font_family': e.fontFamily,
        'bg_color': e.bgColor == null ? null : _rgbaList(e.bgColor!),
        'border_color': e.borderColor == null ? null : _rgbaList(e.borderColor!),
        'bullet_list': e.bulletList,
        'rotation_rad': e.rotationRad,
        'spans': e.spans.map((s) => s.toJson()).toList(),
      };

  void commitEditingText() {
    final e = editingText;
    if (e == null) return;
    _dispatchWithAtomicFrameSwap(_textPayload('commit_text_object', e), refreshThumbs: true);
  }

  void duplicateEditingText() {
    final e = editingText;
    if (e == null) return;
    _dispatchWithAtomicFrameSwap(_textPayload('duplicate_text_object', e), refreshThumbs: true);
  }

  void deleteEditingText() {
    final e = editingText;
    if (e == null) return;
    _dispatchWithAtomicFrameSwap(
      {
        'cmd': 'delete_text_object',
        'page_index': e.pageIndex,
        'id': e.id,
      },
      refreshThumbs: true,
    );
  }

  void cancelEditingText() {
    if (editingText == null) return;
    _dispatchWithAtomicFrameSwap({'cmd': 'cancel_editing_text'});
  }

  Future<void> copyActiveTextBox() async {
    final src = editingText ?? selectedLassoText;
    if (src == null || src.text.trim().isEmpty) return;
    copiedTextBox = src;
    _pasteCascadeSteps = 0;
    await Clipboard.setData(ClipboardData(text: src.text));
    statusMessage = 'Copied text box';
    hudNotifier.emit();
  }

  Future<void> pasteTextBox() async {
    if (readOnly || !inEditor || activeIsTextDoc) return;
    final clip = await Clipboard.getData(Clipboard.kTextPlain);
    final clipText = clip?.text ?? '';
    final cached = copiedTextBox;

    if (editingText != null) {
      _ffi.dispatch(_textPayload('commit_text_object', editingText!));
    }

    _pasteCascadeSteps = (_pasteCascadeSteps + 1) % 8;
    final cascade = _pasteCascadeSteps * 18.0;
    final cursor = hoverCursorPos;

    if (cached != null && (clipText.isEmpty || clipText == cached.text)) {
      final wPt = (cached.rectPt[2] - cached.rectPt[0]).abs().clamp(72.0, 900.0);
      final hPt = (cached.rectPt[3] - cached.rectPt[1]).abs().clamp(28.0, 900.0);
      _dispatchWithAtomicFrameSwap(
        {
          'cmd': 'paste_text_object',
          'width_pt': wPt,
          'height_pt': hPt,
          'text': cached.text,
          'color_rgba': _rgbaList(cached.color),
          'font_size_pt': cached.fontSizePt,
          'bold': cached.bold,
          'italic': cached.italic,
          'align': cached.align,
          'font_family': cached.fontFamily,
          'bg_color': cached.bgColor == null ? null : _rgbaList(cached.bgColor!),
          'border_color': cached.borderColor == null ? null : _rgbaList(cached.borderColor!),
          'bullet_list': cached.bulletList,
          'rotation_rad': cached.rotationRad,
          'spans': cached.spans.map((s) => s.toJson()).toList(),
          'x': cursor != null ? cursor.dx : (cached.screenRect[0] + cascade),
          'y': cursor != null ? cursor.dy : (cached.screenRect[1] + cascade),
        },
        refreshThumbs: true,
      );
      return;
    }

    if (clipText.trim().isNotEmpty) {
      final col = kInkPalette[activeColorIndex.clamp(0, kInkPalette.length - 1)];
      _dispatchWithAtomicFrameSwap(
        {
          'cmd': 'paste_text_object',
          'width_pt': 260.0,
          'height_pt': 44.0,
          'text': clipText,
          'color_rgba': _rgbaList(col),
          'font_size_pt': 16.0,
          'bold': false,
          'italic': false,
          'align': 'left',
          'font_family': 'sans',
          'bullet_list': false,
          'rotation_rad': 0.0,
          'spans': const [],
          'x': cursor?.dx,
          'y': cursor?.dy,
        },
        refreshThumbs: true,
      );
    }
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
      if (_disposed) return;
      if (_overlayNeedsLivePoints && liveStroke != null) {
        _overlayNeedsLivePoints = false;
        liveStroke!.updateFromModeled(_ffi.getLiveStrokePoints());
      } else {
        _overlayNeedsLivePoints = false;
      }
      overlayNotifier.emit();
    });
  }

  void requestCanvasRender() {
    if (_disposed) return;
    final gen = _ffi.requestRenderAsync();
    if (gen > 0) {
      _activeAsyncRenderGen = gen;
      if (editingText != null && _latestHudEditRect != null) {
        _pendingEditRects[gen] = _latestHudEditRect!;
      }
      if (pendingCommittedStrokes.isNotEmpty) {
        for (final s in pendingCommittedStrokes) {
          s.committedAtGen ??= gen;
        }
      }
    }
    _syncVsyncTicker();
    _pollAsyncRenderedFrame();
    SchedulerBinding.instance.scheduleFrameCallback((_) {
      if (!_disposed) {
        _pollAsyncRenderedFrame();
      }
    });
  }

  void _pollAsyncRenderedFrame() {
    if (_disposed || _rendering || liveStroke != null) return;
    final buf = _ffi.pollRenderedFrameZeroCopy();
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
        _snapAnchor = buf.anchor;
        gpuPreviewOverscanX = buf.anchor?.overscanX ?? 0.0;
        gpuPreviewOverscanY = buf.anchor?.overscanY ?? 0.0;
        old?.dispose();
        _rendering = false;
        _updateGpuPreviewTransform();
        final syncedEditRect = _pendingEditRects.remove(buf.generation);
        _pendingEditRects.removeWhere((k, _) => k < buf.generation);
        if (editingText != null && syncedEditRect != null) {
          editingText = editingText!.copyWith(screenRect: syncedEditRect);
          textEditorNotifier.emit();
        }
        if (buf.generation >= _activeAsyncRenderGen) {
          _activeAsyncRenderGen = 0;
        }
        if (_pendingZoomWatch != null) {
          metrics.recordZoomSettle(_pendingZoomWatch!.elapsedMicroseconds / 1000.0);
          _pendingZoomWatch = null;
        }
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
        _syncVsyncTicker();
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
    flushPendingTextDocBody();
    _disposed = true;
    _vsyncTicker?.dispose();
    _autosaveTimer?.cancel();
    _resizeDebounceTimer?.cancel();
    _textDocSyncTimer?.cancel();
    _thumbDelayTimer?.cancel();
    _thumbSingleTimer?.cancel();
    _holdSnapTimer?.cancel();
    _snapPulseTimer?.cancel();
    for (final ctrl in _textDocUndoCtrls.values) {
      ctrl.removeListener(_onTextUndoChanged);
      ctrl.dispose();
    }
    _textDocUndoCtrls.clear();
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
    textEditorNotifier.dispose();
    _ffi.dispose();
    super.dispose();
  }
}
