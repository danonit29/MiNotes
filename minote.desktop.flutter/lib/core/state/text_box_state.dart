part of 'app_state.dart';

List<int> _rgbaList(Color c) => [
      (c.r * 255).round().clamp(0, 255),
      (c.g * 255).round().clamp(0, 255),
      (c.b * 255).round().clamp(0, 255),
      (c.a * 255).round().clamp(0, 255),
    ];

Map<String, dynamic> _buildTextObjectPayload(String cmd, EditingTextModel e) => {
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

extension MiNoteTextEditorState on MiNoteController {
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

  void _onTextUndoChanged() {
    if (!_disposed) hudNotifier.emit();
  }

  UndoHistoryController get textDocUndoController => _textDocUndoCtrls.putIfAbsent(
        activeDocId ?? '__none__',
        () => UndoHistoryController()..addListener(_onTextUndoChanged),
      );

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
      _notifyChange();
      return;
    }
    final buf = _ffi.renderFrame();
    if (buf == null) {
      _applySnapshot(snap);
      requestCanvasRender();
      hudNotifier.emit();
      _notifyChange();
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
        _notifyChange();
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
    if (rawEdit == null ||
        (rawEdit is Map<String, dynamic> && (rawEdit['is_new'] as bool? ?? false))) {
      _applySnapshot(snap);
      hudNotifier.emit();
      _notifyChange();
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

  void commitEditingText() {
    final e = editingText;
    if (e == null) return;
    _dispatchWithAtomicFrameSwap(
      _buildTextObjectPayload('commit_text_object', e),
      refreshThumbs: true,
    );
  }

  void duplicateEditingText() {
    final e = editingText;
    if (e == null) return;
    _dispatchWithAtomicFrameSwap(
      _buildTextObjectPayload('duplicate_text_object', e),
      refreshThumbs: true,
    );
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
      _ffi.dispatch(_buildTextObjectPayload('commit_text_object', editingText!));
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
}
