//! Evolution Island's initial sand surface, reconstructed from
//! init_sand_grd_data (0x284660), calc_normal (0x284410), ps2MakeSandGrd
//! (0x281e40). Footstep deformation is a separate runtime effect.
use crate::{
    assemble::Banks,
    disc::Game,
    gltf::TexRef,
    model::{Object, Prim, Vertex},
};
use anyhow::{Context, Result, bail};

const WIDTH: usize = 76;

// This table layout belongs to SLUS-20616, whose load segment starts at
// file 0x80 / virtual 0x100000. Only data is read from the executable.
fn word(elf: &[u8], address: usize) -> Result<u32> {
    let at = address.checked_sub(0xfff80).context("sand table address")?;
    Ok(u32::from_le_bytes(elf.get(at..at + 4).context("truncated sand table")?.try_into()?))
}

fn scalar(elf: &[u8], address: usize) -> Result<f32> {
    let value = f32::from_bits(word(elf, address)?);
    if !value.is_finite() {
        bail!("nonfinite sand parameter");
    }
    Ok(value)
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length > 0.0 { v.map(|x| x / length) } else { [0.0, 1.0, 0.0] }
}

fn zip3(a: [f32; 3], b: [f32; 3], op: impl Fn(f32, f32) -> f32) -> [f32; 3] {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    [op(ax, bx), op(ay, by), op(az, bz)]
}

pub fn initial_surface(elf: &[u8]) -> Result<Object> {
    if !elf.starts_with(b"\x7fELF") {
        bail!("sand parameters need the Evolution executable");
    }
    let wave = (0..128).map(|i| scalar(elf, 0x4504a0 + i * 4)).collect::<Result<Vec<_>>>()?;
    let base = scalar(elf, 0x450490)?;
    let step = f32::from_bits(0x3e114c1c);
    let mut verts = Vec::with_capacity(WIDTH * WIDTH);
    let mut z = -5.25_f32;
    for row in 0..WIDTH {
        let mut x = -5.25_f32;
        for col in 0..WIDTH {
            let radius = (x * x + z * z).sqrt();
            let index = ((if radius > 0.0 { 127.0 * x / radius } else { 0.0 }) as i32 & 127) as usize;
            let ripple = *wave.get(index).context("sand ripple index")?;
            let height = base + 0.15 * ((5.2 + 0.5 * ripple - radius) * 0.1).clamp(0.0, 1.0);
            verts.push(Vertex {
                pos: [x, height, z],
                uv: Some([
                    (col as f32 + 0.5 * ((row + 1) & 1) as f32) * scalar(elf, 0x4503b0)?,
                    row as f32 * scalar(elf, 0x4503b8)?,
                ]),
                // GS blending is disabled for this draw: alpha zero in the
                // source colour buffer does not make the sand transparent.
                col: Some([128; 4]),
                ..Vertex::default()
            });
            x += step;
        }
        z += step;
    }
    let mut terminated = false;
    for entry in 0..4096 {
        let at = 0x552110 + entry * 8;
        let index = word(elf, at)?;
        if index == u32::MAX {
            terminated = true;
            break;
        }
        let scale = f32::from_bits(0x3f37ec1e);
        let x = ((index % 104) as f32 * scale) as usize;
        let z = ((index / 104) as f32 * scale) as usize;
        let target = z.checked_mul(WIDTH).and_then(|v| v.checked_add(x)).context("sand correction overflow")?;
        let vertex = verts.get_mut(target).context("sand correction outside grid")?;
        vertex.pos[1] -= scalar(elf, 0x450488)? * scalar(elf, at + 4)?;
    }
    if !terminated {
        bail!("unterminated sand corrections");
    }
    let light = normalize([scalar(elf, 0x4503c8)?, scalar(elf, 0x4503cc)?, scalar(elf, 0x4503d0)?]);
    let material = word(elf, 0x4503c0)?.to_le_bytes();
    let diffuse = [scalar(elf, 0x4503d8)?, scalar(elf, 0x4503dc)?, scalar(elf, 0x4503e0)?];
    for index in 0..verts.len() {
        let (row, col) = (index / WIDTH, index % WIDTH);
        if col == 0 || col == WIDTH - 1 {
            continue;
        }
        // The original calculates edge-row colours too, but reads outside its
        // grid there. Keep the exported border well-defined.
        if row == 0 || row == WIDTH - 1 {
            continue;
        }
        let mut points = [[0.0; 3]; 3];
        for (pair, point) in points.iter_mut().enumerate() {
            let address = 0x552df0 + (row & 1) * 24 + pair * 8;
            let a = index as i64 + i64::from(word(elf, address)? as i32);
            let b = index as i64 + i64::from(word(elf, address + 4)? as i32);
            let a = verts.get(usize::try_from(a)?).context("sand normal neighbor")?.pos;
            let b = verts.get(usize::try_from(b)?).context("sand normal neighbor")?.pos;
            *point = zip3(a, b, |a, b| (a + b) * 0.5);
        }
        let [a, b, c] = points;
        let u = zip3(b, a, |b, a| b - a);
        let v = zip3(c, b, |c, b| c - b);
        let normal = normalize([u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]);
        let brightness = normal.iter().zip(light).map(|(n, l)| n * l).sum::<f32>().max(0.35);
        let [r, g, b, _] = material;
        let color = zip3(diffuse, [r, g, b].map(f32::from), |d, m| brightness * d * m).map(|v| v.min(255.0) as u8);
        let vertex = verts.get_mut(index).context("sand vertex")?;
        vertex.nrm = Some(normal);
        vertex.col = Some([color[0], color[1], color[2], 128]);
    }
    // Two overlapping 38-column strips, 75 uploaded rows. Each row pair
    // alternates its diagonal with the original interleaved index order.
    let mut tris = Vec::new();
    for row in 0..74_u32 {
        for col in 0..74_u32 {
            let a = row * WIDTH as u32 + col;
            let b = a + 1;
            let c = a + WIDTH as u32;
            let d = c + 1;
            tris.extend(if row & 1 == 0 { [[a, c, b], [b, c, d]] } else { [[a, c, d], [a, d, b]] });
        }
    }
    Ok(Object {
        name: "sand_surface".into(),
        verts,
        prims: vec![Prim {
            texture: Some(0),
            blend: false,
            additive: false,
            clamp: (false, false),
            region: [None, None],
            tris,
        }],
        weight_sets: vec![],
        group: None,
        flags: 0,
    })
}

pub fn export(game: &Game, banks: &Banks) -> Result<(Object, TexRef)> {
    let elf = game.files.iter().find(|f| f.path.ends_with("SLUS_206.16")).context("Evolution executable missing")?;
    let path = "VF4FILES/STAGE/EVOEF_UMI.TEX";
    let file = game.files.iter().find(|f| f.path == path).context("sand texture bank missing")?;
    let names = crate::stage_texture::bank_names(&game.read(file)?)?;
    let index = names.iter().position(|n| n == "efumi_tex08").context("sand texture missing")?;
    let texture = banks
        .get(path)
        .and_then(|bank| bank.get(index))
        .and_then(Option::as_ref)
        .context("sand texture not decoded")?
        .clone();
    Ok((initial_surface(&game.read(elf)?)?, texture))
}
