import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:minote_android/core/state/app_state.dart';
import 'package:minote_android/core/theme/design_tokens.dart';
import 'package:minote_android/ui/widgets/window_chrome.dart';

void main() {
  test('MiNoteTokens exposes expected dark and light accents', () {
    final dark = MiNoteTokens.of(true);
    final light = MiNoteTokens.of(false);
    expect(dark.isDark, isTrue);
    expect(light.isDark, isFalse);
    expect(dark.accent, const Color(0xFFD33240));
    expect(light.accent, const Color(0xFFC92332));
  });

  testWidgets('MiNoteBrandMark renders cleanly', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Center(
            child: MiNoteBrandMark(size: 32, tokens: MiNoteTokens.of(true)),
          ),
        ),
      ),
    );
    expect(find.byType(MiNoteBrandMark), findsOneWidget);
  });

  testWidgets('Compact phone tab strip shows tab count badge', (tester) async {
    tester.view.physicalSize = const Size(380, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: MiNoteBrowserTabStrip(
            tokens: MiNoteTokens.of(true),
            tabs: const [
              TabModel(id: '1', title: 'Calculus Notes', isPdf: false, active: true),
              TabModel(id: '2', title: 'Physics.pdf', isPdf: true, active: false),
            ],
            homeActive: false,
            onHomeTap: () {},
            onSwitchTab: (_) {},
            onCloseTab: (_) {},
            onNewTab: () {},
          ),
        ),
      ),
    );
    expect(find.text('Calculus Notes'), findsOneWidget);
    expect(find.text('2'), findsOneWidget);
  });

  test('MiNoteTokens foreground/background pairs meet WCAG AA (>= 4.5:1)', () {
    double contrastRatio(Color fg, Color bg) {
      final l1 = fg.computeLuminance();
      final l2 = bg.computeLuminance();
      final lighter = l1 > l2 ? l1 : l2;
      final darker = l1 > l2 ? l2 : l1;
      return (lighter + 0.05) / (darker + 0.05);
    }

    for (final t in const [MiNoteTokens.dark, MiNoteTokens.light]) {
      final mode = t.isDark ? 'dark' : 'light';
      final bgs = <String, Color>{
        'appBg': t.appBg,
        'sidebar': t.sidebar,
        'surface': t.surface,
        'hover': t.hover,
        'selection': t.selection,
      };
      for (final entry in bgs.entries) {
        expect(
          contrastRatio(t.textPrimary, entry.value),
          greaterThanOrEqualTo(4.5),
          reason: '$mode textPrimary on ${entry.key}',
        );
        expect(
          contrastRatio(t.textSecondary, entry.value),
          greaterThanOrEqualTo(4.5),
          reason: '$mode textSecondary on ${entry.key}',
        );
        expect(
          contrastRatio(t.accentText, entry.value),
          greaterThanOrEqualTo(4.5),
          reason: '$mode accentText on ${entry.key}',
        );
      }
      expect(
        contrastRatio(Colors.white, t.accent),
        greaterThanOrEqualTo(4.5),
        reason: '$mode white text on accent fill',
      );
    }
  });
}
