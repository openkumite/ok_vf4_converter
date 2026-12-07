use anyhow::{Context, Result};
use std::path::PathBuf;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    let game = ok_vf4_converter::disc::Game::open(&PathBuf::from(args.get(1).context("disc image")?))?;
    let out = PathBuf::from(args.get(2).context("text output directory")?);
    std::fs::create_dir_all(&out)?;
    let file = game
        .files
        .iter()
        .find(|f| f.path.eq_ignore_ascii_case("VF4FILES/FTX_US/KANJI_COM.FTX"))
        .context("keyboard font")?;
    let font = ok_vf4_converter::misc::decode_ftx(&game.read(file)?)?;
    let atlas = font.atlas.context("keyboard font atlas")?;
    let data = serde_json::json!({"format": "vf4evo_font_strings", "image": "ui/text/kanji_com.png", "size": [atlas.w, atlas.h], "glyphs": font.glyphs, "strings": []});
    for (name, bytes) in [("kanji_com.png", atlas.to_png()?), ("kanji_com.json", serde_json::to_vec(&data)?)] {
        let temporary = out.join(format!(".{name}.tmp"));
        std::fs::write(&temporary, bytes)?;
        std::fs::rename(temporary, out.join(name))?;
    }
    Ok(())
}
