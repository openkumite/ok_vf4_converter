//! vf4conv: convert Virtua Fighter 4 (PS2) disc assets to modern formats and build an offline HTML5 gallery.
#![allow(clippy::all, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

#[rustfmt::skip]
mod cli;
#[rustfmt::skip]
mod gallery;

fn main() -> anyhow::Result<()> {
    cli::main()
}
