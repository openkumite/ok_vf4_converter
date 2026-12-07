use anyhow::{Context, Result};
use std::path::PathBuf;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    let game = ok_vf4_converter::disc::Game::open(&PathBuf::from(args.get(1).context("disc image")?))?;
    let out = PathBuf::from(args.get(2).context("gameplay output directory")?);
    std::fs::create_dir_all(&out)?;
    for item in ok_vf4_converter::assemble::gameplay(&game)? {
        if item.file == "cameras.json"
            || item.file == "dynamic_lights.json"
            || item.file == "secondary.json"
            || item.file == "fences.json"
            || item.file == "stages.json"
            || item.file == "basic_motions.json"
            || item.file == "reactions.json"
            || item.file == "command_training.json"
            || item.file == "modes.json"
            || item.file.starts_with("moves_")
            || item.file.starts_with("ctrl_")
        {
            // Development overlays may link unchanged assets to a baseline.
            // Replacing the directory entry keeps that baseline untouched.
            let temporary = out.join(format!(".{}.{}.tmp", item.file, std::process::id()));
            std::fs::write(&temporary, serde_json::to_vec(&item.value)?)?;
            std::fs::rename(temporary, out.join(item.file))?;
        }
    }
    Ok(())
}
