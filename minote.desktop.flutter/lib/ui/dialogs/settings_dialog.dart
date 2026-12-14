import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/state/app_state.dart';
import '../../core/theme/design_tokens.dart';

class SettingsDialog extends StatefulWidget {
  final MiNoteController controller;
  const SettingsDialog({super.key, required this.controller});

  @override
  State<SettingsDialog> createState() => _SettingsDialogState();
}

class _SettingsDialogState extends State<SettingsDialog> {
  final List<Offset> _testPoints = [];
  double _lastPressure = 0.0;
  double _lastTiltX = 0.0;
  double _lastTiltY = 0.0;
  bool _hovering = false;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.controller,
      builder: (context, _) {
        final c = widget.controller;
        final t = c.tokens;
        return Dialog(
          backgroundColor: t.surface,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(16),
            side: BorderSide(color: t.border),
          ),
          child: SizedBox(
            width: 640,
            height: 540,
            child: Padding(
              padding: const EdgeInsets.all(22),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Icon(Icons.tune_rounded, color: t.accent, size: 22),
                      const SizedBox(width: 10),
                      Text(
                        'Settings & XP-Pen Calibration',
                        style: TextStyle(
                          color: t.textPrimary,
                          fontSize: 18,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                      const Spacer(),
                      TextButton(
                        onPressed: () => Navigator.of(context).pop(),
                        child: Text('Close', style: TextStyle(color: t.accent)),
                      ),
                    ],
                  ),
                  Divider(color: t.border, height: 22),
                  _SettingRow(
                    label: 'Theme Engine',
                    tokens: t,
                    child: Wrap(
                      spacing: 8,
                      children: [
                        for (final m in ['system', 'dark', 'light'])
                          ChoiceChip(
                            label: Text(m[0].toUpperCase() + m.substring(1)),
                            selected: c.themeMode == m,
                            selectedColor: t.selection,
                            backgroundColor: t.appBg,
                            labelStyle: TextStyle(
                              color: c.themeMode == m
                                  ? t.accent
                                  : t.textPrimary,
                              fontWeight: FontWeight.w600,
                              fontSize: 12,
                            ),
                            side: BorderSide(
                              color: c.themeMode == m ? t.accent : t.border,
                            ),
                            onSelected: (_) => c.dispatch({
                              'cmd': 'set_theme_mode',
                              'mode': m,
                            }),
                          ),
                      ],
                    ),
                  ),
                  const SizedBox(height: 12),
                  _SettingRow(
                    label: 'Pen Input Backend',
                    tokens: t,
                    child: Wrap(
                      spacing: 8,
                      children: [
                        for (final b in [
                          ('auto', 'Auto'),
                          ('windows_ink', 'Windows Ink'),
                          ('wintab', 'WinTab'),
                        ])
                          ChoiceChip(
                            label: Text(b.$2),
                            selected: c.penBackend == b.$1,
                            selectedColor: t.selection,
                            backgroundColor: t.appBg,
                            labelStyle: TextStyle(
                              color: c.penBackend == b.$1
                                  ? t.accent
                                  : t.textPrimary,
                              fontWeight: FontWeight.w600,
                              fontSize: 12,
                            ),
                            side: BorderSide(
                              color: c.penBackend == b.$1 ? t.accent : t.border,
                            ),
                            onSelected: (_) => c.updatePenConfig(backend: b.$1),
                          ),
                      ],
                    ),
                  ),
                  const SizedBox(height: 6),
                  Text(
                    'Hardware APIs: Windows Ink = ${c.windowsInkAvailable ? "Ready" : "Unavailable"}  |  '
                    'WinTab Driver = ${c.wintabDetected ? "Detected (Wintab32.dll)" : "Not installed"}',
                    style: TextStyle(color: t.textSecondary, fontSize: 12),
                  ),
                  const SizedBox(height: 14),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: [
                      SizedBox(
                        width: 150,
                        child: Text(
                          'Pressure Curve (${c.pressureGamma.toStringAsFixed(2)})',
                          style: TextStyle(color: t.textPrimary, fontSize: 13),
                        ),
                      ),
                      Expanded(
                        child: Slider(
                          value: c.pressureGamma.clamp(0.4, 2.2),
                          min: 0.4,
                          max: 2.2,
                          activeColor: t.accent,
                          onChanged: (v) => c.updatePenConfig(gamma: v),
                        ),
                      ),
                      Container(
                        width: 72,
                        height: 44,
                        decoration: BoxDecoration(
                          color: t.appBg,
                          borderRadius: BorderRadius.circular(8),
                          border: Border.all(color: t.border),
                        ),
                        child: CustomPaint(
                          painter: _PressureCurvePainter(
                            c.pressureGamma,
                            t.accent,
                            t.border,
                          ),
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 6),
                  Row(
                    children: [
                      const SizedBox(width: 150),
                      Expanded(
                        child: Wrap(
                          spacing: 8,
                          children: [
                            for (final p in const [
                              ('Flat', 0.40),
                              ('Soft', 0.65),
                              ('Linear', 1.00),
                              ('Firm', 1.45),
                            ])
                              ChoiceChip(
                                label: Text(p.$1),
                                selected: (c.pressureGamma - p.$2).abs() < 0.06,
                                selectedColor: t.selection,
                                backgroundColor: t.appBg,
                                labelStyle: TextStyle(
                                  color: (c.pressureGamma - p.$2).abs() < 0.06
                                      ? t.accent
                                      : t.textPrimary,
                                  fontWeight: FontWeight.w600,
                                  fontSize: 12,
                                ),
                                side: BorderSide(
                                  color: (c.pressureGamma - p.$2).abs() < 0.06
                                      ? t.accent
                                      : t.border,
                                ),
                                onSelected: (_) => c.updatePenConfig(gamma: p.$2),
                              ),
                          ],
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  Row(
                    children: [
                      Expanded(
                        child: SwitchListTile.adaptive(
                          dense: true,
                          contentPadding: EdgeInsets.zero,
                          title: Text(
                            'Palm Rejection',
                            style: TextStyle(
                              color: t.textPrimary,
                              fontSize: 13,
                            ),
                          ),
                          value: c.palmRejection,
                          activeTrackColor: t.accent,
                          onChanged: (v) => c.updatePenConfig(palmRejection: v),
                        ),
                      ),
                      const SizedBox(width: 16),
                      Expanded(
                        child: SwitchListTile.adaptive(
                          dense: true,
                          contentPadding: EdgeInsets.zero,
                          title: Text(
                            'Stroke Prediction',
                            style: TextStyle(
                              color: t.textPrimary,
                              fontSize: 13,
                            ),
                          ),
                          value: c.strokePrediction,
                          activeTrackColor: t.accent,
                          onChanged: (v) => c.updatePenConfig(strokePrediction: v),
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  Row(
                    children: [
                      SizedBox(
                        width: 150,
                        child: Text(
                          'Stabilization',
                          style: TextStyle(color: t.textPrimary, fontSize: 13),
                        ),
                      ),
                      Expanded(
                        child: Wrap(
                          spacing: 8,
                          children: [
                            for (final lvl in const [
                              ('Off', 0.0),
                              ('Low', 0.25),
                              ('Medium', 0.55),
                              ('High', 0.90),
                            ])
                              ChoiceChip(
                                label: Text(lvl.$1),
                                selected: c.stabilizationLabel == lvl.$1,
                                selectedColor: t.selection,
                                backgroundColor: t.appBg,
                                labelStyle: TextStyle(
                                  color: c.stabilizationLabel == lvl.$1
                                      ? t.accent
                                      : t.textPrimary,
                                  fontWeight: FontWeight.w600,
                                  fontSize: 12,
                                ),
                                side: BorderSide(
                                  color: c.stabilizationLabel == lvl.$1
                                      ? t.accent
                                      : t.border,
                                ),
                                onSelected: (_) =>
                                    c.updatePenConfig(smoothingStrength: lvl.$2),
                              ),
                          ],
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      Expanded(
                        child: SwitchListTile.adaptive(
                          dense: true,
                          contentPadding: EdgeInsets.zero,
                          title: Text(
                            'Draw & Hold (Snap Line / Shape)',
                            style: TextStyle(
                              color: t.textPrimary,
                              fontSize: 13,
                            ),
                          ),
                          value: c.drawAndHoldEnabled,
                          activeTrackColor: t.accent,
                          onChanged: (v) =>
                              c.updatePenConfig(drawAndHoldEnabled: v),
                        ),
                      ),
                      const SizedBox(width: 16),
                      Expanded(
                        child: SwitchListTile.adaptive(
                          dense: true,
                          contentPadding: EdgeInsets.zero,
                          title: Text(
                            'Auto-Fix Shapes on Lift',
                            style: TextStyle(
                              color: t.textPrimary,
                              fontSize: 13,
                            ),
                          ),
                          value: c.autoFixShapesOnLift,
                          activeTrackColor: t.accent,
                          onChanged: (v) =>
                              c.updatePenConfig(autoFixShapesOnLift: v),
                        ),
                      ),
                    ],
                  ),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: [
                      SizedBox(
                        width: 150,
                        child: Text(
                          'Hold Delay (${c.drawAndHoldMs} ms)',
                          style: TextStyle(
                            color: c.drawAndHoldEnabled
                                ? t.textPrimary
                                : t.textSecondary,
                            fontSize: 13,
                          ),
                        ),
                      ),
                      Expanded(
                        child: Slider(
                          value: c.drawAndHoldMs.toDouble().clamp(500.0, 1000.0),
                          min: 500.0,
                          max: 1000.0,
                          divisions: 10,
                          label:
                              '${(c.drawAndHoldMs / 1000.0).toStringAsFixed(2)}s',
                          activeColor: t.accent,
                          onChanged: c.drawAndHoldEnabled
                              ? (v) => c.updatePenConfig(
                                    drawAndHoldMs: v.round(),
                                  )
                              : null,
                        ),
                      ),
                      Text(
                        '0.50s – 1.00s',
                        style: TextStyle(color: t.textSecondary, fontSize: 11.5),
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      SizedBox(
                        width: 150,
                        child: Text(
                          'Barrel Button',
                          style: TextStyle(color: t.textPrimary, fontSize: 13),
                        ),
                      ),
                      Expanded(
                        child: Wrap(
                          spacing: 8,
                          children: [
                            for (final act in const [
                              ('Eraser', 'eraser'),
                              ('Lasso', 'lasso'),
                              ('Cycle Color', 'color_cycle'),
                              ('None', 'none'),
                            ])
                              ChoiceChip(
                                label: Text(act.$1),
                                selected: c.barrelAction == act.$2,
                                selectedColor: t.selection,
                                backgroundColor: t.appBg,
                                labelStyle: TextStyle(
                                  color: c.barrelAction == act.$2
                                      ? t.accent
                                      : t.textPrimary,
                                  fontWeight: FontWeight.w600,
                                  fontSize: 12,
                                ),
                                side: BorderSide(
                                  color: c.barrelAction == act.$2
                                      ? t.accent
                                      : t.border,
                                ),
                                onSelected: (_) =>
                                    c.updatePenConfig(barrelAction: act.$2),
                              ),
                          ],
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      Expanded(
                        child: SwitchListTile.adaptive(
                          dense: true,
                          contentPadding: EdgeInsets.zero,
                          title: Text(
                            'Draw & Hold (Snap Line / Shape)',
                            style: TextStyle(
                              color: t.textPrimary,
                              fontSize: 13,
                            ),
                          ),
                          value: c.drawAndHoldEnabled,
                          activeTrackColor: t.accent,
                          onChanged: (v) =>
                              c.updatePenConfig(drawAndHoldEnabled: v),
                        ),
                      ),
                      const SizedBox(width: 16),
                      Expanded(
                        child: SwitchListTile.adaptive(
                          dense: true,
                          contentPadding: EdgeInsets.zero,
                          title: Text(
                            'Auto-Fix Shapes on Lift',
                            style: TextStyle(
                              color: t.textPrimary,
                              fontSize: 13,
                            ),
                          ),
                          value: c.autoFixShapesOnLift,
                          activeTrackColor: t.accent,
                          onChanged: (v) =>
                              c.updatePenConfig(autoFixShapesOnLift: v),
                        ),
                      ),
                    ],
                  ),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: [
                      SizedBox(
                        width: 150,
                        child: Text(
                          'Hold Delay (${c.drawAndHoldMs} ms)',
                          style: TextStyle(
                            color: c.drawAndHoldEnabled
                                ? t.textPrimary
                                : t.textSecondary,
                            fontSize: 13,
                          ),
                        ),
                      ),
                      Expanded(
                        child: Slider(
                          value: c.drawAndHoldMs.toDouble().clamp(500.0, 1000.0),
                          min: 500.0,
                          max: 1000.0,
                          divisions: 10,
                          label:
                              '${(c.drawAndHoldMs / 1000.0).toStringAsFixed(2)}s',
                          activeColor: t.accent,
                          onChanged: c.drawAndHoldEnabled
                              ? (v) => c.updatePenConfig(
                                    drawAndHoldMs: v.round(),
                                  )
                              : null,
                        ),
                      ),
                      Text(
                        '0.50s – 1.00s',
                        style: TextStyle(color: t.textSecondary, fontSize: 11.5),
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      Text(
                        'XP-Pen Live Pressure & Tilt Test Pad',
                        style: TextStyle(
                          color: t.textPrimary,
                          fontWeight: FontWeight.w600,
                          fontSize: 13,
                        ),
                      ),
                      const Spacer(),
                      TextButton(
                        onPressed: () => setState(() => _testPoints.clear()),
                        child: Text(
                          'Clear',
                          style: TextStyle(
                            color: t.textSecondary,
                            fontSize: 12,
                          ),
                        ),
                      ),
                    ],
                  ),
                  Expanded(
                    child: Listener(
                      onPointerDown: (e) => _recordPen(e, false),
                      onPointerMove: (e) => _recordPen(e, false),
                      onPointerHover: (e) => _recordPen(e, true),
                      child: Container(
                        width: double.infinity,
                        decoration: BoxDecoration(
                          color: t.appBg,
                          borderRadius: BorderRadius.circular(12),
                          border: Border.all(color: t.border),
                        ),
                        child: Stack(
                          children: [
                            Positioned.fill(
                              child: CustomPaint(
                                painter: _TestPadPainter(_testPoints, t.accent),
                              ),
                            ),
                            Padding(
                              padding: const EdgeInsets.all(12),
                              child: Text(
                                'Pressure: ${(_lastPressure * 100).round()}%  |  '
                                'Tilt: (${_lastTiltX.toStringAsFixed(2)}, ${_lastTiltY.toStringAsFixed(2)})  |  '
                                'Hover: ${_hovering ? "Yes" : "No"}',
                                style: TextStyle(
                                  color: t.accent,
                                  fontWeight: FontWeight.w600,
                                  fontSize: 12,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }

  void _recordPen(PointerEvent e, bool hover) {
    final range = (e.pressureMax - e.pressureMin).abs();
    final p = e.kind == PointerDeviceKind.mouse
        ? (hover ? 0.0 : 0.65)
        : (range > 1e-4
              ? ((e.pressure - e.pressureMin) / range).clamp(0.0, 1.0)
              : 0.7);
    setState(() {
      _lastPressure = p;
      _lastTiltX = math.sin(e.tilt) * math.cos(e.orientation);
      _lastTiltY = math.sin(e.tilt) * math.sin(e.orientation);
      _hovering = hover;
      if (!hover) {
        _testPoints.add(e.localPosition);
        if (_testPoints.length > 350) _testPoints.removeAt(0);
      }
    });
  }
}

class _SettingRow extends StatelessWidget {
  final String label;
  final MiNoteTokens tokens;
  final Widget child;
  const _SettingRow({
    required this.label,
    required this.tokens,
    required this.child,
  });

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        SizedBox(
          width: 150,
          child: Text(
            label,
            style: TextStyle(color: tokens.textPrimary, fontSize: 13),
          ),
        ),
        Expanded(child: child),
      ],
    );
  }
}

class _PressureCurvePainter extends CustomPainter {
  final double gamma;
  final Color accent;
  final Color grid;
  _PressureCurvePainter(this.gamma, this.accent, this.grid);

  @override
  void paint(Canvas canvas, Size size) {
    final gp = Paint()
      ..color = grid
      ..strokeWidth = 1;
    canvas.drawLine(Offset(0, size.height), Offset(size.width, 0), gp);

    final path = Path();
    for (var i = 0; i <= 24; i++) {
      final t = i / 24.0;
      final y = math.pow(t, gamma).toDouble().clamp(0.0, 1.0);
      final pt = Offset(
        6 + t * (size.width - 12),
        size.height - 6 - y * (size.height - 12),
      );
      if (i == 0) {
        path.moveTo(pt.dx, pt.dy);
      } else {
        path.lineTo(pt.dx, pt.dy);
      }
    }
    canvas.drawPath(
      path,
      Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2.2
        ..strokeCap = StrokeCap.round,
    );
  }

  @override
  bool shouldRepaint(covariant _PressureCurvePainter oldDelegate) =>
      oldDelegate.gamma != gamma;
}

class _TestPadPainter extends CustomPainter {
  final List<Offset> points;
  final Color color;
  _TestPadPainter(this.points, this.color);

  @override
  void paint(Canvas canvas, Size size) {
    if (points.length < 2) return;
    final p = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 3
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final path = Path()..moveTo(points.first.dx, points.first.dy);
    for (final pt in points.skip(1)) {
      path.lineTo(pt.dx, pt.dy);
    }
    canvas.drawPath(path, p);
  }

  @override
  bool shouldRepaint(covariant _TestPadPainter oldDelegate) => true;
}
