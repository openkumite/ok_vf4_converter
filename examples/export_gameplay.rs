use anyhow::{Context, Result};
use std::path::PathBuf;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    let game = ok_vf4_converter::disc::Game::open(&PathBuf::from(args.get(1).context("disc image")?))?;
    let out = PathBuf::from(args.get(2).context("gameplay output directory")?);
    std::fs::create_dir_all(&out)?;
    for item in ok_vf4_converter::assemble::gameplay(&game)? {
        if item.file == "cameras.json" || item.file.starts_with("moves_") {
            std::fs::write(out.join(item.file), serde_json::to_vec(&item.value)?)?;
        }
    }
    Ok(())
}
