//! Inspect original material state while implementing native rendering.
use anyhow::{Context, Result};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(args.get(1).context("disc")?))?;
    let filter = args.get(2).context("path filter")?.to_string_lossy();
    for file in game.files.iter().filter(|f| f.path.contains(filter.as_ref()) && f.path.contains("LNK")) {
        let raw = game.read(file)?;
        println!("{} {:?}", file.path, ok_vf4_converter::texid::parse_materials(&raw)?);
    }
    Ok(())
}
