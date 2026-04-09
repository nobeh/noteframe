mod fonts;
mod note;
mod render;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// Generate Instagram-ready images from Markdown notes
#[derive(Parser)]
#[command(name = "noteframe", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Generate image(s) from a Markdown note
    Post {
        /// Path to the .md note file
        file: PathBuf,
    },
    /// Create a new note from a template
    New {
        /// Title of the post
        title: String,
        /// Output directory (default: notes/)
        #[arg(short, long, default_value = "notes")]
        dir: PathBuf,
        /// Layout: post (single image) or carousel (one image per ## section)
        #[arg(short, long, default_value = "post")]
        layout: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Post { file } => {
            let note = note::Note::load(&file)?;
            let outputs = render::render_note(&note)?;
            for path in &outputs {
                println!("✓ {}", path.display());
            }
        }
        Command::New { title, dir, layout } => {
            std::fs::create_dir_all(&dir)?;
            let slug = slugify(&title);
            let path = dir.join(format!("{}.md", slug));
            if path.exists() {
                anyhow::bail!("File already exists: {}", path.display());
            }
            let content = new_note_template(&title, &layout);
            std::fs::write(&path, content)?;
            println!("✓ Created {}", path.display());
        }
    }

    Ok(())
}

fn slugify(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn new_note_template(title: &str, layout: &str) -> String {
    format!(
        "---\ntitle: \"{title}\"\nlayout: {layout}\nbg: \"#FAFAF8\"\ntext: \"#1A1A1A\"\naccent: \"#AAAAAA\"\nhashtags: []\n---\n\nWrite your post content here.\n"
    )
}
