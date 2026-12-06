//! The browser hands the converter an already-open disc, without a local path.
use anyhow::Context;

#[test]
fn host_disc_has_the_same_files_and_executable_as_the_path_reader() -> anyhow::Result<()> {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return Ok(()) };
    let path = std::path::Path::new(&path);
    let native = ok_vf4_converter::disc::Game::open(path)?;
    let stream = ok_vf4_converter::disc::Game::from_disc(ok_converter_common::disc::Disc::open_path(path)?)?;
    let entries = |g: &ok_vf4_converter::disc::Game| {
        g.files.iter().map(|f| (f.path.clone(), f.size, f.member_of)).collect::<Vec<_>>()
    };
    assert_eq!(entries(&native), entries(&stream));
    for name in ["SYSTEM.CNF", "SLUS_206.16"] {
        let n = native.files.iter().find(|f| f.path == name).context("disc entry missing")?;
        let s = stream.files.iter().find(|f| f.path == name).context("disc entry missing")?;
        assert_eq!(native.read(n)?, stream.read(s)?);
    }
    Ok(())
}
