use anyhow::{anyhow, Result};
use std::path::PathBuf;

/// Which script family is being rendered.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Script {
    Latin,   // LTR — Merriweather serif
    Persian, // RTL — Noto Naskh Arabic UI
}

pub struct FontPaths {
    pub regular: PathBuf,
    pub bold: PathBuf,
    pub italic: PathBuf,
    pub bold_italic: PathBuf,
}

impl FontPaths {
    pub fn resolve(script: Script) -> Result<FontPaths> {
        match script {
            Script::Latin => latin_serif(),
            Script::Persian => persian_serif(),
        }
    }
}

fn latin_serif() -> Result<FontPaths> {
    let home = std::env::var("HOME").unwrap_or_default();
    // Variable fonts — one file covers all weights
    let mw = format!("{}/Library/Fonts/Merriweather[opsz,wdth,wght].ttf", home);
    let mw_italic = format!("{}/Library/Fonts/Merriweather-Italic[opsz,wdth,wght].ttf", home);

    let candidates_regular: &[&str] = &[
        mw.as_str(),
        "/Library/Fonts/NewYorkLarge-Regular.otf",
        "/System/Library/Fonts/NewYork.ttf",
        "/System/Library/Fonts/Supplemental/PTSerif.ttc",
    ];
    let candidates_bold: &[&str] = &[
        // Variable font can't select weight via ab_glyph — use New York bold as fallback
        "/Library/Fonts/NewYorkLarge-Bold.otf",
        "/Library/Fonts/NewYorkMedium-Bold.otf",
        "/System/Library/Fonts/Supplemental/PTSerif.ttc",
    ];
    let candidates_italic: &[&str] = &[
        mw_italic.as_str(),
        "/Library/Fonts/NewYorkLarge-RegularItalic.otf",
        "/System/Library/Fonts/NewYorkItalic.ttf",
    ];
    let candidates_bold_italic: &[&str] = &[
        "/Library/Fonts/NewYorkLarge-BoldItalic.otf",
        "/Library/Fonts/NewYorkMedium-BoldItalic.otf",
        mw_italic.as_str(),
    ];
    Ok(FontPaths {
        regular: first_existing(candidates_regular)
            .ok_or_else(|| anyhow!("No Latin serif font found"))?,
        bold: first_existing(candidates_bold)
            .ok_or_else(|| anyhow!("No Latin serif bold font found"))?,
        italic: first_existing(candidates_italic)
            .ok_or_else(|| anyhow!("No Latin serif italic font found"))?,
        bold_italic: first_existing(candidates_bold_italic)
            .ok_or_else(|| anyhow!("No Latin serif bold-italic font found"))?,
    })
}

fn persian_serif() -> Result<FontPaths> {
    let home = std::env::var("HOME").unwrap_or_default();
    let medium = format!("{}/Library/Fonts/NotoSansArabicUI-Medium.ttf", home);
    let regular = format!("{}/Library/Fonts/NotoSansArabicUI-Regular.ttf", home);
    let bold = format!("{}/Library/Fonts/NotoSansArabicUI-Bold.ttf", home);
    let nastaliq = "/System/Library/Fonts/NotoNastaliq.ttc";

    let candidates = &[
        medium.as_str(),
        regular.as_str(),
        nastaliq,
    ];
    let candidates_bold = &[
        bold.as_str(),
        medium.as_str(),
        nastaliq,
    ];
    // Persian doesn't have distinct italic/bold-italic — reuse regular/bold
    let regular_path = first_existing(candidates)
        .ok_or_else(|| anyhow!("No Persian font found"))?;
    let bold_path = first_existing(candidates_bold)
        .ok_or_else(|| anyhow!("No Persian bold font found"))?;
    Ok(FontPaths {
        italic: regular_path.clone(),
        bold_italic: bold_path.clone(),
        regular: regular_path,
        bold: bold_path,
    })
}

fn first_existing(paths: &[&str]) -> Option<PathBuf> {
    paths.iter().map(PathBuf::from).find(|p| p.exists())
}

/// Detect script from text content — Persian/Arabic vs Latin.
pub fn detect_script(text: &str) -> Script {
    let persian_count = text.chars().filter(|c| matches!(c,
        '\u{0600}'..='\u{06FF}' |  // Arabic/Persian block
        '\u{0750}'..='\u{077F}' |  // Arabic Supplement
        '\u{08A0}'..='\u{08FF}' |  // Arabic Extended-A
        '\u{FB50}'..='\u{FDFF}' |  // Arabic Presentation Forms-A
        '\u{FE70}'..='\u{FEFF}'    // Arabic Presentation Forms-B
    )).count();
    let latin_count = text.chars().filter(|c| c.is_ascii_alphabetic()).count();

    if persian_count > latin_count {
        Script::Persian
    } else {
        Script::Latin
    }
}
