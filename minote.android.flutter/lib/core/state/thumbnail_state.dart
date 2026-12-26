part of 'app_state.dart';

extension MiNoteThumbnails on MiNoteController {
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
}
