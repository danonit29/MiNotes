import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'core/state/app_state.dart';
import 'core/theme/design_tokens.dart';
import 'ui/screens/editor_screen.dart';
import 'ui/screens/library_screen.dart';

void main(List<String> args) {
  WidgetsFlutterBinding.ensureInitialized();
  PaintingBinding.instance.imageCache.maximumSizeBytes = 48 << 20;
  int? smokeExitMs;
  for (var i = 0; i < args.length; i++) {
    final arg = args[i];
    if (arg.startsWith('--smoke-exit-ms=')) {
      smokeExitMs = int.tryParse(arg.substring('--smoke-exit-ms='.length));
    } else if (arg == '--smoke-exit-ms' && i + 1 < args.length) {
      smokeExitMs = int.tryParse(args[i + 1]);
      i++;
    }
  }
  runApp(MiNoteApp(smokeExitMs: smokeExitMs));
}

class MiNoteApp extends StatefulWidget {
  final int? smokeExitMs;
  const MiNoteApp({super.key, this.smokeExitMs});

  @override
  State<MiNoteApp> createState() => _MiNoteAppState();
}

class _MiNoteAppState extends State<MiNoteApp> with WidgetsBindingObserver {
  late final MiNoteController _controller;
  final FocusNode _searchFocusNode = FocusNode();
  Timer? _smokeTimer;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _controller = MiNoteController();
    HardwareKeyboard.instance.addHandler(_handleGlobalKeyEvent);
    final exitMs = widget.smokeExitMs;
    if (exitMs != null && exitMs > 0) {
      _smokeTimer = Timer(Duration(milliseconds: exitMs), () {
        _controller.dispose();
        exit(0);
      });
    }
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _controller.handleAppLifecycleState(state);
  }

  bool _handleGlobalKeyEvent(KeyEvent event) {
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

    if (event is KeyDownEvent && !ctrl && !shift && key == LogicalKeyboardKey.f11) {
      _controller.toggleFocusMode();
      return true;
    }
    if (event is KeyDownEvent && ctrl && !shift && key == LogicalKeyboardKey.keyW) {
      final docId = _controller.activeDocId;
      if (docId != null) {
        _controller.dispatch({'cmd': 'close_tab', 'id': docId});
      }
      return true;
    }
    if (event is KeyDownEvent && ctrl && !shift && key == LogicalKeyboardKey.keyE) {
      _controller.requestToggleExportMenu();
      return true;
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
    if (event is KeyDownEvent &&
        ctrl &&
        !shift &&
        key == LogicalKeyboardKey.keyC &&
        !_controller.activeIsTextDoc) {
      _controller.copyActiveTextBox();
      return true;
    }
    if (event is KeyDownEvent &&
        ctrl &&
        !shift &&
        key == LogicalKeyboardKey.keyV &&
        !_controller.activeIsTextDoc) {
      _controller.pasteTextBox();
      return true;
    }
    return false;
  }

  @override
  void dispose() {
    HardwareKeyboard.instance.removeHandler(_handleGlobalKeyEvent);
    WidgetsBinding.instance.removeObserver(this);
    _smokeTimer?.cancel();
    _searchFocusNode.dispose();
    _controller.dispose();
    super.dispose();
  }

  ThemeData _buildTheme(MiNoteTokens t) {
    final brightness = t.isDark ? Brightness.dark : Brightness.light;
    return ThemeData(
      useMaterial3: true,
      brightness: brightness,
      fontFamily: 'Segoe UI',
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
        waitDuration: const Duration(milliseconds: 450),
        textStyle: TextStyle(
          color: t.textPrimary,
          fontSize: 11.5,
          fontWeight: FontWeight.w500,
        ),
        decoration: BoxDecoration(
          color: t.surface,
          borderRadius: BorderRadius.circular(6),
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
        return MaterialApp(
          title: 'MiNotes',
          debugShowCheckedModeBanner: false,
          theme: _buildTheme(t),
          home: Focus(
            autofocus: true,
            child: Scaffold(
              backgroundColor: t.appBg,
              body: AnimatedSwitcher(
                duration: const Duration(milliseconds: 180),
                switchInCurve: Curves.easeOutCubic,
                switchOutCurve: Curves.easeInCubic,
                transitionBuilder: (child, anim) {
                  final scale = Tween<double>(begin: 0.992, end: 1.0).animate(
                    anim,
                  );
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
        );
      },
    );
  }
}
