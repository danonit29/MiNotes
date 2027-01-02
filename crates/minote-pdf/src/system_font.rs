//! System font resolver adapted from MiPDF's `system_font` architecture.
//!
//! Maps PDF Standard 14 fonts and unembedded `FallbackFontQuery` requests to real OS fonts
//! (Times New Roman, Arial, Courier New, Segoe UI, CJK collections) with an in-memory cache so
//! Vietnamese diacritics, serif/sans metrics, and non-embedded PDF text render crisply.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use fontique::{Attributes, Collection, FontStyle, FontWeight, GenericFamily, QueryFamily, QueryStatus, SourceCache};
use hayro::hayro_interpret::font::{FallbackFontQuery, FontData, FontQuery, StandardFont};

const MAX_FONT_BYTES: u64 = 96 << 20;

fn font_cache() -> &'static Mutex<HashMap<String, Option<FontData>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<FontData>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn fonts_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(win_dir) = std::env::var("WINDIR") {
            return PathBuf::from(win_dir).join("Fonts");
        }
        PathBuf::from(r"C:\Windows\Fonts")
    }
    #[cfg(target_os = "macos")]
    {
        PathBuf::from("/System/Library/Fonts")
    }
    #[cfg(target_os = "android")]
    {
        PathBuf::from("/system/fonts")
    }
    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "android")
    ))]
    {
        PathBuf::from("/usr/share/fonts")
    }
}

fn load_cached_font(candidates: &[&str]) -> Option<FontData> {
    let key = candidates.join("|");
    if let Ok(guard) = font_cache().lock()
        && let Some(cached) = guard.get(&key)
    {
        return cached.clone();
    }

    let dir = fonts_dir();
    let mut loaded: Option<FontData> = None;
    for file in candidates {
        let p = dir.join(file);
        if let Some(data) = read_font_file(&p) {
            loaded = Some(data);
            break;
        }
    }

    if let Ok(mut guard) = font_cache().lock() {
        guard.insert(key, loaded.clone());
    }
    loaded
}

fn read_font_file(path: &Path) -> Option<FontData> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_FONT_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(Arc::new(bytes))
}

fn resolve_fontique_fallback(
    generic: GenericFamily,
    bold: bool,
    italic: bool,
) -> Option<(FontData, u32)> {
    static FONTIQUE_COL: OnceLock<Mutex<(Collection, SourceCache)>> = OnceLock::new();
    let lock = FONTIQUE_COL.get_or_init(|| {
        Mutex::new((
            Collection::default(),
            SourceCache::default(),
        ))
    });
    let mut guard = lock.lock().ok()?;
    let (collection, source_cache) = &mut *guard;
    let mut query = collection.query(source_cache);
    query.set_families([QueryFamily::Generic(generic)]);
    query.set_attributes(Attributes {
        weight: if bold { FontWeight::BOLD } else { FontWeight::NORMAL },
        style: if italic { FontStyle::Italic } else { FontStyle::Normal },
        ..Attributes::default()
    });
    let mut out: Option<(FontData, u32)> = None;
    query.matches_with(|font| {
        let bytes: FontData = Arc::new(font.blob.data().to_vec());
        out = Some((bytes, font.index));
        QueryStatus::Stop
    });
    out
}

fn resolve_standard(std_font: &StandardFont) -> (FontData, u32) {
    let candidates: &[&str] = match std_font {
        StandardFont::TimesRoman => &["times.ttf", "Times.ttc", "LiberationSerif-Regular.ttf"],
        StandardFont::TimesBold => &["timesbd.ttf", "LiberationSerif-Bold.ttf"],
        StandardFont::TimesItalic => &["timesi.ttf", "LiberationSerif-Italic.ttf"],
        StandardFont::TimesBoldItalic => &["timesbi.ttf", "LiberationSerif-BoldItalic.ttf"],
        StandardFont::Helvetica => &["arial.ttf", "Helvetica.ttc", "LiberationSans-Regular.ttf"],
        StandardFont::HelveticaBold => &["arialbd.ttf", "LiberationSans-Bold.ttf"],
        StandardFont::HelveticaOblique => &["ariali.ttf", "LiberationSans-Italic.ttf"],
        StandardFont::HelveticaBoldOblique => &["arialbi.ttf", "LiberationSans-BoldItalic.ttf"],
        StandardFont::Courier => &["cour.ttf", "LiberationMono-Regular.ttf"],
        StandardFont::CourierBold => &["courbd.ttf", "LiberationMono-Bold.ttf"],
        StandardFont::CourierOblique => &["couri.ttf", "LiberationMono-Italic.ttf"],
        StandardFont::CourierBoldOblique => &["courbi.ttf", "LiberationMono-BoldItalic.ttf"],
        StandardFont::Symbol => &["symbol.ttf", "seguisym.ttf"],
        StandardFont::ZapfDingBats => &["seguisym.ttf", "wingding.ttf"],
    };
    if let Some(data) = load_cached_font(candidates) {
        return (data, 0);
    }
    let (generic, bold, italic) = match std_font {
        StandardFont::TimesRoman => (GenericFamily::Serif, false, false),
        StandardFont::TimesBold => (GenericFamily::Serif, true, false),
        StandardFont::TimesItalic => (GenericFamily::Serif, false, true),
        StandardFont::TimesBoldItalic => (GenericFamily::Serif, true, true),
        StandardFont::Helvetica => (GenericFamily::SansSerif, false, false),
        StandardFont::HelveticaBold => (GenericFamily::SansSerif, true, false),
        StandardFont::HelveticaOblique => (GenericFamily::SansSerif, false, true),
        StandardFont::HelveticaBoldOblique => (GenericFamily::SansSerif, true, true),
        StandardFont::Courier => (GenericFamily::Monospace, false, false),
        StandardFont::CourierBold => (GenericFamily::Monospace, true, false),
        StandardFont::CourierOblique => (GenericFamily::Monospace, false, true),
        StandardFont::CourierBoldOblique => (GenericFamily::Monospace, true, true),
        StandardFont::Symbol | StandardFont::ZapfDingBats => (GenericFamily::SansSerif, false, false),
    };
    if let Some(found) = resolve_fontique_fallback(generic, bold, italic) {
        return found;
    }
    std_font.font_data()
}

fn resolve_fallback(q: &FallbackFontQuery) -> (FontData, u32) {
    let combined = format!(
        "{} {} {}",
        q.post_script_name.as_deref().unwrap_or(""),
        q.font_name.as_deref().unwrap_or(""),
        q.font_family.as_deref().unwrap_or(""),
    )
    .to_ascii_lowercase();

    let bold = q.font_weight >= 600 || combined.contains("bold");
    let italic = combined.contains("italic") || combined.contains("oblique");

    if combined.contains("cambria")
        && let Some(d) = load_cached_font(&["cambria.ttc", "cambriab.ttf"])
    {
        return (d, 0);
    }
    if combined.contains("calibri") {
        let cand: &[&str] = match (bold, italic) {
            (true, true) => &["calibriz.ttf", "calibri.ttf"],
            (true, false) => &["calibrib.ttf", "calibri.ttf"],
            (false, true) => &["calibrii.ttf", "calibri.ttf"],
            (false, false) => &["calibri.ttf"],
        };
        if let Some(d) = load_cached_font(cand) {
            return (d, 0);
        }
    }
    if combined.contains("segoe") {
        let cand: &[&str] = if bold {
            &["segoeuib.ttf", "segoeui.ttf"]
        } else {
            &["segoeui.ttf"]
        };
        if let Some(d) = load_cached_font(cand) {
            return (d, 0);
        }
    }
    if combined.contains("tahoma") {
        let cand: &[&str] = if bold {
            &["tahomabd.ttf", "tahoma.ttf"]
        } else {
            &["tahoma.ttf"]
        };
        if let Some(d) = load_cached_font(cand) {
            return (d, 0);
        }
    }
    if (combined.contains("msyh") || combined.contains("yahei") || combined.contains("simsun"))
        && let Some(d) = load_cached_font(&["msyh.ttc", "simsun.ttc"])
    {
        return (d, 0);
    }
    if (combined.contains("gothic") || combined.contains("mincho") || combined.contains("meiryo"))
        && let Some(d) = load_cached_font(&["meiryo.ttc", "msgothic.ttc", "msmincho.ttc"])
    {
        return (d, 0);
    }
    if (combined.contains("malgun") || combined.contains("batang"))
        && let Some(d) = load_cached_font(&["malgun.ttf", "batang.ttc"])
    {
        return (d, 0);
    }

    if q.is_fixed_pitch {
        let std_f = match (bold, italic) {
            (true, true) => StandardFont::CourierBoldOblique,
            (true, false) => StandardFont::CourierBold,
            (false, true) => StandardFont::CourierOblique,
            (false, false) => StandardFont::Courier,
        };
        return resolve_standard(&std_f);
    }
    if q.is_serif || combined.contains("times") {
        let std_f = match (bold, italic) {
            (true, true) => StandardFont::TimesBoldItalic,
            (true, false) => StandardFont::TimesBold,
            (false, true) => StandardFont::TimesItalic,
            (false, false) => StandardFont::TimesRoman,
        };
        return resolve_standard(&std_f);
    }
    let std_f = match (bold, italic) {
        (true, true) => StandardFont::HelveticaBoldOblique,
        (true, false) => StandardFont::HelveticaBold,
        (false, true) => StandardFont::HelveticaOblique,
        (false, false) => StandardFont::Helvetica,
    };
    resolve_standard(&std_f)
}

/// Resolves PDF font queries against real installed OS fonts (with Foxit/Liberation fallback).
#[must_use]
pub fn resolve_font(query: &FontQuery) -> Option<(FontData, u32)> {
    match query {
        FontQuery::Standard(s) => Some(resolve_standard(s)),
        FontQuery::Fallback(f) => Some(resolve_fallback(f)),
    }
}
