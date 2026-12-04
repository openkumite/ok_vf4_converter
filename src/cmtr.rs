//! Evolution's command training lists, `OTHER/CMTR_<chr>.BIN` (VF4: the command lists in the executable and
//! `TRAINING/CMTR_<CHR>.DEMO`). Header `u32 records, order, motions`; text keys of the move names (`WN_AKI_P`,
//! from 0x0c); records of 6 `u32` (demo id, steps offset, name key offset, two not decoded, 0) ending at id 0;
//! the demo ids in menu order (u16) up to `motions`; `(u16 motion id, u16)` pairs up to the first steps; the
//! steps: `(u32 pad, u32 frames)` pairs ending at `(0, 0)` (pad bits as VF4's demos: G 1, P 2, K 4, 0x20 back,
//! 0x40 down ...). The CMTRCC_<chr>.BIN beside it is VF4's CHECKCOMMAND (same id table + check bytecode).
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

fn u32at(d: &[u8], o: usize) -> Result<u32> {
    let b = d.get(o..o + 4).and_then(|b| b.try_into().ok()).with_context(|| format!("read past the end at {o:#x}"))?;
    Ok(u32::from_le_bytes(b))
}

fn cstr(d: &[u8], o: usize) -> String {
    let s = d.get(o..).unwrap_or_default();
    String::from_utf8_lossy(s.split(|&b| b == 0).next().unwrap_or_default()).into_owned()
}

pub fn parse(d: &[u8]) -> Result<Value> {
    let (recs, order, motions) = (u32at(d, 0)? as usize, u32at(d, 4)? as usize, u32at(d, 8)? as usize);
    ensure!(recs < order && order < motions && motions <= d.len(), "not a CMTR file");
    let mut entries = Vec::new();
    let mut first_steps = d.len();
    for o in (recs..order).step_by(24) {
        let id = u32at(d, o)?;
        if id == 0 {
            break;
        }
        let at = u32at(d, o + 4)? as usize;
        first_steps = first_steps.min(at);
        let mut steps = Vec::new();
        for k in 0..256 {
            let (pad, frames) = (u32at(d, at + 8 * k)?, u32at(d, at + 8 * k + 4)?);
            if pad == 0 && frames == 0 {
                break;
            }
            steps.push(json!({"pad": pad, "input": crate::charlogic::pad_notation(pad), "frames": frames}));
        }
        entries.push(json!({"id": id, "name_key": cstr(d, u32at(d, o + 8)? as usize),
            "u12": u32at(d, o + 12)?, "u16": u32at(d, o + 16)?, "steps": steps}));
    }
    let u16s = |a: usize, b: usize| -> Vec<u16> {
        d.get(a..b).unwrap_or_default().as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect()
    };
    let menu: Vec<u16> = u16s(order, motions).into_iter().take_while(|&x| x != 0).collect();
    let pairs: Vec<[u16; 2]> =
        u16s(motions, first_steps).as_chunks::<2>().0.iter().copied().take_while(|p| *p != [0, 0]).collect();
    Ok(json!({"format": "vf4evo_cmtr", "entries": entries, "menu_order": menu, "motion_pairs": pairs}))
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    #[test]
    fn records_and_steps() {
        let mut d = vec![0u8; 0x80];
        let w = |d: &mut Vec<u8>, o: usize, v: u32| d[o..o + 4].copy_from_slice(&v.to_le_bytes());
        w(&mut d, 0, 0x14);
        w(&mut d, 4, 0x44);
        w(&mut d, 8, 0x48);
        d[0xc..0x14].copy_from_slice(b"WN_A_P\0\0");
        for (o, v) in [(0x14, 0x20), (0x18, 0x50), (0x1c, 0xc)] {
            w(&mut d, o, v);
        }
        d[0x44] = 0x20;
        for (o, v) in [(0x48, 0x4b6), (0x50, 2), (0x54, 3), (0x58, 0), (0x5c, 3)] {
            w(&mut d, o, v);
        }
        let v = super::parse(&d).unwrap_or_default();
        assert_eq!(v["entries"][0]["name_key"], "WN_A_P");
        assert_eq!(v["entries"][0]["steps"].as_array().map(Vec::len), Some(2));
        assert_eq!(v["menu_order"], serde_json::json!([0x20]));
        assert_eq!(v["motion_pairs"], serde_json::json!([[0x4b6, 0]]));
    }
}
