import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/theme/design_tokens.dart';
import '../widgets/lucide_icons.dart';

class ExportImageOptions {
  final String scope; // 'current' | 'all'
  final String format; // 'png' | 'jpg'
  final double dpi;
  final bool useReadingColors;

  const ExportImageOptions({
    required this.scope,
    required this.format,
    required this.dpi,
    required this.useReadingColors,
  });
}

class ExportImageDialog extends StatefulWidget {
  final MiNoteTokens tokens;
  final int currentPage;
  final int pageCount;
  final bool showReadingColorsOption;
  final String readingModeLabel;

  const ExportImageDialog({
    super.key,
    required this.tokens,
    required this.currentPage,
    required this.pageCount,
    required this.showReadingColorsOption,
    required this.readingModeLabel,
  });

  @override
  State<ExportImageDialog> createState() => _ExportImageDialogState();
}

class _ExportImageDialogState extends State<ExportImageDialog> {
  String _scope = 'current';
  String _format = 'png';
  double _dpi = 200.0;
  bool _useReadingColors = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.tokens;
    final viewportSz = MediaQuery.sizeOf(context);
    final dlgW = math.min(480.0, viewportSz.width * 0.92);
    final currentPageLabel = 'Page ${widget.currentPage + 1}';

    return Dialog(
      backgroundColor: t.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(16),
        side: BorderSide(color: t.border),
      ),
      child: ConstrainedBox(
        constraints: BoxConstraints(
          maxWidth: dlgW,
          maxHeight: viewportSz.height * 0.9,
        ),
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  LucideIcon(MiIcon.image, color: t.accent, size: 20),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Text(
                      'Export as Image',
                      style: TextStyle(
                        color: t.textPrimary,
                        fontSize: 17,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                  IconButton(
                    icon: LucideIcon(MiIcon.close, size: 17, color: t.textSecondary),
                    onPressed: () => Navigator.of(context).pop(),
                  ),
                ],
              ),
              Divider(color: t.border, height: 18),
              Flexible(
                child: SingleChildScrollView(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      _OptionGroup(
                        label: 'Pages',
                        tokens: t,
                        child: Wrap(
                          spacing: 8,
                          runSpacing: 6,
                          children: [
                            _OptionChip(
                              label: 'Current ($currentPageLabel)',
                              selected: _scope == 'current',
                              tokens: t,
                              onTap: () => setState(() => _scope = 'current'),
                            ),
                            if (widget.pageCount > 1)
                              _OptionChip(
                                label: 'All Pages (${widget.pageCount})',
                                selected: _scope == 'all',
                                tokens: t,
                                onTap: () => setState(() => _scope = 'all'),
                              ),
                          ],
                        ),
                      ),
                      const SizedBox(height: 12),
                      _OptionGroup(
                        label: 'Format',
                        tokens: t,
                        child: Wrap(
                          spacing: 8,
                          runSpacing: 6,
                          children: [
                            _OptionChip(
                              label: 'PNG (Crisp)',
                              selected: _format == 'png',
                              tokens: t,
                              onTap: () => setState(() => _format = 'png'),
                            ),
                            _OptionChip(
                              label: 'JPEG (Smaller)',
                              selected: _format == 'jpg',
                              tokens: t,
                              onTap: () => setState(() => _format = 'jpg'),
                            ),
                          ],
                        ),
                      ),
                      const SizedBox(height: 12),
                      _OptionGroup(
                        label: 'Resolution',
                        tokens: t,
                        child: Wrap(
                          spacing: 8,
                          runSpacing: 6,
                          children: [
                            for (final d in const [150.0, 200.0, 300.0])
                              _OptionChip(
                                label: '${d.toInt()} DPI',
                                selected: _dpi == d,
                                tokens: t,
                                onTap: () => setState(() => _dpi = d),
                              ),
                          ],
                        ),
                      ),
                      if (widget.showReadingColorsOption) ...[
                        const SizedBox(height: 10),
                        InkWell(
                          borderRadius: BorderRadius.circular(8),
                          onTap: () => setState(() => _useReadingColors = !_useReadingColors),
                          child: Padding(
                            padding: const EdgeInsets.symmetric(vertical: 2),
                            child: Row(
                              children: [
                                Checkbox(
                                  value: _useReadingColors,
                                  activeColor: t.accent,
                                  visualDensity: VisualDensity.compact,
                                  onChanged: (v) => setState(() => _useReadingColors = v ?? false),
                                ),
                                Expanded(
                                  child: Text(
                                    'Include reading colors (${widget.readingModeLabel})',
                                    style: TextStyle(color: t.textPrimary, fontSize: 12.5),
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
              const SizedBox(height: 16),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  TextButton(
                    onPressed: () => Navigator.of(context).pop(),
                    child: Text('Cancel', style: TextStyle(color: t.textSecondary)),
                  ),
                  const SizedBox(width: 8),
                  ElevatedButton.icon(
                    style: ElevatedButton.styleFrom(
                      backgroundColor: t.accent,
                      foregroundColor: Colors.white,
                      elevation: 0,
                      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
                      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(9)),
                    ),
                    icon: const LucideIcon(MiIcon.exportDoc, size: 15, color: Colors.white),
                    label: Text(
                      _scope == 'all' ? 'Choose Folder...' : 'Export ${_format.toUpperCase()}',
                      style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600),
                    ),
                    onPressed: () => Navigator.of(context).pop(
                      ExportImageOptions(
                        scope: _scope,
                        format: _format,
                        dpi: _dpi,
                        useReadingColors: _useReadingColors,
                      ),
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _OptionGroup extends StatelessWidget {
  final String label;
  final MiNoteTokens tokens;
  final Widget child;
  const _OptionGroup({
    required this.label,
    required this.tokens,
    required this.child,
  });

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          label,
          style: TextStyle(
            color: tokens.textSecondary,
            fontSize: 11.5,
            fontWeight: FontWeight.w600,
          ),
        ),
        const SizedBox(height: 7),
        child,
      ],
    );
  }
}

class _OptionChip extends StatelessWidget {
  final String label;
  final bool selected;
  final MiNoteTokens tokens;
  final VoidCallback onTap;
  const _OptionChip({
    required this.label,
    required this.selected,
    required this.tokens,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return ChoiceChip(
      label: Text(label),
      selected: selected,
      visualDensity: VisualDensity.compact,
      materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
      selectedColor: tokens.selection,
      backgroundColor: tokens.appBg,
      side: BorderSide(color: selected ? tokens.accent : tokens.border),
      labelStyle: TextStyle(
        color: selected ? tokens.accent : tokens.textPrimary,
        fontSize: 12.5,
        fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
      ),
      onSelected: (_) => onTap(),
    );
  }
}
