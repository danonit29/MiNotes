part of 'app_state.dart';

class UiChannel extends ChangeNotifier {
  void emit() => notifyListeners();
}

class FolderModel {
  final String id;
  final String name;
  final int count;
  final Color color;
  final bool isFavorite;
  const FolderModel({
    required this.id,
    required this.name,
    required this.count,
    required this.color,
    this.isFavorite = false,
  });
  factory FolderModel.fromJson(Map<String, dynamic> j) => FolderModel(
        id: j['id'] as String? ?? '',
        name: j['name'] as String? ?? '',
        count: (j['count'] as num?)?.toInt() ?? 0,
        color: Color.fromARGB(
          255,
          (j['color_r'] as num?)?.toInt() ?? 245,
          (j['color_g'] as num?)?.toInt() ?? 194,
          (j['color_b'] as num?)?.toInt() ?? 66,
        ),
        isFavorite: j['is_favorite'] as bool? ?? false,
      );
}

class TreeDocModel {
  final String id;
  final String title;
  final String? folderId;
  final bool isPdf;
  const TreeDocModel({
    required this.id,
    required this.title,
    required this.folderId,
    required this.isPdf,
  });
  factory TreeDocModel.fromJson(Map<String, dynamic> j) => TreeDocModel(
        id: j['id'] as String? ?? '',
        title: j['title'] as String? ?? '',
        folderId: j['folder_id'] as String?,
        isPdf: j['is_pdf'] as bool? ?? false,
      );
}

class DocCardModel {
  final String id;
  final String title;
  final String subtitle;
  final String kind;
  final bool isPdf;
  final bool isFavorite;
  final bool isTrashed;
  final Color spineColor;
  final String? folderId;
  final int pageCount;
  final String? thumbPath;
  final int thumbRev;

  const DocCardModel({
    required this.id,
    required this.title,
    required this.subtitle,
    required this.kind,
    required this.isPdf,
    required this.isFavorite,
    required this.isTrashed,
    required this.spineColor,
    required this.folderId,
    required this.pageCount,
    required this.thumbPath,
    required this.thumbRev,
  });

  factory DocCardModel.fromJson(Map<String, dynamic> j) => DocCardModel(
        id: j['id'] as String? ?? '',
        title: j['title'] as String? ?? '',
        subtitle: j['subtitle'] as String? ?? '',
        kind: j['kind'] as String? ?? 'notebook',
        isPdf: j['is_pdf'] as bool? ?? false,
        isFavorite: j['is_favorite'] as bool? ?? false,
        isTrashed: j['is_trashed'] as bool? ?? false,
        spineColor: Color.fromARGB(
          255,
          (j['spine_r'] as num?)?.toInt() ?? 211,
          (j['spine_g'] as num?)?.toInt() ?? 50,
          (j['spine_b'] as num?)?.toInt() ?? 64,
        ),
        folderId: j['folder_id'] as String?,
        pageCount: (j['page_count'] as num?)?.toInt() ?? 1,
        thumbPath: j['thumb_path'] as String?,
        thumbRev: (j['thumb_rev'] as num?)?.toInt() ?? 0,
      );
}

class TabModel {
  final String id;
  final String title;
  final bool isPdf;
  final bool active;
  final String lastEdit;
  const TabModel({
    required this.id,
    required this.title,
    required this.isPdf,
    required this.active,
    this.lastEdit = 'just now',
  });
  factory TabModel.fromJson(Map<String, dynamic> j) => TabModel(
        id: j['id'] as String? ?? '',
        title: j['title'] as String? ?? '',
        isPdf: j['is_pdf'] as bool? ?? false,
        active: j['active'] as bool? ?? false,
        lastEdit: j['last_edit'] as String? ?? 'just now',
      );
}

class PageMetaModel {
  final int index;
  final String label;
  final bool isPdf;
  final bool bookmarked;
  const PageMetaModel({
    required this.index,
    required this.label,
    required this.isPdf,
    required this.bookmarked,
  });
  factory PageMetaModel.fromJson(Map<String, dynamic> j) => PageMetaModel(
        index: (j['index'] as num?)?.toInt() ?? 0,
        label: j['label'] as String? ?? '1',
        isPdf: j['is_pdf'] as bool? ?? false,
        bookmarked: j['bookmarked'] as bool? ?? false,
      );
}

class OutlineModel {
  final String title;
  final int pageIndex;
  final int indent;
  const OutlineModel({required this.title, required this.pageIndex, required this.indent});
  factory OutlineModel.fromJson(Map<String, dynamic> j) => OutlineModel(
        title: j['title'] as String? ?? '',
        pageIndex: (j['page_index'] as num?)?.toInt() ?? -1,
        indent: (j['indent'] as num?)?.toInt() ?? 0,
      );
}

class SearchHitModel {
  final int pageIndex;
  final String snippet;
  const SearchHitModel({required this.pageIndex, required this.snippet});
  factory SearchHitModel.fromJson(Map<String, dynamic> j) => SearchHitModel(
        pageIndex: (j['page_index'] as num?)?.toInt() ?? 0,
        snippet: j['snippet'] as String? ?? '',
      );
}

class EditingTextModel {
  final String id;
  final int pageIndex;
  final List<double> rectPt;
  final List<double> screenRect;
  final bool isNew;
  final String text;
  final Color color;
  final double fontSizePt;
  final bool bold;
  final bool italic;
  final String align;
  final String fontFamily;
  final Color? bgColor;
  final Color? borderColor;
  final bool bulletList;
  final double rotationRad;

  const EditingTextModel({
    required this.id,
    required this.pageIndex,
    required this.rectPt,
    required this.screenRect,
    required this.isNew,
    required this.text,
    required this.color,
    required this.fontSizePt,
    required this.bold,
    required this.italic,
    required this.align,
    required this.fontFamily,
    required this.bgColor,
    required this.borderColor,
    required this.bulletList,
    required this.rotationRad,
  });

  static Color? _optColor(List<dynamic>? raw) {
    if (raw == null || raw.length < 4) return null;
    return Color.fromARGB(
      (raw[3] as num).toInt(),
      (raw[0] as num).toInt(),
      (raw[1] as num).toInt(),
      (raw[2] as num).toInt(),
    );
  }

  factory EditingTextModel.fromJson(Map<String, dynamic> j) => EditingTextModel(
        id: j['id'] as String? ?? '',
        pageIndex: (j['page_index'] as num?)?.toInt() ?? 0,
        rectPt: ((j['rect_pt'] as List?) ?? const [0, 0, 260, 44])
            .map((e) => (e as num).toDouble())
            .toList(),
        screenRect: ((j['screen_rect'] as List?) ?? const [100, 100, 260, 44, 1.333])
            .map((e) => (e as num).toDouble())
            .toList(),
        isNew: j['is_new'] as bool? ?? true,
        text: j['text'] as String? ?? '',
        color: Color.fromARGB(
          (j['color_a'] as num?)?.toInt() ?? 255,
          (j['color_r'] as num?)?.toInt() ?? 22,
          (j['color_g'] as num?)?.toInt() ?? 22,
          (j['color_b'] as num?)?.toInt() ?? 24,
        ),
        fontSizePt: (j['font_size_pt'] as num?)?.toDouble() ?? 16.0,
        bold: j['bold'] as bool? ?? false,
        italic: j['italic'] as bool? ?? false,
        align: j['align'] as String? ?? 'left',
        fontFamily: j['font_family'] as String? ?? 'sans',
        bgColor: _optColor(j['bg_color'] as List?),
        borderColor: _optColor(j['border_color'] as List?),
        bulletList: j['bullet_list'] as bool? ?? false,
        rotationRad: (j['rotation_rad'] as num?)?.toDouble() ?? 0.0,
      );

  EditingTextModel copyWith({
    List<double>? rectPt,
    List<double>? screenRect,
    String? text,
    Color? color,
    double? fontSizePt,
    bool? bold,
    bool? italic,
    String? align,
    String? fontFamily,
    Color? bgColor,
    bool clearBgColor = false,
    Color? borderColor,
    bool clearBorderColor = false,
    bool? bulletList,
    double? rotationRad,
  }) =>
      EditingTextModel(
        id: id,
        pageIndex: pageIndex,
        rectPt: rectPt ?? this.rectPt,
        screenRect: screenRect ?? this.screenRect,
        isNew: isNew,
        text: text ?? this.text,
        color: color ?? this.color,
        fontSizePt: fontSizePt ?? this.fontSizePt,
        bold: bold ?? this.bold,
        italic: italic ?? this.italic,
        align: align ?? this.align,
        fontFamily: fontFamily ?? this.fontFamily,
        bgColor: clearBgColor ? null : (bgColor ?? this.bgColor),
        borderColor: clearBorderColor ? null : (borderColor ?? this.borderColor),
        bulletList: bulletList ?? this.bulletList,
        rotationRad: rotationRad ?? this.rotationRad,
      );
}
