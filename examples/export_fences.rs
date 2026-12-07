//! Refresh fence, statue and secondary-motion metadata from the retail Evolution ELF.
fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let input = args.get(1).ok_or_else(|| anyhow::anyhow!("export_fences ELF OUTPUT [EXTRACTED_FILES]"))?;
    let output = args.get(2).ok_or_else(|| anyhow::anyhow!("missing output"))?;
    let data = std::fs::read(input)?;
    let table = ok_vf4_converter::fightdata::parse_fences_evo(&data)?;
    let output = std::path::Path::new(output);
    let put = |file: &std::path::Path, value: serde_json::Value| -> anyhow::Result<()> {
        let temporary = file.with_extension("json.tmp");
        std::fs::write(&temporary, serde_json::to_vec(&value)?)?;
        std::fs::rename(temporary, file)?;
        Ok(())
    };
    put(output, table)?;
    if let Some(parent) = output.parent() {
        put(
            &parent.join("secondary.json"),
            ok_vf4_converter::fightdata::parse_secondary_with_items_evo(&data, |name| {
                let root = args.get(3)?;
                let code = name.split('_').next()?;
                // Extracted items live under the character's primary bank folder.
                std::fs::read(std::path::Path::new(root).join(format!("CH_{code}")).join(name)).ok().or_else(|| {
                    std::fs::read_dir(root).ok()?.flatten().find_map(|dir| std::fs::read(dir.path().join(name)).ok())
                })
            })?,
        )?;
        put(&parent.join("dynamic_lights.json"), ok_vf4_converter::fightdata::parse_dynamic_lights_evo(&data)?)?;
    }
    Ok(())
}
