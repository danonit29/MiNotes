part of 'app_state.dart';

extension MiNoteThumbnails on MiNoteController {
  void _clearThumbCache() {
    _thumbDocGen++;
    _thumbJobGen++;
    _thumbRetryAttempts = 0;
    _hasExplicitThumbWindow = false;
    _thumbVisibleFirst = 0;
    _thumbVisibleLast = 0;
    _pendingThumbPages.clear();
    _inFlightThumbPages.clear();
    for (final img in pageThumbs.values) {
      img.dispose();
    }
    pageThumbs.clear();
    _thumbsDocId = activeDocId;
  }

  PageMetaModel? _pageMetaAt(int pageIndex) {
    if (pageIndex >= 0 && pageIndex < pagesMeta.length) {
      final direct = pagesMeta[pageIndex];
      if (direct.index == pageIndex) return direct;
    }
    for (final p in pagesMeta) {
      if (p.index == pageIndex) return p;
    }
    return null;
  }

  /// Mirrors Rust `compute_tight_thumbnail_size` for exact pixel dimensions.
  (int, int) _thumbRequestSize(int pageIndex) {
    final maxW = MiNoteController._thumbMaxReqW.clamp(24, 400);
    final maxH = MiNoteController._thumbMaxReqH.clamp(24, 400);
    final meta = _pageMetaAt(pageIndex);
    final wPt = (meta?.widthPt ?? 595.0).isFinite && (meta?.widthPt ?? 595.0) > 0
        ? (meta?.widthPt ?? 595.0)
        : 595.0;
    final hPt = (meta?.heightPt ?? 842.0).isFinite && (meta?.heightPt ?? 842.0) > 0
        ? (meta?.heightPt ?? 842.0)
        : 842.0;
    final rot = ((meta?.rotationDeg ?? 0) % 360 + 360) % 360;
    final swap = rot == 90 || rot == 270;
    final dw = math.max(swap ? hPt : wPt, 1.0);
    final dh = math.max(swap ? wPt : hPt, 1.0);
    final scale = math.min(maxW / dw, maxH / dh);
    final tw = (dw * scale).round().clamp(24, maxW);
    final th = (dh * scale).round().clamp(24, maxH);
    return (tw, th);
  }

  void _touchThumbLru(int pageIndex) {
    final existing = pageThumbs.remove(pageIndex);
    if (existing != null) {
      pageThumbs[pageIndex] = existing;
    }
  }

  void _evictThumbsIfNeeded(int protectedFirst, int protectedLast) {
    if (pageThumbs.length <= MiNoteController.maxCachedThumbs) return;
    final maxIdx = math.max(0, pageCount - 1);
    final anchor = currentPage.clamp(0, maxIdx);
    while (pageThumbs.length > MiNoteController.maxCachedThumbs) {
      int? victimKey;
      var victimDist = -1;
      for (final key in pageThumbs.keys) {
        if (key >= protectedFirst && key <= protectedLast) continue;
        final dist = key < protectedFirst
            ? (protectedFirst - key)
            : (key - protectedLast);
        if (dist > victimDist ||
            (dist == victimDist &&
                victimKey != null &&
                (key - anchor).abs() > (victimKey - anchor).abs())) {
          victimDist = dist;
          victimKey = key;
        }
      }
      victimKey ??= pageThumbs.keys.first;
      final removed = pageThumbs.remove(victimKey);
      removed?.dispose();
    }
  }

  (int, int) _currentThumbWindow() {
    if (pageCount <= 0) return (0, -1);
    final maxIdx = pageCount - 1;
    if (_hasExplicitThumbWindow) {
      final f = _thumbVisibleFirst.clamp(0, maxIdx);
      final l = _thumbVisibleLast.clamp(f, maxIdx);
      return (f, l);
    }
    final anchor = currentPage.clamp(0, maxIdx);
    final f = (anchor - 4).clamp(0, maxIdx);
    final l = (anchor + 10).clamp(f, maxIdx);
    return (f, l);
  }

  void _schedulePendingThumbRetry() {
    if (_disposed || !inEditor || activeIsTextDoc) return;
    if (_pendingThumbPages.isEmpty) {
      _thumbRetryAttempts = 0;
      return;
    }
    if (_thumbRetryAttempts >= 6) return;
    _pendingThumbRetryTimer?.cancel();
    final delayMs = 220 + _thumbRetryAttempts * 180;
    _thumbRetryAttempts++;
    _armPdfWatch(Duration(milliseconds: delayMs + 400));
    _pendingThumbRetryTimer = Timer(Duration(milliseconds: delayMs), () {
      if (_disposed || !inEditor || activeIsTextDoc || _pendingThumbPages.isEmpty) {
        return;
      }
      final window = _currentThumbWindow();
      if (window.$2 >= window.$1) {
        _scheduleThumbnails(immediate: true, forceRefresh: true);
      }
    });
  }

  void requestVisibleThumbnails(int firstVisible, int lastVisible) {
    if (_disposed || !inEditor || activeIsTextDoc || pageCount <= 0) return;
    final maxIdx = pageCount - 1;
    final first = firstVisible.clamp(0, maxIdx);
    final last = lastVisible.clamp(first, maxIdx);
    _thumbVisibleFirst = first;
    _thumbVisibleLast = last;
    _hasExplicitThumbWindow = true;
    _thumbDelayTimer?.cancel();
    final gen = ++_thumbJobGen;
    unawaited(_runThumbWindowBatch(gen, first, last, forceRefresh: false));
  }

  void requestThumbnailPages(List<int> pageIndices) {
    if (_disposed || !inEditor || activeIsTextDoc || pageCount <= 0 || pageIndices.isEmpty) {
      return;
    }
    final maxIdx = pageCount - 1;
    final cleaned = <int>{
      for (final p in pageIndices)
        if (p >= 0 && p <= maxIdx) p,
    };
    if (cleaned.isEmpty) return;
    final sorted = cleaned.toList()..sort();
    _thumbVisibleFirst = sorted.first;
    _thumbVisibleLast = sorted.last;
    _hasExplicitThumbWindow = true;
    _thumbDelayTimer?.cancel();
    final gen = ++_thumbJobGen;
    final order = <int>[
      if (cleaned.contains(currentPage)) currentPage,
      for (final p in sorted)
        if (p != currentPage) p,
    ];
    unawaited(
      _runThumbOrderBatch(
        gen,
        order,
        protectedFirst: sorted.first,
        protectedLast: sorted.last,
        forceRefresh: false,
      ),
    );
  }

  void _scheduleThumbnails({required bool immediate, bool forceRefresh = false}) {
    _thumbDelayTimer?.cancel();
    final gen = ++_thumbJobGen;
    if (immediate) {
      unawaited(_runThumbBatch(gen, forceRefresh: forceRefresh));
      return;
    }
    _thumbDelayTimer = Timer(const Duration(milliseconds: 240), () {
      if (!_disposed && gen == _thumbJobGen && inEditor && !activeIsTextDoc) {
        unawaited(_runThumbBatch(gen, forceRefresh: forceRefresh));
      }
    });
  }

  Future<void> _runThumbBatch(int gen, {bool forceRefresh = false}) async {
    final window = _currentThumbWindow();
    if (window.$2 < window.$1) return;
    await _runThumbWindowBatch(gen, window.$1, window.$2, forceRefresh: forceRefresh);
  }

  Future<void> _runThumbWindowBatch(
    int gen,
    int firstVisible,
    int lastVisible, {
    required bool forceRefresh,
  }) async {
    if (_thumbsDocId != activeDocId) {
      _clearThumbCache();
      gen = ++_thumbJobGen;
    }
    if (pageCount <= 0) return;

    final maxIdx = pageCount - 1;
    final visFirst = firstVisible.clamp(0, maxIdx);
    final visLast = lastVisible.clamp(visFirst, maxIdx);
    final bufFirst = (visFirst - MiNoteController._thumbPrefetchBuffer).clamp(0, maxIdx);
    final bufLast = (visLast + MiNoteController._thumbPrefetchBuffer).clamp(bufFirst, maxIdx);

    // Priority order: currentPage first, visible range next, then prefetch buffer +/- 8 pages
    final order = <int>[];
    final seen = <int>{};
    void addIdx(int idx) {
      if (idx >= bufFirst && idx <= bufLast && seen.add(idx)) {
        order.add(idx);
      }
    }

    if (currentPage >= visFirst && currentPage <= visLast) {
      addIdx(currentPage);
    }
    for (var i = visFirst; i <= visLast; i++) {
      addIdx(i);
    }
    for (var d = 1; d <= MiNoteController._thumbPrefetchBuffer; d++) {
      addIdx(visLast + d);
      addIdx(visFirst - d);
    }

    await _runThumbOrderBatch(
      gen,
      order,
      protectedFirst: bufFirst,
      protectedLast: bufLast,
      forceRefresh: forceRefresh,
    );
  }

  Future<void> _runThumbOrderBatch(
    int gen,
    List<int> order, {
    required int protectedFirst,
    required int protectedLast,
    required bool forceRefresh,
  }) async {
    if (_thumbsDocId != activeDocId) {
      _clearThumbCache();
    }

    var countInBatch = 0;
    for (final pageIdx in order) {
      if (_disposed || gen != _thumbJobGen || !inEditor || activeIsTextDoc) return;
      final alreadyCached = pageThumbs.containsKey(pageIdx) && !_pendingThumbPages.contains(pageIdx);
      if (!forceRefresh && alreadyCached) {
        _touchThumbLru(pageIdx);
        continue;
      }
      if (_inFlightThumbPages.contains(pageIdx) && !forceRefresh) {
        continue;
      }
      _refreshPageThumb(
        pageIdx,
        notifyImmediately: false,
        protectedFirst: protectedFirst,
        protectedLast: protectedLast,
      );
      countInBatch++;
      if (countInBatch >= 4) {
        countInBatch = 0;
        thumbsNotifier.emit();
        await Future<void>.delayed(Duration.zero);
      }
    }

    _evictThumbsIfNeeded(protectedFirst, protectedLast);
    if (!_disposed && gen == _thumbJobGen) {
      thumbsNotifier.emit();
      if (_pendingThumbPages.isNotEmpty) {
        _schedulePendingThumbRetry();
      } else {
        _thumbRetryAttempts = 0;
      }
    }
  }

  void _refreshPageThumb(
    int pageIndex, {
    bool notifyImmediately = true,
    int? protectedFirst,
    int? protectedLast,
  }) {
    if (_disposed || pageIndex < 0 || pageIndex >= pageCount) return;
    final reqDocId = activeDocId;
    final reqDocGen = _thumbDocGen;
    final maxW = MiNoteController._thumbMaxReqW;
    final maxH = MiNoteController._thumbMaxReqH;
    final (w, h) = _thumbRequestSize(pageIndex);
    final bytes = _ffi.renderThumbnail(pageIndex, maxW, maxH);
    if (bytes == null || bytes.length != w * h * 4) {
      _pendingThumbPages.add(pageIndex);
      if (notifyImmediately) {
        _schedulePendingThumbRetry();
      }
      return;
    }
    _inFlightThumbPages.add(pageIndex);
    ui.decodeImageFromPixels(bytes, w, h, ui.PixelFormat.rgba8888, (img) {
      _inFlightThumbPages.remove(pageIndex);
      if (_disposed ||
          reqDocId != activeDocId ||
          reqDocGen != _thumbDocGen ||
          _thumbsDocId != reqDocId) {
        img.dispose();
        return;
      }
      _pendingThumbPages.remove(pageIndex);
      final old = pageThumbs.remove(pageIndex);
      pageThumbs[pageIndex] = img;
      old?.dispose();
      final maxIdx = math.max(0, pageCount - 1);
      final win = _currentThumbWindow();
      final pFirst = protectedFirst ?? (win.$1 - MiNoteController._thumbPrefetchBuffer).clamp(0, maxIdx);
      final pLast = protectedLast ?? (win.$2 + MiNoteController._thumbPrefetchBuffer).clamp(pFirst, maxIdx);
      _evictThumbsIfNeeded(pFirst, pLast);
      if (notifyImmediately) {
        thumbsNotifier.emit();
      }
    });
  }
}
