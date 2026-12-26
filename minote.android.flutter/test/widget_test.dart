import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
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

  testWidgets('WindowControlsBar renders empty on Android', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: WindowControlsBar(tokens: MiNoteTokens.of(true)),
        ),
      ),
    );
    expect(find.byType(IconButton), findsNothing);
    expect(find.byIcon(Icons.close_rounded), findsNothing);
  });
}
