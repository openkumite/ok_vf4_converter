//! Refresh the entrance/winner camera metadata without reconverting meshes.
fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, input, output] = args.as_slice() else { anyhow::bail!("export_cameras ELF OUTPUT") };
    let data = std::fs::read(input)?;
    let table = ok_vf4_converter::fightdata::parse_cameras_evo(&data)?;
    std::fs::write(output, serde_json::to_vec_pretty(&table)?)?;
    Ok(())
}
