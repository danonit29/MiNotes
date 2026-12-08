import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:minote_app/core/theme/design_tokens.dart';
import 'package:minote_app/ui/widgets/window_chrome.dart';

void main() {
  test('MiNoteTokens match design specification for Dark and Light modes', () {
    expect(MiNoteTokens.dark.appBg, const Color(0xFF141416));
    expect(MiNoteTokens.dark.sidebar, const Color(0xFF1C1C1F));
    expect(MiNoteTokens.dark.surface, const Color(0xFF242427));
    expect(MiNoteTokens.dark.accent, const Color(0xFFD33240));

    expect(MiNoteTokens.light.appBg, const Color(0xFFFAFAFC));
    expect(MiNoteTokens.light.sidebar, const Color(0xFFF2F2F5));
    expect(MiNoteTokens.light.surface, const Color(0xFFFFFFFF));
    expect(MiNoteTokens.light.accent, const Color(0xFFC92332));
  });

  testWidgets('Shared window chrome widgets toggle theme cleanly',
      (WidgetTester tester) async {
    var dark = true;

    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) {
          final tokens = MiNoteTokens.of(dark);
          return MaterialApp(
            home: Scaffold(
              backgroundColor: tokens.appBg,
              body: Row(
                children: [
                  MiNoteBrandMark(size: 28, tokens: tokens),
                  const Text('MiNote'),
                  ThemePillToggle(
                    isDark: dark,
                    tokens: tokens,
                    onToggle: () => setState(() => dark = !dark),
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );

    expect(find.text('MiNote'), findsOneWidget);
    expect(find.byIcon(Icons.wb_sunny_outlined), findsOneWidget);

    await tester.tap(find.byIcon(Icons.wb_sunny_outlined));
    await tester.pumpAndSettle();

    expect(dark, isFalse);
  });
}
