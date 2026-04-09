set shell := ["bash", "-c"]

# Default: list available recipes
default:
    @just --list

# Build the noteframe binary
build:
    cargo build --release

# Generate image(s) from a Markdown note
# Usage: just post notes/my-note.md
post file:
    cargo run --release -- post {{file}}

# Create a new note from a template
# Usage: just new "My Post Title"
# Usage: just new "My Post Title" --layout carousel
new title *args:
    cargo run --release -- new "{{title}}" {{args}}

# Run tests
test:
    cargo test

# Clean build artifacts
clean:
    cargo clean

# Install the binary to ~/.cargo/bin
install:
    cargo install --path .
