//! Refresh only Command Training and CTRL metadata while developing the port.
//! A distribution pack must still be produced by the complete pack converter.
use anyhow::{Context, Result};
use std::path::PathBuf;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    let game = ok_vf4_converter::disc::Game::open(&PathBuf::from(args.get(1).context("disc image")?))?;
    let out = PathBuf::from(args.get(2).context("gameplay output directory")?);
    std::fs::create_dir_all(&out)?;
    let elf = game.files.iter().find(|f| f.path == "SLUS_206.16").context("Evolution executable")?;
    let setup = ok_vf4_converter::fightdata::parse_command_training_evo(&game.read(elf)?)?;
    std::fs::write(out.join("command_training.json"), serde_json::to_vec(&setup)?)?;
    let throws = ok_vf4_converter::fightdata::parse_throws_evo(&game.read(elf)?)?;
    std::fs::write(out.join("throws.json"), serde_json::to_vec(&throws)?)?;
    let sounds = ok_vf4_converter::fightdata::parse_sounds_evo(&game.read(elf)?)?;
    let sound_path = out.join("sounds.json");
    if std::fs::symlink_metadata(&sound_path).is_ok_and(|m| m.file_type().is_symlink()) {
        std::fs::remove_file(&sound_path)?;
    }
    std::fs::write(sound_path, serde_json::to_vec(&sounds)?)?;
    let mut names = ok_vf4_converter::charlogic::GlobalMotionNames::new();
    for bank in ok_vf4_converter::charlogic::motion_banks(game.version) {
        let name = format!("MOTDAT_MASK_{}.BIN", bank.key);
        let file = game
            .files
            .iter()
            .find(|f| f.path.rsplit('/').next() == Some(name.as_str()))
            .context("motion names missing")?;
        names.add(bank.id_base(), ok_vf4_converter::charlogic::parse_motion_names(&game.read(file)?)?);
    }
    let basic = ok_vf4_converter::charlogic::parse_basic_motions(&game.read(elf)?, &names, game.version)?;
    let basic_path = out.join("basic_motions.json");
    if std::fs::symlink_metadata(&basic_path).is_ok_and(|m| m.file_type().is_symlink()) {
        std::fs::remove_file(&basic_path)?;
    }
    std::fs::write(basic_path, serde_json::to_vec(&basic)?)?;
    for bank in ok_vf4_converter::charlogic::motion_banks(game.version) {
        let read = |name: String| -> Result<Vec<u8>> {
            let file = game
                .files
                .iter()
                .find(|f| f.path.rsplit('/').next() == Some(name.as_str()))
                .context("motion metadata missing")?;
            game.read(file)
        };
        let labels = ok_vf4_converter::charlogic::parse_motion_names(&read(format!("MOTDAT_MASK_{}.BIN", bank.key))?)?;
        let head = ok_vf4_converter::charlogic::parse_mothead_evo(
            &read(format!("MOTHEAD_{}.BIN", bank.key))?,
            labels.get((bank.first - bank.id_base()) as usize..).context("motion bank label range")?,
            bank.first,
            &names,
        )?;
        let path = out.join(format!("moves_{}.json", bank.key.to_lowercase()));
        let mut existing: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        *existing.get_mut("mothead").context("existing motion header")? = head;
        // Development overlays link to an immutable converted pack. Replace
        // the overlay entry, never write through its symlink into that pack.
        if std::fs::symlink_metadata(&path)?.file_type().is_symlink() {
            std::fs::remove_file(&path)?;
        }
        std::fs::write(path, serde_json::to_vec(&existing)?)?;
    }
    for file in &game.files {
        let name = file.path.rsplit('/').next().unwrap_or_default().to_ascii_uppercase();
        let value = if name.starts_with("CMTR_") && name.ends_with(".BIN") {
            ok_vf4_converter::cmtr::parse(&game.read(file)?)?
        } else if name.starts_with("CTRL_") || name.starts_with("CTTR_") {
            ok_vf4_converter::charlogic::parse_ctrl(&game.read(file)?, &names)?
        } else {
            continue;
        };
        std::fs::write(out.join(format!("{}.json", name.to_lowercase())), serde_json::to_vec(&value)?)?;
    }
    Ok(())
}
