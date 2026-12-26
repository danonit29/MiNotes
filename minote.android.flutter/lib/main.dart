import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'core/bridge/android_platform.dart';
import 'core/state/app_state.dart';
import 'core/theme/design_tokens.dart';
import 'ui/screens/editor_screen.dart';
import 'ui/screens/library_screen.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  PaintingBinding.instance.imageCache.maximumSizeBytes = 32 << 20;
  AndroidPlatformBridge.applySystemUi(isDark: true);
  final dataDir = await AndroidPlatformBridge.resolveDataDir();
  runApp(MiNoteAndroidApp(dataDir: dataDir));
}

class MiNoteAndroidApp extends StatefulWidget {
  final String dataDir;
  const MiNoteAndroidApp({super.key, required this.dataDir});

  @override
  State<MiNoteAndroidApp> createState() => _MiNoteAndroidAppState();
}

class _MiNoteAndroidAppState extends State<MiNoteAndroidApp> with WidgetsBindingObserver {
  late final MiNoteController _controller;
  final FocusNode _searchFocusNode = FocusNode();

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _controller = MiNoteController(dataDir: widget.dataDir);
    HardwareKeyboard.instance.addHandler(_handleHardwareKeyEvent);
    AndroidPlatformBridge.applySystemUi(isDark: _controller.isDark);
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _controller.handleAppLifecycleState(state);
  }

  bool _handleHardwareKeyEvent(KeyEvent event) {
    if (event is! KeyDownEvent && event is! KeyRepeatEvent) {
      return false;
    }
    final pressed = HardwareKeyboard.instance.logicalKeysPressed;
    final ctrl = pressed.contains(LogicalKeyboardKey.controlLeft) ||
        pressed.contains(LogicalKeyboardKey.controlRight);
    final shift = pressed.contains(LogicalKeyboardKey.shiftLeft) ||
        pressed.contains(LogicalKeyboardKey.shiftRight);
    final alt = pressed.contains(LogicalKeyboardKey.altLeft) ||
        pressed.contains(LogicalKeyboardKey.altRight);
    final meta = pressed.contains(LogicalKeyboardKey.metaLeft) ||
        pressed.contains(LogicalKeyboardKey.metaRight);
    if (alt || meta) {
      return false;
    }

    final key = event.logicalKey;
    if (!_controller.inEditor) {
      if (event is KeyDownEvent && ctrl && !shift && key == LogicalKeyboardKey.keyK) {
        _searchFocusNode.requestFocus();
        return true;
      }
      return false;
    }

    final isEditableFocused =
        FocusManager.instance.primaryFocus?.context?.widget is EditableText;
    if (isEditableFocused) {
      return false;
    }

    if (ctrl && !shift && key == LogicalKeyboardKey.keyZ) {
      _controller.undo();
      return true;
    }
    if ((ctrl && !shift && key == LogicalKeyboardKey.keyY) ||
        (ctrl && shift && key == LogicalKeyboardKey.keyZ)) {
      _controller.redo();
      return true;
    }
    if (event is KeyDownEvent &&
        !ctrl &&
        !shift &&
        key == LogicalKeyboardKey.delete &&
        !_controller.activeIsTextDoc) {
      _controller.dispatch({'cmd': 'delete_selection'});
      return true;
    }
    return false;
  }

  @override
  void dispose() {
    HardwareKeyboard.instance.removeHandler(_handleHardwareKeyEvent);
    WidgetsBinding.instance.removeObserver(this);
    _searchFocusNode.dispose();
    _controller.dispose();
    super.dispose();
  }

  ThemeData _buildTheme(MiNoteTokens t) {
    final brightness = t.isDark ? Brightness.dark : Brightness.light;
    return ThemeData(
      useMaterial3: true,
      brightness: brightness,
      fontFamily: 'Roboto',
      scaffoldBackgroundColor: t.appBg,
      colorScheme: ColorScheme(
        brightness: brightness,
        primary: t.accent,
        onPrimary: Colors.white,
        secondary: t.accent,
        onSecondary: Colors.white,
        error: const Color(0xFFEF4444),
        onError: Colors.white,
        surface: t.surface,
        onSurface: t.textPrimary,
      ),
      dividerColor: t.border,
      tooltipTheme: TooltipThemeData(
        waitDuration: const Duration(milliseconds: 500),
        textStyle: TextStyle(
          color: t.textPrimary,
          fontSize: 12,
          fontWeight: FontWeight.w500,
        ),
        decoration: BoxDecoration(
          color: t.surface,
          borderRadius: BorderRadius.circular(8),
          border: Border.all(color: t.border),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: _controller.shellNotifier,
      builder: (context, _) {
        final t = _controller.tokens;
        AndroidPlatformBridge.applySystemUi(isDark: t.isDark);
        return MaterialApp(
          title: 'MiNotes',
          debugShowCheckedModeBanner: false,
          theme: _buildTheme(t),
          home: PopScope(
            canPop: !_controller.inEditor,
            onPopInvokedWithResult: (didPop, _) {
              if (!didPop && _controller.inEditor) {
                _controller.dispatch({'cmd': 'go_home'});
              }
            },
            child: Scaffold(
              backgroundColor: t.appBg,
              body: SafeArea(
                child: AnimatedSwitcher(
                  duration: const Duration(milliseconds: 180),
                  switchInCurve: Curves.easeOutCubic,
                  switchOutCurve: Curves.easeInCubic,
                  transitionBuilder: (child, anim) {
                    final scale = Tween<double>(begin: 0.992, end: 1.0).animate(anim);
                    return RepaintBoundary(
                      child: FadeTransition(
                        opacity: anim,
                        child: ScaleTransition(scale: scale, child: child),
                      ),
                    );
                  },
                  child: _controller.inEditor
                      ? EditorScreen(
                          key: const ValueKey('editor_screen'),
                          controller: _controller,
                        )
                      : LibraryScreen(
                          key: const ValueKey('library_screen'),
                          controller: _controller,
                          searchFocusNode: _searchFocusNode,
                        ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}
