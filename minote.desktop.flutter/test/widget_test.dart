import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:minote_app/core/state/app_state.dart';
import 'package:minote_app/core/theme/design_tokens.dart';
import 'package:minote_app/ui/dialogs/export_image_dialog.dart';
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

  testWidgets('MiNoteBrowserTabStrip renders Home, tabs, + and handles overflow cleanly',
      (WidgetTester tester) async {
    String? switched;
    String? closed;
    String? renamedId;
    String? renamedTitle;
    var created = 0;
    var wentHome = false;

    final tabs = [
      const TabModel(
        id: '1',
        title: 'Calculus Notes',
        isPdf: false,
        active: true,
        lastEdit: '1 m ago',
      ),
      const TabModel(id: '2', title: 'University Physics.pdf', isPdf: true, active: false),
      const TabModel(id: '3', title: 'Linear Algebra Notes Long Title', isPdf: false, active: false),
      const TabModel(id: '4', title: 'Untitled Whiteboard', isPdf: false, active: false),
    ];

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          backgroundColor: MiNoteTokens.dark.appBg,
          body: SizedBox(
            width: 720,
            child: MiNoteBrowserTabStrip(
              tokens: MiNoteTokens.dark,
              tabs: tabs,
              homeActive: false,
              onHomeTap: () => wentHome = true,
              onSwitchTab: (id) => switched = id,
              onCloseTab: (id) => closed = id,
              onNewTab: () => created++,
              onRenameTab: (id, title) {
                renamedId = id;
                renamedTitle = title;
              },
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byIcon(Icons.home_outlined), findsOneWidget);
    expect(find.text('Calculus Notes'), findsOneWidget);
    expect(find.text('University Physics.pdf'), findsOneWidget);
    expect(find.byIcon(Icons.add_rounded), findsOneWidget);
    expect(find.byIcon(Icons.keyboard_arrow_down_rounded), findsOneWidget);

    await tester.tap(find.byIcon(Icons.home_outlined));
    await tester.tap(find.text('University Physics.pdf'));
    await tester.tap(find.byIcon(Icons.add_rounded));
    await tester.tap(find.byIcon(Icons.close_rounded).first);
    await tester.pumpAndSettle();

    expect(wentHome, isTrue);
    expect(switched, '2');
    expect(closed, '1');
    expect(created, 1);

    await tester.tap(find.byIcon(Icons.keyboard_arrow_down_rounded));
    await tester.pumpAndSettle();

    expect(find.text('Last edit'), findsOneWidget);
    expect(find.text('1 m ago'), findsOneWidget);
    expect(find.text('Saved for offline'), findsOneWidget);
    expect(find.text('Ready'), findsOneWidget);
    expect(find.text('Rename'), findsOneWidget);

    await tester.tap(find.text('Rename'));
    await tester.pumpAndSettle();

    await tester.enterText(find.byType(TextField), 'Renamed Notes');
    await tester.pump();
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();

    expect(renamedId, '1');
    expect(renamedTitle, 'Renamed Notes');
  });

  test('UxMetricsCollector computes P50 and P95 across 6 interaction KPIs', () {
    final metrics = UxMetricsCollector();
    for (final v in [4.0, 8.0, 12.0, 20.0, 40.0]) {
      metrics.recordTtfc(v);
    }
    metrics.recordImeK2p(2.5);
    metrics.recordToolSwitch(1.2);

    final snap = metrics.snapshot();
    expect(snap.length, 6);
    final ttfc = snap.firstWhere((m) => m.id == 'TTFC');
    expect(ttfc.count, 5);
    expect(ttfc.p50, 12.0);
    expect(ttfc.p95, 40.0);
  });

  testWidgets('AnimatedIconBtn exposes Semantics label and activates via keyboard',
      (WidgetTester tester) async {
    var tapped = 0;
    final handle = tester.ensureSemantics();
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: AnimatedIconBtn(
            icon: Icons.edit_rounded,
            tooltip: 'Edit Note',
            active: true,
            tokens: MiNoteTokens.dark,
            onTap: () => tapped++,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.bySemanticsLabel('Edit Note'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(tapped, 1);
    handle.dispose();
  });

  testWidgets('ExportImageDialog returns chosen scope, format and DPI options',
      (WidgetTester tester) async {
    ExportImageOptions? result;
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) => Scaffold(
            body: Center(
              child: ElevatedButton(
                onPressed: () async {
                  result = await showDialog<ExportImageOptions>(
                    context: context,
                    builder: (_) => const ExportImageDialog(
                      tokens: MiNoteTokens.dark,
                      currentPage: 1,
                      pageCount: 5,
                      showReadingColorsOption: true,
                      readingModeLabel: 'sepia',
                    ),
                  );
                },
                child: const Text('Open'),
              ),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.text('Open'));
    await tester.pumpAndSettle();

    expect(find.text('Export as Image'), findsOneWidget);
    await tester.tap(find.text('All Pages (5)'));
    await tester.tap(find.text('JPEG (Smaller)'));
    await tester.tap(find.text('300 DPI'));
    await tester.tap(find.text('Include reading colors (sepia)'));
    await tester.pumpAndSettle();

    await tester.tap(find.text('Choose Folder...'));
    await tester.pumpAndSettle();

    expect(result, isNotNull);
    expect(result!.scope, 'all');
    expect(result!.format, 'jpg');
    expect(result!.dpi, 300.0);
    expect(result!.useReadingColors, isTrue);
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
