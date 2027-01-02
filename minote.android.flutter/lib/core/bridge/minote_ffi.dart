import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'package:ffi/ffi.dart';
import 'package:flutter/foundation.dart';

typedef _EngineNewNative = Pointer<Void> Function(Pointer<Utf8>);
typedef _EngineNewDart = Pointer<Void> Function(Pointer<Utf8>);
typedef _EngineFreeNative = Void Function(Pointer<Void>);
typedef _EngineFreeDart = void Function(Pointer<Void>);
typedef _FreeStrNative = Void Function(Pointer<Utf8>);
typedef _FreeStrDart = void Function(Pointer<Utf8>);
typedef _DispatchJsonNative = Pointer<Utf8> Function(Pointer<Void>, Pointer<Utf8>);
typedef _DispatchJsonDart = Pointer<Utf8> Function(Pointer<Void>, Pointer<Utf8>);
typedef _GetHudJsonNative = Pointer<Utf8> Function(Pointer<Void>);
typedef _GetHudJsonDart = Pointer<Utf8> Function(Pointer<Void>);

typedef _PenInputNative = Int32 Function(
  Pointer<Void>,
  Int32,
  Float,
  Float,
  Float,
  Float,
  Float,
  Int32,
  Int32,
  Int32,
  Int32,
  Uint64,
);
typedef _PenInputDart = int Function(
  Pointer<Void>,
  int,
  double,
  double,
  double,
  double,
  double,
  int,
  int,
  int,
  int,
  int,
);

final class NativePenSample extends Struct {
  @Int32()
  external int kindCode;
  @Int32()
  external int pointerKind;
  @Float()
  external double x;
  @Float()
  external double y;
  @Float()
  external double pressure;
  @Float()
  external double tiltX;
  @Float()
  external double tiltY;
  @Int32()
  external int hover;
  @Int32()
  external int barrel;
  @Int32()
  external int eraser;
  @Uint64()
  external int timestampUs;
}

class PenSamplePacket {
  final int kindCode;
  final int pointerKind;
  final double x;
  final double y;
  final double pressure;
  final double tiltX;
  final double tiltY;
  final bool hover;
  final bool barrel;
  final bool eraser;
  final int timestampUs;

  const PenSamplePacket({
    required this.kindCode,
    required this.pointerKind,
    required this.x,
    required this.y,
    required this.pressure,
    required this.tiltX,
    required this.tiltY,
    required this.hover,
    required this.barrel,
    required this.eraser,
    required this.timestampUs,
  });
}

typedef _PenInputBatchNative = Int32 Function(Pointer<Void>, Pointer<NativePenSample>, Size);
typedef _PenInputBatchDart = int Function(Pointer<Void>, Pointer<NativePenSample>, int);

typedef _ScrollNative = Int32 Function(Pointer<Void>, Float, Float, Int32, Float, Float);
typedef _ScrollDart = int Function(Pointer<Void>, double, double, int, double, double);
typedef _ResizeNative = Int32 Function(Pointer<Void>, Float, Float);
typedef _ResizeDart = int Function(Pointer<Void>, double, double);
typedef _PollPdfNative = Int32 Function(Pointer<Void>);
typedef _PollPdfDart = int Function(Pointer<Void>);

typedef _RenderFrameNative = Pointer<Uint8> Function(
  Pointer<Void>,
  Pointer<Uint32>,
  Pointer<Uint32>,
  Pointer<Size>,
);
typedef _RenderFrameDart = Pointer<Uint8> Function(
  Pointer<Void>,
  Pointer<Uint32>,
  Pointer<Uint32>,
  Pointer<Size>,
);

typedef _RenderThumbNative = Pointer<Uint8> Function(
  Pointer<Void>,
  Uint32,
  Uint32,
  Uint32,
  Pointer<Size>,
);
typedef _RenderThumbDart = Pointer<Uint8> Function(
  Pointer<Void>,
  int,
  int,
  int,
  Pointer<Size>,
);
typedef _GetLiveStrokePointsNative = Pointer<Float> Function(
  Pointer<Void>,
  Pointer<Size>,
);
typedef _GetLiveStrokePointsDart = Pointer<Float> Function(
  Pointer<Void>,
  Pointer<Size>,
);
typedef _AttachHwndNative = Void Function(Pointer<Void>, IntPtr);
typedef _AttachHwndDart = void Function(Pointer<Void>, int);
typedef _SetCanvasBoundsNative = Void Function(Pointer<Void>, Float, Float, Float, Float);
typedef _SetCanvasBoundsDart = void Function(Pointer<Void>, double, double, double, double);
typedef _PollHwPenNative = Int32 Function(Pointer<Void>);
typedef _PollHwPenDart = int Function(Pointer<Void>);
typedef _RequestRenderAsyncNative = Uint64 Function(Pointer<Void>);
typedef _RequestRenderAsyncDart = int Function(Pointer<Void>);
typedef _PollRenderedFrameNative = Pointer<Uint8> Function(
  Pointer<Void>,
  Pointer<Uint32>,
  Pointer<Uint32>,
  Pointer<Size>,
  Pointer<Uint64>,
);
typedef _PollRenderedFrameDart = Pointer<Uint8> Function(
  Pointer<Void>,
  Pointer<Uint32>,
  Pointer<Uint32>,
  Pointer<Size>,
  Pointer<Uint64>,
);
typedef _GetRenderedFrameAnchorNative = Int32 Function(
  Pointer<Void>,
  Pointer<Uint32>,
  Pointer<Float>,
  Pointer<Float>,
  Pointer<Float>,
  Pointer<Float>,
  Pointer<Float>,
);
typedef _GetRenderedFrameAnchorDart = int Function(
  Pointer<Void>,
  Pointer<Uint32>,
  Pointer<Float>,
  Pointer<Float>,
  Pointer<Float>,
  Pointer<Float>,
  Pointer<Float>,
);
typedef _GetPageScreenXformNative = Int32 Function(
  Pointer<Void>,
  Uint32,
  Pointer<Float>,
  Pointer<Float>,
  Pointer<Float>,
);
typedef _GetPageScreenXformDart = int Function(
  Pointer<Void>,
  int,
  Pointer<Float>,
  Pointer<Float>,
  Pointer<Float>,
);

class PageScreenXform {
  final int pageIndex;
  final double originX;
  final double originY;
  final double scale;
  final double overscanX;
  final double overscanY;
  const PageScreenXform(
    this.pageIndex,
    this.originX,
    this.originY,
    this.scale, {
    this.overscanX = 0.0,
    this.overscanY = 0.0,
  });
}

class RenderedBuffer {
  final int width;
  final int height;
  final int generation;
  final Uint8List rgba;
  final PageScreenXform? anchor;
  const RenderedBuffer(
    this.width,
    this.height,
    this.rgba, {
    this.generation = 0,
    this.anchor,
  });
}

class MiNoteFfi {
  final DynamicLibrary _lib;
  late final _EngineNewDart _engineNew;
  late final _EngineFreeDart _engineFree;
  late final _FreeStrDart _freeStr;
  late final _DispatchJsonDart _dispatchJson;
  late final _GetHudJsonDart _getHudJson;
  late final _PenInputDart _penInput;
  late final _PenInputBatchDart _penInputBatch;
  late final _ScrollDart _scroll;
  late final _ResizeDart _resize;
  late final _PollPdfDart _pollPdf;
  late final _RenderFrameDart _renderFrame;
  late final _RenderThumbDart _renderThumb;
  late final _GetLiveStrokePointsDart _getLiveStrokePoints;
  late final _AttachHwndDart _attachHwnd;
  late final _SetCanvasBoundsDart _setCanvasBounds;
  late final _PollHwPenDart _pollHwPen;
  late final _RequestRenderAsyncDart _requestRenderAsync;
  late final _PollRenderedFrameDart _pollRenderedFrame;
  late final _GetRenderedFrameAnchorDart _getRenderedFrameAnchor;
  late final _GetPageScreenXformDart _getPageScreenXform;

  Pointer<Void> _handle = nullptr;
  final Pointer<Size> _liveLenPtr = calloc<Size>();
  final Pointer<Uint32> _frameWPtr = calloc<Uint32>();
  final Pointer<Uint32> _frameHPtr = calloc<Uint32>();
  final Pointer<Size> _frameLenPtr = calloc<Size>();
  final Pointer<Uint64> _frameGenPtr = calloc<Uint64>();
  final Pointer<Uint32> _anchorPagePtr = calloc<Uint32>();
  final Pointer<Float> _anchorOxPtr = calloc<Float>();
  final Pointer<Float> _anchorOyPtr = calloc<Float>();
  final Pointer<Float> _anchorScalePtr = calloc<Float>();
  final Pointer<Float> _anchorOvXPtr = calloc<Float>();
  final Pointer<Float> _anchorOvYPtr = calloc<Float>();

  MiNoteFfi._(this._lib) {
    _engineNew = _lib.lookupFunction<_EngineNewNative, _EngineNewDart>('minote_engine_new');
    _engineFree = _lib.lookupFunction<_EngineFreeNative, _EngineFreeDart>('minote_engine_free');
    _freeStr = _lib.lookupFunction<_FreeStrNative, _FreeStrDart>('minote_free_string');
    _dispatchJson =
        _lib.lookupFunction<_DispatchJsonNative, _DispatchJsonDart>('minote_dispatch_json');
    _getHudJson =
        _lib.lookupFunction<_GetHudJsonNative, _GetHudJsonDart>('minote_get_hud_json');
    _penInput = _lib.lookupFunction<_PenInputNative, _PenInputDart>('minote_pen_input');
    _penInputBatch = _lib.lookupFunction<_PenInputBatchNative, _PenInputBatchDart>(
      'minote_pen_input_batch',
    );
    _scroll = _lib.lookupFunction<_ScrollNative, _ScrollDart>('minote_scroll');
    _resize = _lib.lookupFunction<_ResizeNative, _ResizeDart>('minote_resize_canvas');
    _pollPdf = _lib.lookupFunction<_PollPdfNative, _PollPdfDart>('minote_poll_pdf');
    _renderFrame =
        _lib.lookupFunction<_RenderFrameNative, _RenderFrameDart>('minote_render_frame');
    _renderThumb =
        _lib.lookupFunction<_RenderThumbNative, _RenderThumbDart>('minote_render_thumbnail');
    _getLiveStrokePoints = _lib.lookupFunction<_GetLiveStrokePointsNative,
        _GetLiveStrokePointsDart>('minote_get_live_stroke_points');
    _attachHwnd = _lib.lookupFunction<_AttachHwndNative, _AttachHwndDart>('minote_attach_hwnd');
    _setCanvasBounds = _lib.lookupFunction<_SetCanvasBoundsNative, _SetCanvasBoundsDart>(
        'minote_set_canvas_bounds');
    _pollHwPen = _lib.lookupFunction<_PollHwPenNative, _PollHwPenDart>('minote_poll_hw_pen');
    _requestRenderAsync = _lib.lookupFunction<_RequestRenderAsyncNative, _RequestRenderAsyncDart>(
        'minote_request_render_async');
    _pollRenderedFrame = _lib.lookupFunction<_PollRenderedFrameNative, _PollRenderedFrameDart>(
        'minote_poll_rendered_frame');
    _getRenderedFrameAnchor =
        _lib.lookupFunction<_GetRenderedFrameAnchorNative, _GetRenderedFrameAnchorDart>(
            'minote_get_rendered_frame_anchor');
    _getPageScreenXform =
        _lib.lookupFunction<_GetPageScreenXformNative, _GetPageScreenXformDart>(
            'minote_get_page_screen_xform');
  }

  static MiNoteFfi open(String dataDir) {
    final candidates = Platform.isAndroid
        ? const ['libminote_ffi.so']
        : <String>[
            '${File(Platform.resolvedExecutable).parent.path}${Platform.pathSeparator}minote_ffi.dll',
            if (kDebugMode) 'minote_ffi.dll',
          ];
    DynamicLibrary? loaded;
    Object? lastErr;
    for (final path in candidates) {
      if (Platform.isAndroid ||
          File(path).existsSync() ||
          (kDebugMode && path == 'minote_ffi.dll')) {
        try {
          loaded = DynamicLibrary.open(path);
          break;
        } catch (e) {
          lastErr = e;
        }
      }
    }
    if (loaded == null) {
      throw StateError('Unable to load MiNotes native core library: $lastErr');
    }
    final ffi = MiNoteFfi._(loaded);
    final ptr = dataDir.toNativeUtf8();
    try {
      ffi._handle = ffi._engineNew(ptr);
    } finally {
      calloc.free(ptr);
    }
    if (ffi._handle == nullptr) {
      throw StateError('minote_engine_new returned null');
    }
    return ffi;
  }

  Map<String, dynamic> dispatch(Map<String, dynamic> command) {
    if (_handle == nullptr) return const {};
    final encoded = jsonEncode(command).toNativeUtf8();
    Pointer<Utf8> resPtr = nullptr;
    try {
      resPtr = _dispatchJson(_handle, encoded);
      if (resPtr == nullptr) return const {};
      final raw = resPtr.toDartString();
      return jsonDecode(raw) as Map<String, dynamic>;
    } finally {
      calloc.free(encoded);
      if (resPtr != nullptr) {
        _freeStr(resPtr);
      }
    }
  }

  Map<String, dynamic> getHud() {
    if (_handle == nullptr) return const {};
    Pointer<Utf8> resPtr = nullptr;
    try {
      resPtr = _getHudJson(_handle);
      if (resPtr == nullptr) return const {};
      final raw = resPtr.toDartString();
      return jsonDecode(raw) as Map<String, dynamic>;
    } finally {
      if (resPtr != nullptr) {
        _freeStr(resPtr);
      }
    }
  }

  bool penInput({
    required int kindCode,
    required double x,
    required double y,
    required double pressure,
    required double tiltX,
    required double tiltY,
    required bool hover,
    required bool barrel,
    required bool eraser,
    required int pointerKind,
    required int timestampUs,
  }) {
    if (_handle == nullptr) return false;
    return _penInput(
          _handle,
          kindCode,
          x,
          y,
          pressure,
          tiltX,
          tiltY,
          hover ? 1 : 0,
          barrel ? 1 : 0,
          eraser ? 1 : 0,
          pointerKind,
          timestampUs,
        ) !=
        0;
  }

  /// Sends a chronological batch of stylus/pointer samples to Rust in a single FFI call.
  bool penInputBatch(List<PenSamplePacket> samples) {
    if (_handle == nullptr || samples.isEmpty) return false;
    final ptr = calloc<NativePenSample>(samples.length);
    try {
      for (var i = 0; i < samples.length; i++) {
        final s = samples[i];
        ptr[i]
          ..kindCode = s.kindCode
          ..pointerKind = s.pointerKind
          ..x = s.x
          ..y = s.y
          ..pressure = s.pressure
          ..tiltX = s.tiltX
          ..tiltY = s.tiltY
          ..hover = s.hover ? 1 : 0
          ..barrel = s.barrel ? 1 : 0
          ..eraser = s.eraser ? 1 : 0
          ..timestampUs = s.timestampUs;
      }
      return _penInputBatch(_handle, ptr, samples.length) != 0;
    } finally {
      calloc.free(ptr);
    }
  }

  bool scroll({
    required double dx,
    required double dy,
    required bool ctrl,
    required double x,
    required double y,
  }) {
    if (_handle == nullptr) return false;
    return _scroll(_handle, dx, dy, ctrl ? 1 : 0, x, y) != 0;
  }

  /// Continuous pinch-zoom anchored directly at screen focal point `(x, y)`.
  bool zoomAt({
    required double factor,
    required double x,
    required double y,
  }) {
    if (_handle == nullptr) return false;
    return _scroll(_handle, 0.0, factor.clamp(0.5, 2.0), 2, x, y) != 0;
  }

  bool resizeCanvas(double w, double h) {
    if (_handle == nullptr) return false;
    return _resize(_handle, w, h) != 0;
  }

  bool pollPdf() {
    if (_handle == nullptr) return false;
    return _pollPdf(_handle) != 0;
  }

  void attachHwnd(int hwnd) {
    if (_handle == nullptr || hwnd == 0) return;
    _attachHwnd(_handle, hwnd);
  }

  void setCanvasBounds(double x, double y, double w, double h) {
    if (_handle == nullptr) return;
    _setCanvasBounds(_handle, x, y, w, h);
  }

  int pollHwPen() {
    if (_handle == nullptr) return 0;
    return _pollHwPen(_handle);
  }

  int requestRenderAsync() {
    if (_handle == nullptr) return 0;
    return _requestRenderAsync(_handle);
  }

  RenderedBuffer? pollRenderedFrame() {
    if (_handle == nullptr) return null;
    final ptr = _pollRenderedFrame(_handle, _frameWPtr, _frameHPtr, _frameLenPtr, _frameGenPtr);
    final w = _frameWPtr.value;
    final h = _frameHPtr.value;
    final len = _frameLenPtr.value;
    if (ptr == nullptr || w == 0 || h == 0 || len < w * h * 4) return null;
    final copy = Uint8List.fromList(ptr.asTypedList(len));
    return RenderedBuffer(
      w,
      h,
      copy,
      generation: _frameGenPtr.value,
      anchor: _readFrameAnchor(),
    );
  }

  /// Zero-copy view into the latest rendered RGBA8 frame for immediate `ui.decodeImageFromPixels`.
  @Deprecated('Use pollRenderedFrame() to avoid raw pointer lifetime hazards')
  RenderedBuffer? pollRenderedFrameZeroCopy() {
    if (_handle == nullptr) return null;
    final ptr = _pollRenderedFrame(_handle, _frameWPtr, _frameHPtr, _frameLenPtr, _frameGenPtr);
    final w = _frameWPtr.value;
    final h = _frameHPtr.value;
    final len = _frameLenPtr.value;
    if (ptr == nullptr || w == 0 || h == 0 || len < w * h * 4) return null;
    return RenderedBuffer(
      w,
      h,
      ptr.asTypedList(len),
      generation: _frameGenPtr.value,
      anchor: _readFrameAnchor(),
    );
  }

  PageScreenXform? _readFrameAnchor() {
    if (_getRenderedFrameAnchor(
          _handle,
          _anchorPagePtr,
          _anchorOxPtr,
          _anchorOyPtr,
          _anchorScalePtr,
          _anchorOvXPtr,
          _anchorOvYPtr,
        ) ==
        0) {
      return null;
    }
    return PageScreenXform(
      _anchorPagePtr.value,
      _anchorOxPtr.value,
      _anchorOyPtr.value,
      _anchorScalePtr.value,
      overscanX: _anchorOvXPtr.value,
      overscanY: _anchorOvYPtr.value,
    );
  }

  PageScreenXform? getPageScreenXform(int pageIndex) {
    if (_handle == nullptr || pageIndex < 0) return null;
    if (_getPageScreenXform(
          _handle,
          pageIndex,
          _anchorOxPtr,
          _anchorOyPtr,
          _anchorScalePtr,
        ) ==
        0) {
      return null;
    }
    return PageScreenXform(
      pageIndex,
      _anchorOxPtr.value,
      _anchorOyPtr.value,
      _anchorScalePtr.value,
    );
  }

  RenderedBuffer? renderFrame() {
    if (_handle == nullptr) return null;
    final ptr = _renderFrame(_handle, _frameWPtr, _frameHPtr, _frameLenPtr);
    return _copyFrameBuffer(ptr, _frameWPtr.value, _frameHPtr.value, _frameLenPtr.value);
  }

  RenderedBuffer? _copyFrameBuffer(
    Pointer<Uint8> ptr,
    int w,
    int h,
    int len, {
    int generation = 0,
  }) {
    if (ptr == nullptr || w == 0 || h == 0 || len < w * h * 4) return null;
    final copy = Uint8List.fromList(ptr.asTypedList(len));
    return RenderedBuffer(w, h, copy, generation: generation);
  }

  Uint8List? renderThumbnail(int pageIndex, int w, int h) {
    if (_handle == nullptr) return null;
    final outLen = calloc<Size>();
    try {
      final ptr = _renderThumb(_handle, pageIndex, w, h, outLen);
      if (ptr == nullptr) return null;
      final len = outLen.value;
      if (len <= 0 || len > w * h * 4 || (len % 4) != 0) return null;
      return Uint8List.fromList(ptr.asTypedList(len));
    } finally {
      calloc.free(outLen);
    }
  }

  Float32List? getLiveStrokePoints() {
    if (_handle == nullptr) return null;
    final ptr = _getLiveStrokePoints(_handle, _liveLenPtr);
    final len = _liveLenPtr.value;
    if (ptr == nullptr || len < 3) return null;
    return Float32List.fromList(ptr.asTypedList(len));
  }

  void dispose() {
    if (_handle != nullptr) {
      _engineFree(_handle);
      _handle = nullptr;
    }
    calloc.free(_liveLenPtr);
    calloc.free(_frameWPtr);
    calloc.free(_frameHPtr);
    calloc.free(_frameLenPtr);
    calloc.free(_frameGenPtr);
    calloc.free(_anchorPagePtr);
    calloc.free(_anchorOxPtr);
    calloc.free(_anchorOyPtr);
    calloc.free(_anchorScalePtr);
    calloc.free(_anchorOvXPtr);
    calloc.free(_anchorOvYPtr);
  }
}
