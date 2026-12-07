//! Refresh one fighter's model for rendering comparisons; not a distribution pack.
use anyhow::{Context, Result};
use ok_vf4_converter::{assemble, disc::Game, fighters, gltf, texture, util};
use std::{collections::HashMap, path::PathBuf, sync::Arc};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    let game = Game::open(std::path::Path::new(args.get(1).context("disc")?))?;
    let dir = args.get(2).context("fighter directory")?.to_string_lossy();
    let out = PathBuf::from(args.get(3).context("output fighters directory")?);
    anyhow::ensure!(
        !out.ancestors().any(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())),
        "output directory must not pass through a symlink"
    );
    let ft = fighters::fighters(game.version).iter().find(|f| f.dir == dir).context("unknown fighter")?;
    let prefix = format!("VF4FILES/CH_{dir}/");
    let mut banks = HashMap::new();
    for file in game
        .files
        .iter()
        .filter(|f| f.path.starts_with(&prefix) && (f.path.ends_with(".TEX") || f.path.ends_with(".TEX_GZ")))
    {
        let raw = game.read(file)?;
        let raw = util::maybe_gunzip(&raw)?.unwrap_or(raw);
        let refs = texture::decode_tex_bank(&raw, false)?
            .into_iter()
            .map(|e| {
                e.map(|e| {
                    Ok(gltf::TexRef {
                        alpha: e.image.alpha_kind(),
                        png: e.image.to_png()?,
                        color: [1.0; 4],
                        size: (e.image.w, e.image.h),
                        ambient: 1.0,
                        specular: [0.0; 3],
                        spec_power: 2.0,
                        mapping_flags: 0,
                    })
                })
                .transpose()
            })
            .collect::<Result<Vec<_>>>()?;
        banks.insert(file.path.clone(), Arc::new(refs));
    }
    let options = assemble::costume_items(&game, "");
    let (_, rigid) = assemble::all_costume_items(&game);
    std::fs::create_dir_all(&out)?;
    for (ci, code) in ft.costumes.iter().enumerate() {
        let (model, texs, _sources) =
            assemble::fighter(&game, &banks, &options, &rigid, prefix.trim_end_matches('/'), ft.dir, ci, code)
                .context("fighter assembly")?;
        let file = out.join(format!("{}_{}.glb", dir.to_lowercase(), ci + 1));
        if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
            std::fs::remove_file(&file)?;
        }
        std::fs::write(&file, gltf::model_to_glb(&model, ft.name, &texs)?)?;
        println!("{}", file.display());
    }
    Ok(())
}
