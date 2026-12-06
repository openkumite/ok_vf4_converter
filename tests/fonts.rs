#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

#[test]
fn malformed_font_containers_fail() {
    use ok_vf4_converter::misc::{decode_fts, decode_ftx};
    assert!(decode_fts(&[]).is_err());
    let mut data = vec![0; 64];
    data[0..4].copy_from_slice(&2u32.to_le_bytes());
    data[4..8].copy_from_slice(&32u32.to_le_bytes());
    data[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(decode_fts(&data).is_err());
    data[0..4].copy_from_slice(b"ftx\0");
    data[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(decode_ftx(&data).is_err());
}

#[test]
fn evolution_english_font_containers() {
    let Some(path) = std::env::var_os("T_VF4EVO") else {
        eprintln!("skipped: T_VF4EVO is unset");
        return;
    };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let mut count = 0;
    for f in &game.files {
        if !f.path.starts_with("VF4FILES/FTX_US/") || !f.path.ends_with(".FTS") {
            continue;
        }
        let text = ok_vf4_converter::misc::decode_fts(&game.read(f).unwrap())
            .map_err(|e| format!("{}: {e:#}", f.path))
            .unwrap();
        assert!(text.font.atlas.is_some(), "{}", f.path);
        assert_eq!(text.font.chars.chars().count(), text.font.glyphs.len());
        if f.path.ends_with("LC_MAINSEL.FTS") {
            assert_eq!(text.strings.len(), 49);
            assert_eq!(text.font.glyphs.len(), 61);
            assert_eq!(
                text.strings[1],
                "Ｆｉｇｈｔ　ａｇａｉｎｓｔ　ＣＰＵ－ｃｏｎｔｒｏｌｌｅｄ　ｏｐｐｏｎｅｎｔｓ．"
            );
            assert!(text.strings[38].starts_with("<ALN_R><IMG_MARU>"));
        }
        if f.path.ends_with("TRIAL_TITLE_A26.FTS") {
            assert_eq!(text.font.atlas.as_ref().unwrap().h, 512);
        }
        if f.path.ends_with("TRIAL_COMBO_KAGE.FTS") {
            assert_eq!(text.strings[0].chars().next(), char::from_u32(0xfaaa1));
            assert!(text.font.chars.contains(char::from_u32(0xfaaa1).unwrap()));
        }
        count += 1;
    }
    assert_eq!(count, 128);
}
