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
}
