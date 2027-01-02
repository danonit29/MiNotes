import 'dart:async';
import 'dart:collection';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../bridge/android_platform.dart';
import '../bridge/minote_ffi.dart';
import '../theme/design_tokens.dart';

part 'pdf_models.dart';
part 'pen_state.dart';
part 'render_sync_state.dart';
part 'text_box_state.dart';
part 'thumbnail_state.dart';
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
  Timer? _pendingThumbRetryTimer;
  String? _pendingTextDocId;
  String? _pendingTextDocBody;
  bool _rendering = false;
  bool _overlayScheduled = false;
  bool _disposed = false;
  bool _windowFocused = true;
  double _pendingPanDx = 0.0;
  double _pendingPanDy = 0.0;
  int _pendingZoomSteps = 0;
  double _pendingZoomFactor = 1.0;
  Offset _pendingScrollPos = Offset.zero;
  bool _hasPendingPan = false;
  bool _touchGestureActive = false;
  bool _touchPinchActive = false;
  int _lastHudScrollSyncMs = 0;
  Timer? _touchSettleTimer;
  int _lastStylusEventAtMs = 0;
  int _lastStylusHoverAtMs = 0;
  DateTime _suppressAutosaveUntil = DateTime.fromMillisecondsSinceEpoch(0);
  final Map<String, UndoHistoryController> _textDocUndoCtrls = {};
  double _boundX = 0.0;
  double _boundY = 0.0;
  double _boundW = 0.0;
  double _boundH = 0.0;
  double _lastCanvasW = 0.0;
  double _lastCanvasH = 0.0;
  double _lastDpiScale = 1.0;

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
  bool eraserDeletesTape = false;
  double tapeHeightPt = 26.0;
  Color tapeColor = const Color(0xFFF4D680);
  int _tapeToggleSeq = 0;
  bool hasSelection = false;
  int selectedTapeCount = 0;
  bool selectedTapeAllRevealed = false;
  Color? selectedTapeColor;
  String? _toolBeforeAutoSelect;
  Offset? liveTapeStart;
  Offset? liveTapeEnd;
  bool straightHighlighter = true;

  String get stabilizationLabel {
    if (smoothingStrength <= 0.08) return 'Off';
    if (smoothingStrength <= 0.38) return 'Low';
    if (smoothingStrength <= 0.72) return 'Medium';
    return 'High';
  }

  double livePenPressure = 0.0;
  double livePenTiltX = 0.0;
  double livePenTiltY = 0.0;
  bool livePenHover = false;
  String statusMessage = 'Ready';
  int statusSeq = 0;
  bool statusIsError = false;

  // Local UI Animation & Shell State
  bool sidebarCollapsed = true;
  bool editorDrawerOpen = false;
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
  static const int maxCachedThumbs = 48;
  static const int _thumbPrefetchBuffer = 8;
  static const int _thumbMaxReqW = 132;
  static const int _thumbMaxReqH = 188;
  final LinkedHashMap<int, ui.Image> pageThumbs = LinkedHashMap<int, ui.Image>();
  final Map<String, int> _coverThumbRevs = {};
  final Set<int> _pendingThumbPages = <int>{};
  final Set<int> _inFlightThumbPages = <int>{};
  String? _thumbsDocId;
  int _thumbDocGen = 0;
  int _thumbJobGen = 0;
  int _thumbVisibleFirst = 0;
  int _thumbVisibleLast = 0;
  bool _hasExplicitThumbWindow = false;
  int _thumbRetryAttempts = 0;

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

  final String dataDir;
  bool fingerDrawEnabled = false;
  bool orientationLocked = false;
  bool keepScreenOn = false;
  double pillOffsetX = 0.0;
  double pillOffsetY = 0.0;
  bool _androidFileOpBusy = false;
  final Set<String> _dirtyUiPrefKeys = <String>{};

  void _persistAndroidUiPrefs({String? changedKey, Iterable<String>? changedKeys}) {
    if (changedKey != null) {
      _dirtyUiPrefKeys.add(changedKey);
    }
    if (changedKeys != null) {
      _dirtyUiPrefKeys.addAll(changedKeys);
    }
    unawaited(AndroidPlatformBridge.saveUiPrefs(dataDir, {
      'finger_draw_enabled': fingerDrawEnabled,
      'orientation_locked': orientationLocked,
      'keep_screen_on': keepScreenOn,
      'pill_offset_x': pillOffsetX,
      'pill_offset_y': pillOffsetY,
    }));
  }

  Future<void> _hydrateAndroidUiPrefs() async {
    final prefs = await AndroidPlatformBridge.loadUiPrefs(dataDir);
    if (_disposed || prefs.isEmpty) return;
    var applied = false;
    if (!_dirtyUiPrefKeys.contains('finger_draw_enabled')) {
      fingerDrawEnabled = prefs['finger_draw_enabled'] as bool? ?? false;
      applied = true;
    }
    if (!_dirtyUiPrefKeys.contains('orientation_locked')) {
      orientationLocked = prefs['orientation_locked'] as bool? ?? false;
      applied = true;
    }
    if (!_dirtyUiPrefKeys.contains('keep_screen_on')) {
      keepScreenOn = prefs['keep_screen_on'] as bool? ?? false;
      applied = true;
      if (keepScreenOn) {
        unawaited(AndroidPlatformBridge.setKeepScreenOn(true));
      }
    }
    if (!_dirtyUiPrefKeys.contains('pill_offset_x')) {
      pillOffsetX = (prefs['pill_offset_x'] as num?)?.toDouble() ?? 0.0;
      applied = true;
    }
    if (!_dirtyUiPrefKeys.contains('pill_offset_y')) {
      pillOffsetY = (prefs['pill_offset_y'] as num?)?.toDouble() ?? 0.0;
      applied = true;
    }
    if (!applied) return;
    hudNotifier.emit();
    notifyListeners();
  }

  void toggleKeepScreenOn() {
    keepScreenOn = !keepScreenOn;
    unawaited(AndroidPlatformBridge.setKeepScreenOn(keepScreenOn));
    _persistAndroidUiPrefs(changedKey: 'keep_screen_on');
    AndroidPlatformBridge.hapticSelection();
    statusMessage = keepScreenOn ? 'Keep screen awake ON' : 'Keep screen awake OFF';
    statusIsError = false;
    toastNotifier.emit();
    notifyListeners();
  }

  void toggleFingerDraw() {
    fingerDrawEnabled = !fingerDrawEnabled;
    _persistAndroidUiPrefs(changedKey: 'finger_draw_enabled');
    AndroidPlatformBridge.hapticSelection();
    statusMessage = fingerDrawEnabled
        ? 'Finger drawing ON (2 fingers to pan & zoom)'
        : 'Stylus-only draw (1 finger pan, 2 fingers zoom)';
    statusIsError = false;
    toastNotifier.emit();
    hudNotifier.emit();
    notifyListeners();
  }

  void toggleOrientationLock(Orientation current) {
    orientationLocked = !orientationLocked;
    unawaited(AndroidPlatformBridge.setOrientationLocked(orientationLocked, current));
    _persistAndroidUiPrefs(changedKey: 'orientation_locked');
    AndroidPlatformBridge.hapticSelection();
    statusMessage = orientationLocked
        ? (current == Orientation.landscape ? 'Landscape locked' : 'Portrait locked')
        : 'Auto-rotate enabled';
    statusIsError = false;
    toastNotifier.emit();
    hudNotifier.emit();
  }

  void setPillOffset(double x, double y) {
    pillOffsetX = x;
    pillOffsetY = y;
    _persistAndroidUiPrefs(changedKeys: const ['pill_offset_x', 'pill_offset_y']);
  }

  void resetPillOffset() {
    pillOffsetX = 0.0;
    pillOffsetY = 0.0;
    _persistAndroidUiPrefs(changedKeys: const ['pill_offset_x', 'pill_offset_y']);
  }

  MiNoteController({required this.dataDir}) {
    _ffi = MiNoteFfi.open(dataDir);
    _applySnapshot(_ffi.dispatch({'cmd': 'get_state'}));
    unawaited(_hydrateAndroidUiPrefs());
    AndroidPlatformBridge.registerImportHandler((path) {
      if (!_disposed) {
        dispatch({'cmd': 'import_file_path', 'path': path});
      }
    });
    unawaited(AndroidPlatformBridge.consumeInitialImportPath().then((path) {
      if (path != null && !_disposed) {
        dispatch({'cmd': 'import_file_path', 'path': path});
      }
    }));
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

  void _notifyChange() => notifyListeners();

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
    bool saveToDownloads = false,
  }) {
    final docId = activeDocId;
    if (docId == null) return;
    commitEditingText();
    flushPendingTextDocBody();
    unawaited(_exportActiveDocumentAndroid(
      docId: docId,
      kind: kind,
      scope: scope,
      format: format,
      dpi: dpi,
      useReadingColors: useReadingColors,
      saveToDownloads: saveToDownloads,
    ));
  }

  String _safeStem(String title) {
    final cleaned = title.replaceAll(RegExp(r'[\\/:*?"<>|\x00-\x1F]'), '_').trim();
    return cleaned.isEmpty ? 'document' : cleaned;
  }

  Future<void> _importFileAndroid() async {
    if (_androidFileOpBusy) return;
    _androidFileOpBusy = true;
    try {
      final path = await AndroidPlatformBridge.pickImportDocumentPath();
      if (path != null && !_disposed) {
        dispatch({'cmd': 'import_file_path', 'path': path});
      }
    } catch (e) {
      statusMessage = 'Import failed: $e';
      statusIsError = true;
      toastNotifier.emit();
    } finally {
      _androidFileOpBusy = false;
    }
  }

  Future<void> _insertImageAndroid() async {
    if (_androidFileOpBusy || !inEditor) return;
    _androidFileOpBusy = true;
    try {
      final path = await AndroidPlatformBridge.pickImagePath();
      if (path != null && !_disposed) {
        dispatch({'cmd': 'insert_image_path', 'path': path});
      }
    } catch (e) {
      statusMessage = 'Insert image failed: $e';
      statusIsError = true;
      toastNotifier.emit();
    } finally {
      _androidFileOpBusy = false;
    }
  }

  Future<void> _mergePdfAndroid() async {
    if (_androidFileOpBusy) return;
    _androidFileOpBusy = true;
    try {
      final files = await AndroidPlatformBridge.pickPdfPathsForMerge();
      if (files.length < 2) {
        if (files.isNotEmpty) {
          statusMessage = 'Select at least 2 PDFs to merge';
          statusIsError = true;
          toastNotifier.emit();
        }
        return;
      }
      final outPath = await AndroidPlatformBridge.buildExportTargetPath('merged.pdf');
      if (!_disposed) {
        dispatch({'cmd': 'merge_pdf_paths', 'paths': files, 'out_path': outPath});
      }
    } catch (e) {
      statusMessage = 'Merge failed: $e';
      statusIsError = true;
      toastNotifier.emit();
    } finally {
      _androidFileOpBusy = false;
    }
  }

  Future<void> _splitPdfAndroid() async {
    if (_androidFileOpBusy || !inEditor) return;
    _androidFileOpBusy = true;
    try {
      final outName = 'split_page_${currentPage + 1}.pdf';
      final outPath = await AndroidPlatformBridge.buildExportTargetPath(outName);
      if (!_disposed) {
        dispatch({'cmd': 'split_pdf_to_path', 'out_path': outPath}, refreshCanvas: false);
        if (statusIsError) return;
        await AndroidPlatformBridge.shareFiles([outPath], subject: outName);
      }
    } catch (e) {
      statusMessage = 'Split failed: $e';
      statusIsError = true;
      toastNotifier.emit();
    } finally {
      _androidFileOpBusy = false;
    }
  }

  Future<void> _exportActiveDocumentAndroid({
    required String docId,
    required String kind,
    required String scope,
    required String format,
    required double dpi,
    required bool useReadingColors,
    required bool saveToDownloads,
  }) async {
    if (_androidFileOpBusy) return;
    _androidFileOpBusy = true;
    try {
      final stem = _safeStem(activeDocTitle);
      if (kind == 'pdf') {
        final name = activeIsPdf ? '$stem.annotated.pdf' : '$stem.pdf';
        final outPath = await AndroidPlatformBridge.buildExportTargetPath(name);
        dispatch({'cmd': 'export_pdf_to_path', 'id': docId, 'out_path': outPath},
            refreshCanvas: false);
        if (statusIsError) return;
        if (saveToDownloads) {
          final saved = await AndroidPlatformBridge.saveToDownloads(
            srcPath: outPath,
            displayName: name,
            mimeType: 'application/pdf',
          );
          statusMessage = 'Saved to $saved';
          statusIsError = false;
          toastNotifier.emit();
        } else {
          await AndroidPlatformBridge.shareFiles([outPath], subject: name);
        }
      } else if (kind == 'minote') {
        final name = '$stem.minote';
        final outPath = await AndroidPlatformBridge.buildExportTargetPath(name);
        dispatch({'cmd': 'export_minote_to_path', 'id': docId, 'out_path': outPath},
            refreshCanvas: false);
        if (statusIsError) return;
        if (saveToDownloads) {
          final saved = await AndroidPlatformBridge.saveToDownloads(
            srcPath: outPath,
            displayName: name,
            mimeType: 'application/octet-stream',
          );
          statusMessage = 'Saved to $saved';
          statusIsError = false;
          toastNotifier.emit();
        } else {
          await AndroidPlatformBridge.shareFiles([outPath], subject: name);
        }
      } else if (kind == 'image') {
        final ext = (format == 'jpg' || format == 'jpeg') ? 'jpg' : 'png';
        if (scope == 'all') {
          final outDir = await AndroidPlatformBridge.buildExportDirectory('${stem}_images');
          dispatch(
            {
              'cmd': 'export_image_to_path',
              'id': docId,
              'out_path': outDir.path,
              'scope': scope,
              'format': format,
              'dpi': dpi,
              'use_reading_colors': useReadingColors,
            },
            refreshCanvas: false,
          );
          if (statusIsError) return;
          await AndroidPlatformBridge.shareDirectoryFiles(outDir, subject: stem);
        } else {
          final name = pageCount > 1
              ? '${stem}_page_${(currentPage + 1).toString().padLeft(3, '0')}.$ext'
              : '$stem.$ext';
          final outPath = await AndroidPlatformBridge.buildExportTargetPath(name);
          dispatch(
            {
              'cmd': 'export_image_to_path',
              'id': docId,
              'out_path': outPath,
              'scope': scope,
              'format': format,
              'dpi': dpi,
              'use_reading_colors': useReadingColors,
            },
            refreshCanvas: false,
          );
          if (statusIsError) return;
          await AndroidPlatformBridge.shareFiles([outPath], subject: name);
        }
      }
    } catch (e) {
      statusMessage = 'Export failed: $e';
      statusIsError = true;
      toastNotifier.emit();
    } finally {
      _androidFileOpBusy = false;
    }
  }

  void cancelActiveStrokeForGesture() {
    _holdSnapTimer?.cancel();
    if (_activePointerId != null || liveStroke != null || liveTapeStart != null) {
      _activePointerId = null;
      _straightSnapped = false;
      liveStroke?.dispose();
      liveStroke = null;
      liveTapeStart = null;
      liveTapeEnd = null;
      _scheduleOverlayEmit();
    }
  }

  void dispatch(
    Map<String, dynamic> cmd, {
    bool refreshCanvas = true,
    bool refreshThumbs = false,
  }) {
    try {
      final cmdName = cmd['cmd'] as String?;
      if (cmdName == 'create_new' && cmd['kind'] == 'import') {
        unawaited(_importFileAndroid());
        return;
      }
      if (cmdName == 'insert_image') {
        unawaited(_insertImageAndroid());
        return;
      }
      if (cmdName == 'merge_pdf') {
        unawaited(_mergePdfAndroid());
        return;
      }
      if (cmdName == 'split_pdf') {
        unawaited(_splitPdfAndroid());
        return;
      }
      if (cmdName == 'export_pdf' && cmd['id'] is String) {
        exportActiveDocument(kind: 'pdf');
        return;
      }
      if (cmdName == 'export_minote' && cmd['id'] is String) {
        exportActiveDocument(kind: 'minote');
        return;
      }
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
        _ffi.dispatch(_buildTextObjectPayload('commit_text_object', editingText!));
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
      statusMessage = 'Command failed: $e';
      statusIsError = true;
      if (activeDocId != null) {
        toastNotifier.emit();
        hudNotifier.emit();
      } else {
        libraryStatus = 'error';
        libraryError = e.toString();
        toastNotifier.emit();
        libraryNotifier.emit();
      }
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
    eraserDeletesTape = s['eraser_deletes_tape'] as bool? ?? false;
    tapeHeightPt = (s['tape_height_pt'] as num?)?.toDouble() ?? 26.0;
    final rawTapeCol = s['tape_color_rgba'];
    if (rawTapeCol is List && rawTapeCol.length >= 4) {
      tapeColor = Color.fromARGB(
        (rawTapeCol[3] as num).toInt(),
        (rawTapeCol[0] as num).toInt(),
        (rawTapeCol[1] as num).toInt(),
        (rawTapeCol[2] as num).toInt(),
      );
    }
    _tapeToggleSeq = (s['tape_toggle_seq'] as num?)?.toInt() ?? _tapeToggleSeq;
    hasSelection = s['has_selection'] as bool? ?? false;
    selectedTapeCount = (s['selected_tape_count'] as num?)?.toInt() ?? 0;
    selectedTapeAllRevealed = s['selected_tape_all_revealed'] as bool? ?? false;
    final rawSelCol = s['selected_tape_color_rgba'];
    selectedTapeColor = (rawSelCol is List && rawSelCol.length >= 4)
        ? Color.fromARGB(
            (rawSelCol[3] as num).toInt(),
            (rawSelCol[0] as num).toInt(),
            (rawSelCol[1] as num).toInt(),
            (rawSelCol[2] as num).toInt(),
          )
        : null;
    straightHighlighter = s['straight_highlighter'] as bool? ?? true;
    livePenPressure = (s['live_pen_pressure'] as num?)?.toDouble() ?? 0.0;
    livePenTiltX = (s['live_pen_tilt_x'] as num?)?.toDouble() ?? 0.0;
    livePenTiltY = (s['live_pen_tilt_y'] as num?)?.toDouble() ?? 0.0;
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
      _pendingThumbRetryTimer?.cancel();
      _clearThumbCache();
      if (activeDocId != null) {
        // Keep page drawer closed when opening infinite board or single-page docs
        if (layoutMode == 'infinite' || pageCount < 2) {
          editorDrawerOpen = false;
        }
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
    final prevHasSel = hasSelection;
    final prevSelTapeCnt = selectedTapeCount;
    final prevSelTapeRev = selectedTapeAllRevealed;
    final prevSelTapeCol = selectedTapeColor;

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
    eraserDeletesTape = h['eraser_deletes_tape'] as bool? ?? eraserDeletesTape;
    tapeHeightPt = (h['tape_height_pt'] as num?)?.toDouble() ?? tapeHeightPt;
    final rawTapeCol = h['tape_color_rgba'];
    if (rawTapeCol is List && rawTapeCol.length >= 4) {
      tapeColor = Color.fromARGB(
        (rawTapeCol[3] as num).toInt(),
        (rawTapeCol[0] as num).toInt(),
        (rawTapeCol[1] as num).toInt(),
        (rawTapeCol[2] as num).toInt(),
      );
    }
    final nextTapeSeq = (h['tape_toggle_seq'] as num?)?.toInt() ?? _tapeToggleSeq;
    if (nextTapeSeq != _tapeToggleSeq) {
      _tapeToggleSeq = nextTapeSeq;
      AndroidPlatformBridge.hapticSelection();
    }
    hasSelection = h['has_selection'] as bool? ?? hasSelection;
    selectedTapeCount = (h['selected_tape_count'] as num?)?.toInt() ?? selectedTapeCount;
    selectedTapeAllRevealed = h['selected_tape_all_revealed'] as bool? ?? selectedTapeAllRevealed;
    final rawSelCol = h['selected_tape_color_rgba'];
    selectedTapeColor = (rawSelCol is List && rawSelCol.length >= 4)
        ? Color.fromARGB(
            (rawSelCol[3] as num).toInt(),
            (rawSelCol[0] as num).toInt(),
            (rawSelCol[1] as num).toInt(),
            (rawSelCol[2] as num).toInt(),
          )
        : null;
    activeShapeStyle = h['active_shape_style'] as String? ?? activeShapeStyle;
    straightHighlighter = h['straight_highlighter'] as bool? ?? straightHighlighter;
    livePenPressure = (h['live_pen_pressure'] as num?)?.toDouble() ?? livePenPressure;
    livePenTiltX = (h['live_pen_tilt_x'] as num?)?.toDouble() ?? livePenTiltX;
    livePenTiltY = (h['live_pen_tilt_y'] as num?)?.toDouble() ?? livePenTiltY;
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
        prevCount != pageCount ||
        prevHasSel != hasSelection ||
        prevSelTapeCnt != selectedTapeCount ||
        prevSelTapeRev != selectedTapeAllRevealed ||
        prevSelTapeCol != selectedTapeColor) {
      hudNotifier.emit();
    }
  }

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

  @override
  void dispose() {
    flushPendingTextDocBody();
    _disposed = true;
    AndroidPlatformBridge.clearImportHandler();
    _vsyncTicker?.dispose();
    _autosaveTimer?.cancel();
    _resizeDebounceTimer?.cancel();
    _touchSettleTimer?.cancel();
    _textDocSyncTimer?.cancel();
    _thumbDelayTimer?.cancel();
    _thumbSingleTimer?.cancel();
    _pendingThumbRetryTimer?.cancel();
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
    toastNotifier.dispose();
    exportMenuNotifier.dispose();
    _ffi.dispose();
    super.dispose();
  }
}
