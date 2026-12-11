import 'dart:ffi';
import 'dart:io';

typedef _GetActiveWindowNative = IntPtr Function();
typedef _GetActiveWindowDart = int Function();
typedef _ReleaseCaptureNative = Int32 Function();
typedef _ReleaseCaptureDart = int Function();
typedef _SendMessageNative = IntPtr Function(IntPtr, Uint32, IntPtr, IntPtr);
typedef _SendMessageDart = int Function(int, int, int, int);
typedef _PostMessageNative = Int32 Function(IntPtr, Uint32, IntPtr, IntPtr);
typedef _PostMessageDart = int Function(int, int, int, int);
typedef _ShowWindowNative = Int32 Function(IntPtr, Int32);
typedef _ShowWindowDart = int Function(int, int);
typedef _IsZoomedNative = Int32 Function(IntPtr);
typedef _IsZoomedDart = int Function(int);

class Win32WindowControls {
  Win32WindowControls._();

  static DynamicLibrary? _user32;
  static bool _initDone = false;
  static _GetActiveWindowDart? _getActiveWindow;
  static _ReleaseCaptureDart? _releaseCapture;
  static _SendMessageDart? _sendMessage;
  static _PostMessageDart? _postMessage;
  static _ShowWindowDart? _showWindow;
  static _IsZoomedDart? _isZoomed;

  static void _ensureInit() {
    if (_initDone) return;
    _initDone = true;
    if (!Platform.isWindows) return;
    try {
      final lib = DynamicLibrary.open('user32.dll');
      _user32 = lib;
      _getActiveWindow =
          lib.lookupFunction<_GetActiveWindowNative, _GetActiveWindowDart>('GetActiveWindow');
      _releaseCapture =
          lib.lookupFunction<_ReleaseCaptureNative, _ReleaseCaptureDart>('ReleaseCapture');
      _sendMessage = lib.lookupFunction<_SendMessageNative, _SendMessageDart>('SendMessageW');
      _postMessage = lib.lookupFunction<_PostMessageNative, _PostMessageDart>('PostMessageW');
      _showWindow = lib.lookupFunction<_ShowWindowNative, _ShowWindowDart>('ShowWindow');
      _isZoomed = lib.lookupFunction<_IsZoomedNative, _IsZoomedDart>('IsZoomed');
    } catch (_) {
      _user32 = null;
    }
  }

  static int activeHwnd() => _hwnd();

  static int _hwnd() {
    _ensureInit();
    if (_user32 == null || _getActiveWindow == null) return 0;
    return _getActiveWindow!();
  }

  static void startDrag() {
    final h = _hwnd();
    if (h == 0 || _releaseCapture == null || _sendMessage == null) return;
    _releaseCapture!();
    const wmNcLButtonDown = 0x00A1;
    const htCaption = 2;
    _sendMessage!(h, wmNcLButtonDown, htCaption, 0);
  }

  static void minimize() {
    final h = _hwnd();
    if (h == 0 || _showWindow == null) return;
    const swMinimize = 6;
    _showWindow!(h, swMinimize);
  }

  static void toggleMaximize() {
    final h = _hwnd();
    if (h == 0 || _showWindow == null || _isZoomed == null) return;
    const swMaximize = 3;
    const swRestore = 9;
    _showWindow!(h, _isZoomed!(h) != 0 ? swRestore : swMaximize);
  }

  static void close() {
    final h = _hwnd();
    if (h == 0 || _postMessage == null) return;
    const wmClose = 0x0010;
    _postMessage!(h, wmClose, 0, 0);
  }
}
