use crate::fonts::{detect_script, FontPaths, Script};
use crate::note::{Note, Slide};
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use anyhow::{Context, Result};
use image::{Rgba, RgbaImage};
use imageproc::drawing::draw_text_mut;
use std::path::PathBuf;

const SIZE: u32 = 1080;
const PADDING: f32 = 90.0;
const CONTENT_WIDTH: f32 = SIZE as f32 - PADDING * 2.0;

// Fixed vertical zones (all measured from top)
const FRAME_TOP: u32 = 70;       // top accent line y
const FRAME_BOTTOM: u32 = 1010;  // bottom accent line y
const BOTTOM_AREA_TOP: f32 = (FRAME_BOTTOM + 16) as f32;  // signature/hashtag start y
const USABLE_TOP: f32 = (FRAME_TOP + 30) as f32;           // content start y
const USABLE_BOTTOM: f32 = (FRAME_BOTTOM - 16) as f32;    // content end y (above bottom items)

pub fn render_note(note: &Note) -> Result<Vec<PathBuf>> {
    // Detect script from the full note content to pick the right font
    let all_text = note.slides.iter().map(|s| {
        format!("{} {}", s.heading.as_deref().unwrap_or(""), s.body)
    }).collect::<Vec<_>>().join(" ");
    let script = detect_script(&all_text);

    let font_paths = FontPaths::resolve(script)?;

    let regular_font = FontVec::try_from_vec(std::fs::read(&font_paths.regular)
        .with_context(|| format!("Cannot read font: {}", font_paths.regular.display()))?)
        .context("Failed to load regular font")?;
    let bold_font = FontVec::try_from_vec(std::fs::read(&font_paths.bold)
        .with_context(|| format!("Cannot read font: {}", font_paths.bold.display()))?)
        .context("Failed to load bold font")?;
    let italic_font = FontVec::try_from_vec(std::fs::read(&font_paths.italic)
        .with_context(|| format!("Cannot read font: {}", font_paths.italic.display()))?)
        .context("Failed to load italic font")?;
    let bold_italic_font = FontVec::try_from_vec(std::fs::read(&font_paths.bold_italic)
        .with_context(|| format!("Cannot read font: {}", font_paths.bold_italic.display()))?)
        .context("Failed to load bold-italic font")?;

    let bg = parse_hex(&note.meta.bg)?;
    let text_color = parse_hex(&note.meta.text)?;
    let accent_color = parse_hex(&note.meta.accent)?;

    let stem = note
        .source_path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let dir = note.source_path.parent().unwrap_or(std::path::Path::new("."));

    let mut outputs: Vec<PathBuf> = Vec::new();

    for (i, slide) in note.slides.iter().enumerate() {
        let filename = if note.slides.len() == 1 {
            format!("{}.png", stem)
        } else {
            format!("{}-{:02}.png", stem, i + 1)
        };
        let out_path = dir.join(&filename);

        // For carousel, each slide uses its own ## heading as title.
        // For quote/post/anything else, use the global title from frontmatter.
        let global_title = if note.meta.layout == "carousel" {
            None
        } else {
            note.meta.title.as_deref()
        };

        let img = render_slide(
            slide,
            global_title,
            &note.meta.hashtags,
            &regular_font,
            &bold_font,
            &italic_font,
            &bold_italic_font,
            bg,
            text_color,
            accent_color,
        )?;

        img.save(&out_path)
            .with_context(|| format!("Cannot save {}", out_path.display()))?;

        outputs.push(out_path);
    }

    Ok(outputs)
}

/// A span of text with a specific style.
#[derive(Clone)]
struct StyledRun {
    text: String,
    bold: bool,
    italic: bool,
}

/// Parse a markdown inline string into styled runs.
/// Supports **bold**, *italic*, ***bold-italic***, _italic_, __bold__.
fn parse_inline(s: &str) -> Vec<StyledRun> {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let parser = Parser::new(s);
    let mut runs = Vec::new();
    let mut is_bold = false;
    let mut is_italic = false;
    for event in parser {
        match event {
            Event::Start(Tag::Strong) => is_bold = true,
            Event::End(TagEnd::Strong) => is_bold = false,
            Event::Start(Tag::Emphasis) => is_italic = true,
            Event::End(TagEnd::Emphasis) => is_italic = false,
            Event::Text(t) => runs.push(StyledRun {
                text: t.to_string(),
                bold: is_bold,
                italic: is_italic,
            }),
            Event::Code(t) => runs.push(StyledRun {
                text: t.to_string(),
                bold: false,
                italic: true, // render inline code as italic
            }),
            Event::SoftBreak | Event::HardBreak => runs.push(StyledRun {
                text: "\n".to_string(),
                bold: false,
                italic: false,
            }),
            _ => {}
        }
    }
    runs
}

/// Pick the right font face for a run.
fn font_for<'a>(run: &StyledRun, regular: &'a FontVec, bold: &'a FontVec, italic: &'a FontVec, bold_italic: &'a FontVec) -> &'a FontVec {
    match (run.bold, run.italic) {
        (true, true) => bold_italic,
        (true, false) => bold,
        (false, true) => italic,
        (false, false) => regular,
    }
}


/// Word-wrap styled runs into lines of styled runs, respecting CONTENT_WIDTH.
fn wrap_runs(runs: &[StyledRun], scale: PxScale, regular: &FontVec, bold: &FontVec, italic: &FontVec, bold_italic: &FontVec) -> Vec<Vec<StyledRun>> {
    let mut lines: Vec<Vec<StyledRun>> = Vec::new();
    let mut current_line: Vec<StyledRun> = Vec::new();
    let mut current_width = 0.0_f32;

    for run in runs {
        // Split on newlines first
        let parts: Vec<&str> = run.text.split('\n').collect();
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                // Newline — flush current line
                lines.push(current_line.clone());
                current_line.clear();
                current_width = 0.0;
            }
            if part.is_empty() { continue; }
            // Split part into words, preserving style
            let font = font_for(run, regular, bold, italic, bold_italic);
            for word in part.split_whitespace() {
                let word_with_space = if current_line.is_empty() && current_width == 0.0 {
                    word.to_string()
                } else {
                    format!(" {}", word)
                };
                let word_w = measure_text_width(font, scale, &word_with_space);
                if current_width + word_w > CONTENT_WIDTH && !current_line.is_empty() {
                    lines.push(current_line.clone());
                    current_line.clear();
                    current_width = 0.0;
                    let plain_word = word.to_string();
                    let plain_w = measure_text_width(font, scale, &plain_word);
                    current_line.push(StyledRun { text: plain_word, bold: run.bold, italic: run.italic });
                    current_width = plain_w;
                } else {
                    current_width += word_w;
                    current_line.push(StyledRun { text: word_with_space, bold: run.bold, italic: run.italic });
                }
            }
        }
    }
    if !current_line.is_empty() { lines.push(current_line); }
    lines
}

/// Draw a line of styled runs, left- or right-aligned.
fn draw_styled_line(
    img: &mut RgbaImage,
    line: &[StyledRun],
    scale: PxScale,
    y: i32,
    color: Rgba<u8>,
    is_rtl: bool,
    regular: &FontVec,
    bold: &FontVec,
    italic: &FontVec,
    bold_italic: &FontVec,
) {
    let total_w: f32 = line.iter().map(|r| measure_text_width(font_for(r, regular, bold, italic, bold_italic), scale, &r.text)).sum();
    let mut x = if is_rtl {
        (SIZE as f32 - PADDING - total_w).max(PADDING)
    } else {
        PADDING
    };
    for run in line {
        let font = font_for(run, regular, bold, italic, bold_italic);
        draw_text_mut(img, color, x as i32, y, scale, font, &run.text);
        x += measure_text_width(font, scale, &run.text);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_slide(
    slide: &Slide,
    global_title: Option<&str>,
    hashtags: &[String],
    regular: &FontVec,
    bold: &FontVec,
    italic: &FontVec,
    bold_italic: &FontVec,
    bg: Rgba<u8>,
    text_color: Rgba<u8>,
    accent_color: Rgba<u8>,
) -> Result<RgbaImage> {
    let mut img = RgbaImage::from_pixel(SIZE, SIZE, bg);

    // Detect script from slide content for alignment
    let all_text = format!(
        "{} {}",
        slide.heading.as_deref().or(global_title).unwrap_or(""),
        &slide.body
    );
    let script = detect_script(&all_text);
    let is_rtl = matches!(script, Script::Persian);

    // Subtle accent lines (top + bottom) — fixed frame
    let accent_line_color = Rgba([accent_color[0], accent_color[1], accent_color[2], 80]);
    for x in (PADDING as u32)..(SIZE - PADDING as u32) {
        for y in FRAME_TOP..(FRAME_TOP + 3) { img.put_pixel(x, y, accent_line_color); }
        for y in FRAME_BOTTOM..(FRAME_BOTTOM + 3) { img.put_pixel(x, y, accent_line_color); }
    }

    // ── Measure total content height so we can vertically center it ──────────
    let title_text = slide.heading.as_deref().or(global_title);
    let body_scale = if slide.body.is_empty() {
        PxScale::from(40.0)
    } else {
        fit_font_size(regular, &slide.body, title_text.is_some())
    };
    // Title is always larger than body — at least 1.3× body size, minimum 52px
    let title_scale = PxScale::from((body_scale.x * 1.3).max(52.0));

    let mut content_height = 0.0_f32;

    // Title height
    if let Some(title) = title_text {
        let lines = wrap_text(title, bold, title_scale, CONTENT_WIDTH);
        content_height += lines.len() as f32 * (line_height(bold, title_scale) + 6.0);
        content_height += 28.0; // gap after title
    }

    // Body height
    if !slide.body.is_empty() {
        content_height += body_render_height(regular, &slide.body, body_scale);
    }

    // Vertically center content between the two frame lines
    let usable_height = USABLE_BOTTOM - USABLE_TOP;
    let mut cursor_y = USABLE_TOP + ((usable_height - content_height) / 2.0).max(0.0);

    // ── Render title ─────────────────────────────────────────────────────────
    if let Some(title) = title_text {
        let lines = wrap_text(title, bold, title_scale, CONTENT_WIDTH);
        for line in &lines {
            draw_aligned_text(&mut img, bold, title_scale, line, cursor_y as i32, text_color, is_rtl);
            cursor_y += line_height(bold, title_scale) + 6.0;
        }
        cursor_y += 28.0;
    }

    // ── Render body with inline markdown formatting ───────────────────────────
    if !slide.body.is_empty() {
        let lh = line_height(regular, body_scale);
        for raw_line in slide.body.split('\n') {
            if raw_line.trim().is_empty() {
                cursor_y += lh * 0.6;
                continue;
            }
            let runs = parse_inline(raw_line.trim());
            let wrapped = wrap_runs(&runs, body_scale, regular, bold, italic, bold_italic);
            for line in &wrapped {
                draw_styled_line(&mut img, line, body_scale, cursor_y as i32, text_color, is_rtl, regular, bold, italic, bold_italic);
                cursor_y += lh + 4.0;
            }
        }
    }

    // ── Hashtags + signature — both sit below the bottom frame line ──────────
    let sig_scale = PxScale::from(26.0);
    let tag_scale = PxScale::from(28.0);
    let bottom_y = BOTTOM_AREA_TOP as i32;

    if !hashtags.is_empty() {
        let tag_str = hashtags
            .iter()
            .map(|h| format!("#{}", h))
            .collect::<Vec<_>>()
            .join("  ");
        draw_centered_text(&mut img, regular, tag_scale, &tag_str, bottom_y, accent_color);
    }

    // Signature — very light, bottom-right for LTR, bottom-left for RTL
    {
        let sig_text = "@nobeh";
        let sig_color = Rgba([accent_color[0], accent_color[1], accent_color[2], 60]);
        let sig_x = if is_rtl {
            PADDING as i32
        } else {
            let w = measure_text_width(regular, sig_scale, sig_text);
            (SIZE as f32 - PADDING - w) as i32
        };
        draw_text_mut(&mut img, sig_color, sig_x, bottom_y, sig_scale, regular, sig_text);
    }

    Ok(img)}

/// Compute the total rendered height of body text at a given font size.
fn body_render_height(font: &FontVec, body: &str, scale: PxScale) -> f32 {
    let lh = line_height(font, scale);
    let mut total = 0.0_f32;
    for raw_line in body.split('\n') {
        if raw_line.trim().is_empty() {
            total += lh * 0.6;
        } else {
            let wrapped = wrap_text(raw_line.trim(), font, scale, CONTENT_WIDTH);
            total += (lh + 4.0) * wrapped.len() as f32;
        }
    }
    total
}

/// Pick the largest font size where the body fits within the available vertical space.
/// Also applies a word-count penalty so medium-length text doesn't feel oversized.
fn fit_font_size(font: &FontVec, body: &str, has_title: bool) -> PxScale {
    const MIN_BODY_PX: f32 = 26.0;
    const MAX_BODY_PX: f32 = 66.0;
    const STEP: f32 = 1.0;

    // Usable height between frame lines, minus title reserve if present
    let title_reserve = if has_title { 120.0 } else { 0.0 };
    let available = (USABLE_BOTTOM - USABLE_TOP) - title_reserve;

    // Word-count based ceiling: fewer words → larger allowed max
    let word_count = body.split_whitespace().count();
    let word_ceiling = if word_count <= 8 {
        66.0_f32
    } else if word_count <= 30 {
        // Linear interpolation from 66 down to 54 between 8–30 words
        66.0 - (word_count as f32 - 8.0) * (12.0 / 22.0)
    } else if word_count <= 70 {
        // Linear interpolation from 54 down to 42 between 30–70 words
        54.0 - (word_count as f32 - 30.0) * (12.0 / 40.0)
    } else {
        42.0
    };

    let effective_max = MAX_BODY_PX.min(word_ceiling);

    // Start from effective max and step down until it fits vertically
    let mut size = effective_max;
    while size > MIN_BODY_PX {
        let h = body_render_height(font, body, PxScale::from(size));
        if h <= available {
            break;
        }
        size -= STEP;
    }
    PxScale::from(size)
}

/// Draw text horizontally centered (used for hashtags).
fn draw_centered_text(
    img: &mut RgbaImage,
    font: &FontVec,
    scale: PxScale,
    text: &str,
    y: i32,
    color: Rgba<u8>,
) {
    let text_width = measure_text_width(font, scale, text);
    let x = ((SIZE as f32 - text_width) / 2.0).max(PADDING) as i32;
    draw_text_mut(img, color, x, y, scale, font, text);
}

/// Draw text aligned to the left (LTR) or right (RTL) edge.
fn draw_aligned_text(
    img: &mut RgbaImage,
    font: &FontVec,
    scale: PxScale,
    text: &str,
    y: i32,
    color: Rgba<u8>,
    is_rtl: bool,
) {
    let x = if is_rtl {
        let text_width = measure_text_width(font, scale, text);
        (SIZE as f32 - PADDING - text_width).max(PADDING) as i32
    } else {
        PADDING as i32
    };
    draw_text_mut(img, color, x, y, scale, font, text);
}

fn wrap_text(text: &str, font: &FontVec, scale: PxScale, max_width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{} {}", current, word)
        };

        if measure_text_width(font, scale, &candidate) <= max_width {
            current = candidate;
        } else {
            if !current.is_empty() {
                lines.push(current.clone());
            }
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn measure_text_width(font: &FontVec, scale: PxScale, text: &str) -> f32 {
    let scaled = font.as_scaled(scale);
    text.chars()
        .map(|c| scaled.h_advance(scaled.glyph_id(c)))
        .sum()
}

fn line_height(font: &FontVec, scale: PxScale) -> f32 {
    let scaled = font.as_scaled(scale);
    scaled.ascent() - scaled.descent() + scaled.line_gap()
}

fn parse_hex(hex: &str) -> Result<Rgba<u8>> {
    let hex = hex.trim_start_matches('#');
    anyhow::ensure!(hex.len() == 6, "Color must be 6-digit hex: #{}", hex);
    let r = u8::from_str_radix(&hex[0..2], 16)?;
    let g = u8::from_str_radix(&hex[2..4], 16)?;
    let b = u8::from_str_radix(&hex[4..6], 16)?;
    Ok(Rgba([r, g, b, 255]))
}
