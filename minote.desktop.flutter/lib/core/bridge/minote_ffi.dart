import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:typed_data';
import 'package:ffi/ffi.dart';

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

class RenderedBuffer {
  final int width;
  final int height;
  final Uint8List rgba;
  const RenderedBuffer(this.width, this.height, this.rgba);
}

class MiNoteFfi {
  final DynamicLibrary _lib;
  late final _EngineNewDart _engineNew;
  late final _EngineFreeDart _engineFree;
  late final _FreeStrDart _freeStr;
  late final _DispatchJsonDart _dispatchJson;
  late final _GetHudJsonDart _getHudJson;
  late final _PenInputDart _penInput;
  late final _ScrollDart _scroll;
  late final _ResizeDart _resize;
  late final _PollPdfDart _pollPdf;
  late final _RenderFrameDart _renderFrame;
  late final _RenderThumbDart _renderThumb;
  late final _GetLiveStrokePointsDart _getLiveStrokePoints;

  Pointer<Void> _handle = nullptr;
  final Pointer<Size> _liveLenPtr = calloc<Size>();

  MiNoteFfi._(this._lib) {
    _engineNew = _lib.lookupFunction<_EngineNewNative, _EngineNewDart>('minote_engine_new');
    _engineFree = _lib.lookupFunction<_EngineFreeNative, _EngineFreeDart>('minote_engine_free');
    _freeStr = _lib.lookupFunction<_FreeStrNative, _FreeStrDart>('minote_free_string');
    _dispatchJson =
        _lib.lookupFunction<_DispatchJsonNative, _DispatchJsonDart>('minote_dispatch_json');
    _getHudJson =
        _lib.lookupFunction<_GetHudJsonNative, _GetHudJsonDart>('minote_get_hud_json');
    _penInput = _lib.lookupFunction<_PenInputNative, _PenInputDart>('minote_pen_input');
    _scroll = _lib.lookupFunction<_ScrollNative, _ScrollDart>('minote_scroll');
    _resize = _lib.lookupFunction<_ResizeNative, _ResizeDart>('minote_resize_canvas');
    _pollPdf = _lib.lookupFunction<_PollPdfNative, _PollPdfDart>('minote_poll_pdf');
    _renderFrame =
        _lib.lookupFunction<_RenderFrameNative, _RenderFrameDart>('minote_render_frame');
    _renderThumb =
        _lib.lookupFunction<_RenderThumbNative, _RenderThumbDart>('minote_render_thumbnail');
    _getLiveStrokePoints = _lib.lookupFunction<_GetLiveStrokePointsNative,
        _GetLiveStrokePointsDart>('minote_get_live_stroke_points');
  }

  static MiNoteFfi open(String dataDir) {
    final exeDir = File(Platform.resolvedExecutable).parent.path;
    final candidates = [
      '$exeDir${Platform.pathSeparator}minote_ffi.dll',
      'J:\\MiNotes\\target\\release\\minote_ffi.dll',
      'J:\\MiNotes\\target\\debug\\minote_ffi.dll',
      'minote_ffi.dll',
    ];
    DynamicLibrary? loaded;
    Object? lastErr;
    for (final path in candidates) {
      if (File(path).existsSync() || path == 'minote_ffi.dll') {
        try {
          loaded = DynamicLibrary.open(path);
          break;
        } catch (e) {
          lastErr = e;
        }
      }
    }
    if (loaded == null) {
      throw StateError('Unable to load minote_ffi.dll: $lastErr');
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

  bool resizeCanvas(double w, double h) {
    if (_handle == nullptr) return false;
    return _resize(_handle, w, h) != 0;
  }

  bool pollPdf() {
    if (_handle == nullptr) return false;
    return _pollPdf(_handle) != 0;
  }

  RenderedBuffer? renderFrame() {
    if (_handle == nullptr) return null;
    final outW = calloc<Uint32>();
    final outH = calloc<Uint32>();
    final outLen = calloc<Size>();
    try {
      final ptr = _renderFrame(_handle, outW, outH, outLen);
      if (ptr == nullptr) return null;
      final w = outW.value;
      final h = outH.value;
      final len = outLen.value;
      if (w == 0 || h == 0 || len < w * h * 4) return null;
      final copy = Uint8List.fromList(ptr.asTypedList(len));
      return RenderedBuffer(w, h, copy);
    } finally {
      calloc.free(outW);
      calloc.free(outH);
      calloc.free(outLen);
    }
  }

  Uint8List? renderThumbnail(int pageIndex, int w, int h) {
    if (_handle == nullptr) return null;
    final outLen = calloc<Size>();
    try {
      final ptr = _renderThumb(_handle, pageIndex, w, h, outLen);
      if (ptr == nullptr) return null;
      final len = outLen.value;
      if (len < w * h * 4) return null;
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
  }
}
