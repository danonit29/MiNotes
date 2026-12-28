import 'package:material_ui/material_ui.dart';

class MiNoteTokens {
  final bool isDark;
  final Color appBg;
  final Color sidebar;
  final Color surface;
  final Color accent;
  /// High-contrast accent foreground for text/icons on surface, sidebar, hover, and selection (WCAG AA >= 4.5:1).
  final Color accentText;
  final Color textPrimary;
  final Color textSecondary;
  final Color border;
  final Color hover;
  final Color selection;
  final Color folderYellow;

  const MiNoteTokens({
    required this.isDark,
    required this.appBg,
    required this.sidebar,
    required this.surface,
    required this.accent,
    required this.accentText,
    required this.textPrimary,
    required this.textSecondary,
    required this.border,
    required this.hover,
    required this.selection,
    this.folderYellow = const Color(0xFFF5B841),
  });

  static const dark = MiNoteTokens(
    isDark: true,
    appBg: Color(0xFF141416),
    sidebar: Color(0xFF1C1C1F),
    surface: Color(0xFF242427),
    accent: Color(0xFFD33240),
    accentText: Color(0xFFFF7A85),
    textPrimary: Color(0xFFF5F5F5),
    textSecondary: Color(0xFFA1A1AA),
    border: Color(0xFF343438),
    hover: Color(0xFF2C2C30),
    selection: Color(0xFF54252B),
  );

  static const light = MiNoteTokens(
    isDark: false,
    appBg: Color(0xFFFAFAFC),
    sidebar: Color(0xFFF2F2F5),
    surface: Color(0xFFFFFFFF),
    accent: Color(0xFFC92332),
    accentText: Color(0xFFA81522),
    textPrimary: Color(0xFF161618),
    textSecondary: Color(0xFF52525B),
    border: Color(0xFFE4E4E7),
    hover: Color(0xFFEDEDF0),
    selection: Color(0xFFF9DFE2),
  );

  static MiNoteTokens of(bool isDark) => isDark ? dark : light;
}

const List<Color> kInkPalette = [
  Color(0xFF161618),
  Color(0xFFD33240),
  Color(0xFF2563EB),
  Color(0xFF16A34A),
  Color(0xFFFACC15),
  Color(0xFF9333EA),
];
