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

class _MiNoteAppState extends State<MiNoteApp> {
  late final MiNoteController _controller;
  final FocusNode _searchFocusNode = FocusNode();
  Timer? _smokeTimer;

  @override
  void initState() {
    super.initState();
    _controller = MiNoteController();
    final exitMs = widget.smokeExitMs;
    if (exitMs != null && exitMs > 0) {
      _smokeTimer = Timer(Duration(milliseconds: exitMs), () {
        _controller.dispose();
        exit(0);
      });
    }
  }

  @override
  void dispose() {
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
          home: CallbackShortcuts(
            bindings: <ShortcutActivator, VoidCallback>{
              const SingleActivator(LogicalKeyboardKey.keyK, control: true):
                  () {
                if (!_controller.inEditor) {
                  _searchFocusNode.requestFocus();
                }
              },
              const SingleActivator(LogicalKeyboardKey.keyZ, control: true):
                  () {
                if (_controller.inEditor) {
                  _controller.dispatch({'cmd': 'undo'});
                }
              },
              const SingleActivator(LogicalKeyboardKey.keyY, control: true):
                  () {
                if (_controller.inEditor) {
                  _controller.dispatch({'cmd': 'redo'});
                }
              },
              const SingleActivator(
                LogicalKeyboardKey.keyZ,
                control: true,
                shift: true,
              ): () {
                if (_controller.inEditor) {
                  _controller.dispatch({'cmd': 'redo'});
                }
              },
              const SingleActivator(LogicalKeyboardKey.f11): () {
                if (_controller.inEditor) {
                  _controller.toggleFocusMode();
                }
              },
              const SingleActivator(LogicalKeyboardKey.keyW, control: true):
                  () {
                final docId = _controller.activeDocId;
                if (docId != null) {
                  _controller.dispatch({'cmd': 'close_tab', 'id': docId});
                }
              },
              const SingleActivator(LogicalKeyboardKey.delete): () {
                if (_controller.inEditor &&
                    !_controller.activeIsTextDoc &&
                    FocusManager.instance.primaryFocus?.context?.widget
                        is! EditableText) {
                  _controller.dispatch({'cmd': 'delete_selection'});
                }
              },
              const SingleActivator(LogicalKeyboardKey.keyC, control: true):
                  () {
                if (_controller.inEditor &&
                    !_controller.activeIsTextDoc &&
                    FocusManager.instance.primaryFocus?.context?.widget
                        is! EditableText) {
                  _controller.copyActiveTextBox();
                }
              },
              const SingleActivator(LogicalKeyboardKey.keyV, control: true):
                  () {
                if (_controller.inEditor &&
                    !_controller.activeIsTextDoc &&
                    FocusManager.instance.primaryFocus?.context?.widget
                        is! EditableText) {
                  _controller.pasteTextBox();
                }
              },
            },
            child: Focus(
              autofocus: true,
              child: Scaffold(
                backgroundColor: t.appBg,
                body: AnimatedSwitcher(
                  duration: const Duration(milliseconds: 220),
                  switchInCurve: Curves.easeOutCubic,
                  switchOutCurve: Curves.easeInCubic,
                  transitionBuilder: (child, anim) {
                    final scale = Tween<double>(begin: 0.99, end: 1.0).animate(
                      anim,
                    );
                    return FadeTransition(
                      opacity: anim,
                      child: ScaleTransition(scale: scale, child: child),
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
