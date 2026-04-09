use anyhow::{Context, Result};
use pulldown_cmark::{Event, Parser, TagEnd};
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Deserialize)]
pub struct Frontmatter {
    pub title: Option<String>,
    /// Ignored — font is auto-selected based on script detected in content.
    #[serde(default)]
    #[allow(dead_code)]
    pub font: Option<String>,
    #[serde(default = "default_layout")]
    pub layout: String,
    #[serde(default = "default_bg")]
    pub bg: String,
    #[serde(default = "default_text")]
    pub text: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default)]
    pub hashtags: Vec<String>,
}

fn default_layout() -> String { "post".into() }
fn default_bg() -> String { "#FFFFFF".into() }
fn default_text() -> String { "#1A1A1A".into() }
fn default_accent() -> String { "#888888".into() }

/// A single slide: an optional heading + body paragraphs
#[derive(Debug)]
pub struct Slide {
    pub heading: Option<String>,
    pub body: String,
}

#[derive(Debug)]
pub struct Note {
    pub meta: Frontmatter,
    pub slides: Vec<Slide>,
    pub source_path: std::path::PathBuf,
}

impl Note {
    pub fn load(path: &Path) -> Result<Note> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("Cannot read {}", path.display()))?;

        let (meta, body_md) = split_frontmatter(&raw)?;
        let slides = parse_slides(&body_md, meta.layout.as_str());

        Ok(Note {
            meta,
            slides,
            source_path: path.to_path_buf(),
        })
    }
}

fn split_frontmatter(raw: &str) -> Result<(Frontmatter, String)> {
    if let Some(rest) = raw.strip_prefix("---") {
        if let Some(idx) = rest.find("\n---") {
            let yaml = &rest[..idx];
            let body = rest[idx + 4..].trim_start_matches('\n').to_string();
            let meta: Frontmatter = serde_yaml::from_str(yaml)
                .context("Failed to parse YAML frontmatter")?;
            return Ok((meta, body));
        }
    }
    // No frontmatter — use defaults
    let meta: Frontmatter = serde_yaml::from_str("{}").unwrap();
    Ok((meta, raw.to_string()))
}

fn parse_slides(md: &str, layout: &str) -> Vec<Slide> {
    if layout != "carousel" {
        // "quote", "post", or anything else → single slide
        // Store raw markdown so the renderer can handle inline formatting
        return vec![Slide { heading: None, body: md.trim().to_string() }];
    }

    // Carousel: split on ## headings by scanning raw lines.
    // This preserves inline markdown in the body for each slide.
    let mut slides: Vec<Slide> = Vec::new();
    let mut current_heading: Option<String> = None;
    let mut current_body: Vec<&str> = Vec::new();

    for line in md.lines() {
        if let Some(heading_text) = line.strip_prefix("## ") {
            // Flush previous slide
            if current_heading.is_some() || !current_body.is_empty() {
                slides.push(Slide {
                    heading: current_heading.take(),
                    body: current_body.join("\n").trim().to_string(),
                });
                current_body.clear();
            }
            current_heading = Some(heading_text.trim().to_string());
        } else {
            current_body.push(line);
        }
    }

    // Push last slide
    if current_heading.is_some() || !current_body.is_empty() {
        slides.push(Slide {
            heading: current_heading,
            body: current_body.join("\n").trim().to_string(),
        });
    }

    // If nothing was split, treat whole thing as one slide
    if slides.is_empty() {
        slides.push(Slide { heading: None, body: md.trim().to_string() });
    }

    slides
}

fn md_to_plain(md: &str) -> String {
    let parser = Parser::new(md);
    let mut out = String::new();
    for event in parser {
        match event {
            Event::Text(t) | Event::Code(t) => out.push_str(&t),
            Event::SoftBreak => out.push('\n'),
            Event::HardBreak => out.push('\n'),
            // Double newline between paragraphs to preserve visual separation
            Event::End(TagEnd::Paragraph) => out.push_str("\n\n"),
            _ => {}
        }
    }
    out.trim().to_string()
}
