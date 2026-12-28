import 'dart:convert';
import 'dart:io';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';
import 'package:share_plus/share_plus.dart';

/// Android-specific OS integration: sandboxed storage, SAF file picking, Share Sheet & System UI.
class AndroidPlatformBridge {
  AndroidPlatformBridge._();

  static const MethodChannel _nativeChannel = MethodChannel('com.minotes.android/native');

  static void registerImportHandler(void Function(String path) onImportFile) {
    if (!Platform.isAndroid) return;
    _nativeChannel.setMethodCallHandler((call) async {
      if (call.method == 'onImportFile') {
        final path = call.arguments;
        if (path is String && path.isNotEmpty) {
          onImportFile(path);
        }
      }
    });
  }

  static void clearImportHandler() {
    if (!Platform.isAndroid) return;
    _nativeChannel.setMethodCallHandler(null);
  }

  static Future<String?> consumeInitialImportPath() async {
    if (!Platform.isAndroid) return null;
    try {
      final res = await _nativeChannel.invokeMethod<String>('getInitialImportPath');
      return (res != null && res.isNotEmpty) ? res : null;
    } catch (_) {
      return null;
    }
  }

  static Future<void> setKeepScreenOn(bool enabled) async {
    if (!Platform.isAndroid) return;
    try {
      await _nativeChannel.invokeMethod<bool>('setKeepScreenOn', {'enabled': enabled});
    } catch (_) {}
  }

  static Future<String> saveToDownloads({
    required String srcPath,
    required String displayName,
    required String mimeType,
  }) async {
    final res = await _nativeChannel.invokeMethod<String>('saveToDownloads', {
      'srcPath': srcPath,
      'displayName': displayName,
      'mimeType': mimeType,
    });
    if (res == null || res.isEmpty) {
      throw const FileSystemException('Save to Downloads returned empty path');
    }
    return res;
  }

  static Future<String> resolveDataDir() async {
    final docsDir = await getApplicationDocumentsDirectory();
    final dataDir = Directory('${docsDir.path}${Platform.pathSeparator}MiNoteData');
    if (!await dataDir.exists()) {
      await dataDir.create(recursive: true);
    }
    return dataDir.path;
  }

  static Future<Directory> _ensureSubTempDir(String folder) async {
    final tempDir = await getTemporaryDirectory();
    final dir = Directory('${tempDir.path}${Platform.pathSeparator}$folder');
    if (!await dir.exists()) {
      await dir.create(recursive: true);
    }
    return dir;
  }

  static String _sanitizeFileName(String raw) {
    final cleaned = raw.replaceAll(RegExp(r'[\\/:*?"<>|\x00-\x1F]'), '_').trim();
    return cleaned.isEmpty ? 'document' : cleaned;
  }

  /// Ensures a picked file exists as a readable local filesystem path for the Rust core.
  static Future<String?> _materializePickedFile(PlatformFile file) async {
    final directPath = file.path;
    if (directPath != null && directPath.isNotEmpty) {
      final f = File(directPath);
      if (await f.exists()) {
        return directPath;
      }
    }
    final importDir = await _ensureSubTempDir('minote_imports');
    final safeName = _sanitizeFileName(file.name);
    final stamp = DateTime.now().microsecondsSinceEpoch;
    final outFile = File('${importDir.path}${Platform.pathSeparator}${stamp}_$safeName');
    final sink = outFile.openWrite();
    try {
      await for (final chunk in file.readAsByteStream()) {
        sink.add(chunk);
      }
      await sink.flush();
    } finally {
      await sink.close();
    }
    return outFile.path;
  }

  static Future<String?> pickImportDocumentPath() async {
    final picked = await FilePicker.pickFile(
      dialogTitle: 'Import PDF or MiNotes',
      type: FileType.custom,
      allowedExtensions: const ['pdf', 'minote'],
    );
    if (picked == null) return null;
    return _materializePickedFile(picked);
  }

  static Future<String?> pickImagePath() async {
    final picked = await FilePicker.pickFile(
      dialogTitle: 'Insert Image or SVG',
      type: FileType.custom,
      allowedExtensions: const ['png', 'jpg', 'jpeg', 'webp', 'svg', 'svgz'],
    );
    if (picked == null) return null;
    return _materializePickedFile(picked);
  }

  static Future<List<String>> pickPdfPathsForMerge() async {
    final files = await FilePicker.pickFiles(
      dialogTitle: 'Select at least 2 PDFs to merge',
      type: FileType.custom,
      allowedExtensions: const ['pdf'],
    );
    final out = <String>[];
    for (final file in files) {
      final local = await _materializePickedFile(file);
      if (local != null) {
        out.add(local);
      }
    }
    return out;
  }

  static Future<String> buildExportTargetPath(String fileName) async {
    final exportDir = await _ensureSubTempDir('minote_exports');
    final safeName = _sanitizeFileName(fileName);
    return '${exportDir.path}${Platform.pathSeparator}$safeName';
  }

  static Future<Directory> buildExportDirectory(String folderName) async {
    final exportDir = await _ensureSubTempDir('minote_exports');
    final safeName = _sanitizeFileName(folderName);
    final target = Directory('${exportDir.path}${Platform.pathSeparator}$safeName');
    if (await target.exists()) {
      await target.delete(recursive: true);
    }
    await target.create(recursive: true);
    return target;
  }

  static Future<void> shareFiles(List<String> paths, {String? subject}) async {
    final xFiles = <XFile>[];
    for (final path in paths) {
      if (await File(path).exists()) {
        xFiles.add(XFile(path));
      }
    }
    if (xFiles.isEmpty) return;
    await SharePlus.instance.share(
      ShareParams(files: xFiles, subject: subject),
    );
  }

  static Future<void> shareDirectoryFiles(Directory dir, {String? subject}) async {
    if (!await dir.exists()) return;
    final files = dir
        .listSync()
        .whereType<File>()
        .map((f) => f.path)
        .toList()
      ..sort();
    await shareFiles(files, subject: subject);
  }

  static void applySystemUi({required bool isDark}) {
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
    SystemChrome.setSystemUIOverlayStyle(
      SystemUiOverlayStyle(
        statusBarColor: Colors.transparent,
        systemNavigationBarColor: Colors.transparent,
        statusBarIconBrightness: isDark ? Brightness.light : Brightness.dark,
        statusBarBrightness: isDark ? Brightness.dark : Brightness.light,
        systemNavigationBarIconBrightness: isDark ? Brightness.light : Brightness.dark,
      ),
    );
  }

  static void hapticSelection() {
    HapticFeedback.selectionClick();
  }

  static void hapticUndoRedo() {
    HapticFeedback.lightImpact();
  }

  static Future<void> setOrientationLocked(bool locked, Orientation current) async {
    if (!locked) {
      await SystemChrome.setPreferredOrientations(const []);
      return;
    }
    if (current == Orientation.landscape) {
      await SystemChrome.setPreferredOrientations(const [
        DeviceOrientation.landscapeLeft,
        DeviceOrientation.landscapeRight,
      ]);
    } else {
      await SystemChrome.setPreferredOrientations(const [
        DeviceOrientation.portraitUp,
        DeviceOrientation.portraitDown,
      ]);
    }
  }

  static File _uiPrefsFile(String dataDir) =>
      File('$dataDir${Platform.pathSeparator}android_ui.json');

  static Future<Map<String, dynamic>> loadUiPrefs(String dataDir) async {
    String? rawJson;
    var useFileFallback = !Platform.isAndroid;
    if (Platform.isAndroid) {
      try {
        rawJson = await _nativeChannel.invokeMethod<String>('readUiPrefs', {
          'dataDir': dataDir,
        });
      } on MissingPluginException catch (e) {
        debugPrint('loadUiPrefs channel unavailable, falling back to file: $e');
        useFileFallback = true;
      } catch (e) {
        debugPrint('loadUiPrefs native channel failed: $e');
        return const {};
      }
    }

    try {
      if (rawJson == null && useFileFallback) {
        final file = _uiPrefsFile(dataDir);
        if (!await file.exists()) return const {};
        rawJson = await file.readAsString();
      }
      if (rawJson == null || rawJson.isEmpty) return const {};
      final decoded = jsonDecode(rawJson);
      if (decoded is Map<String, dynamic>) return decoded;
    } catch (e) {
      debugPrint('loadUiPrefs parse/read failed: $e');
    }
    return const {};
  }

  static Future<bool> saveUiPrefs(String dataDir, Map<String, dynamic> prefs) async {
    String encoded;
    try {
      encoded = jsonEncode(prefs);
      if (encoded.length < 2) {
        throw const FileSystemException('UI prefs encoded payload unexpectedly empty');
      }
    } catch (e) {
      debugPrint('saveUiPrefs encode failed: $e');
      return false;
    }

    if (Platform.isAndroid) {
      try {
        final ok = await _nativeChannel.invokeMethod<bool>('writeUiPrefs', {
          'dataDir': dataDir,
          'payload': encoded,
        });
        return ok ?? false;
      } on MissingPluginException catch (e) {
        debugPrint('saveUiPrefs channel unavailable, falling back to file: $e');
      } catch (e) {
        debugPrint('saveUiPrefs native channel failed: $e');
        return false;
      }
    }

    final dst = _uiPrefsFile(dataDir);
    final tmp = File('${dst.path}.tmp_${DateTime.now().microsecondsSinceEpoch}');
    try {
      if (!await dst.parent.exists()) {
        await dst.parent.create(recursive: true);
      }
      await tmp.writeAsString(encoded, flush: true);
      if (await tmp.length() < 2) {
        throw const FileSystemException('UI prefs temp file unexpectedly empty');
      }
      // Atomic replace without deleting dst beforehand to avoid a data-loss window.
      await tmp.rename(dst.path);
      return true;
    } catch (e) {
      debugPrint('saveUiPrefs file fallback failed: $e');
      try {
        if (await tmp.exists()) await tmp.delete();
      } catch (cleanupErr) {
        debugPrint('saveUiPrefs temp cleanup failed: $cleanupErr');
      }
      return false;
    }
  }
}
