part of 'app_state.dart';

class UxMetricSeries {
  static const int capacity = 256;
  final List<double> _samples = [];
  int _cursor = 0;

  void add(double valueMs) {
    if (valueMs.isNaN || valueMs.isInfinite || valueMs < 0) return;
    if (_samples.length < capacity) {
      _samples.add(valueMs);
    } else {
      _samples[_cursor] = valueMs;
      _cursor = (_cursor + 1) % capacity;
    }
  }

  int get count => _samples.length;
  double get last =>
      _samples.isEmpty ? 0.0 : _samples[(_cursor - 1 + _samples.length) % _samples.length];

  double percentile(double p) {
    if (_samples.isEmpty) return 0.0;
    final sorted = List<double>.of(_samples)..sort();
    final idx = ((sorted.length - 1) * p).round().clamp(0, sorted.length - 1);
    return sorted[idx];
  }

  double get p50 => percentile(0.50);
  double get p95 => percentile(0.95);
}

class UxMetricsCollector {
  final UxMetricSeries ttfc = UxMetricSeries();
  final UxMetricSeries imeK2p = UxMetricSeries();
  final UxMetricSeries dragSlip = UxMetricSeries();
  final UxMetricSeries zoomSettle = UxMetricSeries();
  final UxMetricSeries toolSwitch = UxMetricSeries();
  final UxMetricSeries ttiDoc = UxMetricSeries();

  void recordTtfc(double ms) => ttfc.add(ms);
  void recordImeK2p(double ms) => imeK2p.add(ms);
  void recordDragSlip(double ms) => dragSlip.add(ms);
  void recordZoomSettle(double ms) => zoomSettle.add(ms);
  void recordToolSwitch(double ms) => toolSwitch.add(ms);
  void recordTtiDoc(double ms) => ttiDoc.add(ms);

  List<({String id, String label, int count, double p50, double p95, double slaMs})> snapshot() => [
        (id: 'TTFC', label: 'Text First Caret', count: ttfc.count, p50: ttfc.p50, p95: ttfc.p95, slaMs: 33.0),
        (id: 'IME-K2P', label: 'Vietnamese IME', count: imeK2p.count, p50: imeK2p.p50, p95: imeK2p.p95, slaMs: 16.0),
        (id: 'Drag-Slip', label: 'Text Drag/Resize', count: dragSlip.count, p50: dragSlip.p50, p95: dragSlip.p95, slaMs: 7.0),
        (id: 'Zoom-Settle', label: 'Zoom Settle', count: zoomSettle.count, p50: zoomSettle.p50, p95: zoomSettle.p95, slaMs: 50.0),
        (id: 'Tool-Switch', label: 'Tool Switch', count: toolSwitch.count, p50: toolSwitch.p50, p95: toolSwitch.p95, slaMs: 16.0),
        (id: 'TTI-Doc', label: 'Doc Open TTI', count: ttiDoc.count, p50: ttiDoc.p50, p95: ttiDoc.p95, slaMs: 250.0),
      ];
}
