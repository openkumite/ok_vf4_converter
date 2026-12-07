//! Refresh one arena model for rendering comparisons; not a distribution pack.
use anyhow::{Context, Result};
use ok_vf4_converter::{assemble, disc::Game, fighters, gltf, texture, util};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    let game = Game::open(std::path::Path::new(args.get(1).context("disc")?))?;
    let code = args.get(2).context("stage code")?.to_string_lossy();
    let out = PathBuf::from(args.get(3).context("output GLB")?);
    anyhow::ensure!(
        !out.ancestors().any(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())),
        "output must not pass through a symlink"
    );
    let (_, prefix) = fighters::arenas(game.version);
    let mut banks = HashMap::new();
    for file in game
        .files
        .iter()
        .filter(|f| f.path.starts_with("VF4FILES/STAGE/") && (f.path.ends_with(".TEX") || f.path.ends_with(".TEX_GZ")))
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
    let (model, texs, _, _, _) = assemble::arena(&game, &banks, &code, prefix).context("stage assembly")?;
    std::fs::write(&out, gltf::model_to_glb(&model, &code, &texs)?)?;
    println!("{}: {} objects, {} triangles", out.display(), model.objects.len(), model.tri_count());
    Ok(())
}
