//! Minimal self-contained GLB writer (glTF 2.0, binary, embedded PNG textures)
//! plus conversion of parsed VF4 models into skinned glTF scenes.

use crate::model::{Joint, Model};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::HashMap;

const FLOAT: u32 = 5126;
const U16: u32 = 5123;
const U32: u32 = 5125;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;

#[derive(Default)]
pub struct Builder {
    pub bin: Vec<u8>,
    pub views: Vec<Value>,
    pub accessors: Vec<Value>,
    pub images: Vec<Value>,
    pub textures: Vec<Value>,
    pub materials: Vec<Value>,
    pub meshes: Vec<Value>,
    pub nodes: Vec<Value>,
    pub skins: Vec<Value>,
    pub animations: Vec<Value>,
}

impl Builder {
    fn view(&mut self, data: &[u8], target: Option<u32>) -> usize {
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        let off = self.bin.len();
        self.bin.extend_from_slice(data);
        let mut v = json!({"buffer":0,"byteOffset":off,"byteLength":data.len()});
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        self.views.push(v);
        self.views.len() - 1
    }

    fn accessor(&mut self, data: &[u8], ctype: u32, count: usize, ty: &str, target: Option<u32>, minmax: Option<(Vec<f32>, Vec<f32>)>) -> usize {
        let v = self.view(data, target);
        let mut a = json!({"bufferView":v,"componentType":ctype,"count":count,"type":ty});
        if let Some((mn, mx)) = minmax {
            a["min"] = json!(mn);
            a["max"] = json!(mx);
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }

    pub fn f32s(&mut self, vals: &[f32], ty: &str, n: usize, target: Option<u32>, with_bounds: bool) -> usize {
        let comps = vals.len() / n.max(1);
        let mm = if with_bounds && n > 0 {
            let mut mn = vec![f32::MAX; comps];
            let mut mx = vec![f32::MIN; comps];
            for c in vals.chunks_exact(comps) {
                for k in 0..comps {
                    mn[k] = mn[k].min(c[k]);
                    mx[k] = mx[k].max(c[k]);
                }
            }
            Some((mn, mx))
        } else {
            None
        };
        let bytes: Vec<u8> = vals.iter().flat_map(|f| f.to_le_bytes()).collect();
        self.accessor(&bytes, FLOAT, n, ty, target, mm)
    }

    /// Another texture object for an existing texture's image, with sampler `sampler`.
    pub fn texture_variant(&mut self, tex: usize, sampler: usize) -> usize {
        let src = self.textures[tex]["source"].clone();
        self.textures.push(json!({"source": src, "sampler": sampler}));
        self.textures.len() - 1
    }

    pub fn image_png(&mut self, png: &[u8], name: &str) -> usize {
        let v = self.view(png, None);
        self.images.push(json!({"bufferView":v,"mimeType":"image/png","name":name}));
        self.textures.push(json!({"source":self.images.len()-1,"sampler":0}));
        self.textures.len() - 1
    }

    pub fn glb(self, scene_nodes: Vec<usize>, extras: Value) -> Result<Vec<u8>> {
        let mut root = json!({
            "asset": {"version":"2.0","generator":"vf4conv"},
            "scene": 0,
            "scenes": [{"nodes": scene_nodes, "extras": extras}],
            "buffers": [{"byteLength": self.bin.len()}],
            "bufferViews": self.views,
            "accessors": self.accessors,
            "nodes": self.nodes,
        });
        if !self.meshes.is_empty() {
            root["meshes"] = json!(self.meshes);
        }
        if !self.animations.is_empty() {
            root["animations"] = json!(self.animations);
        }
        if !self.materials.is_empty() {
            root["materials"] = json!(self.materials);
        }
        if !self.images.is_empty() {
            root["images"] = json!(self.images);
            root["textures"] = json!(self.textures);
            // sampler index = clamp_s | clamp_t << 1 (GS CLAMP_1 modes), 10497 repeat / 33071 clamp-to-edge
            let w = |c: bool| if c { 33071 } else { 10497 };
            root["samplers"] = json!((0..4).map(|i| json!({"magFilter":9729,"minFilter":9987,"wrapS":w(i & 1 != 0),"wrapT":w(i & 2 != 0)})).collect::<Vec<_>>());
        }
        if !self.skins.is_empty() {
            root["skins"] = json!(self.skins);
        }
        let mut js = serde_json::to_vec(&root)?;
        while js.len() % 4 != 0 {
            js.push(b' ');
        }
        let mut bin = self.bin;
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let total = 12 + 8 + js.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(js.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&js);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        Ok(out)
    }
}

// ---------- 4x4 matrix helpers (column-major, glTF convention) ----------

pub type M4 = [f32; 16];

pub fn mul(a: &M4, b: &M4) -> M4 {
    let mut r = [0f32; 16];
    for c in 0..4 {
        for rr in 0..4 {
            r[c * 4 + rr] = (0..4).map(|k| a[k * 4 + rr] * b[c * 4 + k]).sum();
        }
    }
    r
}

pub fn invert(m: &M4) -> Option<M4> {
    let mut a = [[0f64; 8]; 4];
    for r in 0..4 {
        for c in 0..4 {
            a[r][c] = m[c * 4 + r] as f64;
        }
        a[r][4 + r] = 1.0;
    }
    for col in 0..4 {
        let piv = (col..4).max_by(|&x, &y| a[x][col].abs().partial_cmp(&a[y][col].abs()).unwrap())?;
        if a[piv][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, piv);
        let d = a[col][col];
        for k in 0..8 {
            a[col][k] /= d;
        }
        for r in 0..4 {
            if r != col {
                let f = a[r][col];
                for k in 0..8 {
                    a[r][k] -= f * a[col][k];
                }
            }
        }
    }
    let mut out = [0f32; 16];
    for r in 0..4 {
        for c in 0..4 {
            out[c * 4 + r] = a[r][4 + c] as f32;
        }
    }
    Some(out)
}

/// Decompose into (translation, rotation quaternion xyzw, scale).
pub fn decompose(m: &M4) -> ([f32; 3], [f32; 4], [f32; 3]) {
    let t = [m[12], m[13], m[14]];
    let col = |c: usize| [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]];
    let len = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-8);
    let (c0, c1, c2) = (col(0), col(1), col(2));
    let s = [len(c0), len(c1), len(c2)];
    let r = [
        [c0[0] / s[0], c1[0] / s[1], c2[0] / s[2]],
        [c0[1] / s[0], c1[1] / s[1], c2[1] / s[2]],
        [c0[2] / s[0], c1[2] / s[1], c2[2] / s[2]],
    ];
    let tr = r[0][0] + r[1][1] + r[2][2];
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [(r[2][1] - r[1][2]) / s, (r[0][2] - r[2][0]) / s, (r[1][0] - r[0][1]) / s, 0.25 * s]
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        [0.25 * s, (r[0][1] + r[1][0]) / s, (r[0][2] + r[2][0]) / s, (r[2][1] - r[1][2]) / s]
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        [(r[0][1] + r[1][0]) / s, 0.25 * s, (r[1][2] + r[2][1]) / s, (r[0][2] - r[2][0]) / s]
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        [(r[0][2] + r[2][0]) / s, (r[1][2] + r[2][1]) / s, 0.25 * s, (r[1][0] - r[0][1]) / s]
    };
    let n = (q.iter().map(|x| x * x).sum::<f32>()).sqrt().max(1e-8);
    (t, [q[0] / n, q[1] / n, q[2] / n, q[3] / n], s)
}

/// Parent for core VF4 body bones (AM2 naming: kosi=waist, mune=chest, kubi=neck,
/// waki=clavicle, kata=shoulder, ude=elbow, te=hand, momo=thigh, sune=shin, asi=foot).
fn core_parent(name: &str) -> Option<&'static str> {
    let side = |n: &str| if n.ends_with("_l") { "l" } else { "r" };
    let n = name;
    let s = side(n);
    let p: &str = match n {
        "k_kosi" => return None,
        "k_hara_1" => "k_kosi",
        "k_mune" => "k_hara_1",
        "j_kubi" => "k_mune",
        _ if n.starts_with("k_waki_") => "k_mune",
        _ if n.starts_with("j_kata_") => if s == "l" { "k_waki_l" } else { "k_waki_r" },
        _ if n.starts_with("j_ude_") => if s == "l" { "j_kata_l" } else { "j_kata_r" },
        _ if n.starts_with("tekubi_") => if s == "l" { "j_ude_l" } else { "j_ude_r" },
        _ if n.starts_with("k_te_") => if s == "l" { "tekubi_l" } else { "tekubi_r" },
        _ if n.starts_with("j_momo_") => "k_kosi",
        _ if n.starts_with("j_sune_") => if s == "l" { "j_momo_l" } else { "j_momo_r" },
        _ if n.starts_with("k_asi_") => if s == "l" { "j_sune_l" } else { "j_sune_r" },
        _ if n.starts_with("k_toe_") => if s == "l" { "k_asi_l" } else { "k_asi_r" },
        _ if n.starts_with("j_eye_") => "j_kubi",
        _ => return None,
    };
    Some(match p {
        "k_kosi" => "k_kosi",
        "k_hara_1" => "k_hara_1",
        "k_mune" => "k_mune",
        "j_kubi" => "j_kubi",
        "k_waki_l" => "k_waki_l",
        "k_waki_r" => "k_waki_r",
        "j_kata_l" => "j_kata_l",
        "j_kata_r" => "j_kata_r",
        "j_ude_l" => "j_ude_l",
        "j_ude_r" => "j_ude_r",
        "tekubi_l" => "tekubi_l",
        "tekubi_r" => "tekubi_r",
        "j_momo_l" => "j_momo_l",
        "j_momo_r" => "j_momo_r",
        "j_sune_l" => "j_sune_l",
        "j_sune_r" => "j_sune_r",
        "k_asi_l" => "k_asi_l",
        "k_asi_r" => "k_asi_r",
        _ => return None,
    })
}

/// Infer a joint hierarchy: core bones by name, everything else attached to the
/// nearest core bone (by bind-pose position). Returns parent index per joint.
/// Joint hierarchy for a model: name-based inference, then each `j_ex_*` helper bone (hair,
/// cloth and twist bones moved by run-time physics) is re-parented to the body bone it shares the
/// most skin weight with, which says which body part it hangs from. Used for the model, its
/// animations and the rig so all three agree.
pub fn skeleton_parents(model: &Model, worlds: &[M4]) -> Vec<Option<usize>> {
    let mut parents = infer_parents(&model.joints, worlds);
    let is_helper = |n: &str| n.starts_with("j_ex");
    let is_body = |n: &str| (n.starts_with("k_") || n.starts_with("j_") || n.starts_with("STN_") || n.starts_with("tekubi")) && !is_helper(n);
    let nj = model.joints.len();
    let mut co = vec![std::collections::BTreeMap::<usize, f32>::new(); nj];
    for o in &model.objects {
        for set in &o.weight_sets {
            for &(a, wa) in set {
                let a = a as usize;
                if a >= nj || !(wa > 0.0) || !is_helper(&model.joints[a].name) {
                    continue;
                }
                for &(b, wb) in set {
                    let b = b as usize;
                    if b < nj && b != a && wb > 0.0 && is_body(&model.joints[b].name) {
                        *co[a].entry(b).or_default() += wa.min(wb);
                    }
                }
            }
        }
    }
    for (a, m) in co.into_iter().enumerate() {
        if let Some((b, _)) = m.into_iter().max_by(|x, y| x.1.total_cmp(&y.1)) {
            parents[a] = Some(b);
        }
    }
    // joints named after an object (o_*, t_kao_*) carry that object's rigid vertices: hang them
    // from the body joint the object itself is mostly weighted to (the face follows the head)
    for o in &model.objects {
        let Some(a) = model.joints.iter().position(|j| j.name == o.name) else { continue };
        if is_body(&model.joints[a].name) || is_helper(&model.joints[a].name) {
            continue;
        }
        let mut tally = std::collections::BTreeMap::<usize, f32>::new();
        for set in &o.weight_sets {
            for &(b, w) in set {
                let b = b as usize;
                if b < nj && w > 0.0 && is_body(&model.joints[b].name) {
                    *tally.entry(b).or_default() += w;
                }
            }
        }
        if let Some((b, _)) = tally.into_iter().max_by(|x, y| x.1.total_cmp(&y.1)) {
            parents[a] = Some(b);
        }
    }
    parents
}

pub fn infer_parents(joints: &[Joint], worlds: &[M4]) -> Vec<Option<usize>> {
    let idx: HashMap<&str, usize> = joints.iter().enumerate().map(|(i, j)| (j.name.as_str(), i)).collect();
    let mut parents: Vec<Option<usize>> = vec![None; joints.len()];
    let mut is_core = vec![false; joints.len()];
    for (i, j) in joints.iter().enumerate() {
        if j.name == "k_kosi" {
            is_core[i] = true;
        } else if let Some(p) = core_parent(&j.name) {
            // fall back up the chain if an intermediate bone is missing
            let mut pn = p;
            loop {
                if let Some(&pi) = idx.get(pn) {
                    parents[i] = Some(pi);
                    is_core[i] = true;
                    break;
                }
                match core_parent(pn) {
                    Some(q) => pn = q,
                    None => break,
                }
            }
        }
    }
    let core: Vec<usize> = (0..joints.len()).filter(|&i| is_core[i]).collect();
    for i in 0..joints.len() {
        if is_core[i] || core.is_empty() {
            continue;
        }
        let p = [worlds[i][12], worlds[i][13], worlds[i][14]];
        let best = core
            .iter()
            .copied()
            .min_by(|&a, &b| {
                let da: f32 = (0..3).map(|k| (worlds[a][12 + k] - p[k]).powi(2)).sum();
                let db: f32 = (0..3).map(|k| (worlds[b][12 + k] - p[k]).powi(2)).sum();
                da.partial_cmp(&db).unwrap()
            });
        parents[i] = best;
    }
    parents
}

/// A material binding for a texture/material ID: an embedded PNG, or (when `png` is empty)
/// a flat colour taken from the model's material table.
#[derive(Clone)]
pub struct TexRef {
    pub png: Vec<u8>,
    /// texture alpha: 0 opaque, 1 cutout, 2 smooth (see `Image::alpha_kind`)
    pub alpha: u8,
    /// texture size in texels (0 for flat colours)
    pub size: (u32, u32),
    pub color: [f32; 4],
    /// the material's ambient over its diffuse (`texid::Material::ambient_ratio`; 1 where there is no material)
    pub ambient: f32,
    pub mapping_flags: u32,
    pub specular: [f32; 3],
    pub spec_power: f32,
}

/// Convert a parsed model to GLB. `textures` maps texture index -> PNG.
pub fn model_to_glb(model: &Model, name: &str, textures: &HashMap<u32, TexRef>) -> Result<Vec<u8>> {
    let mut b = Builder::default();
    let mut tex_mat: HashMap<(Option<u32>, bool, bool, (bool, bool), bool), usize> = HashMap::new();
    let mut tex_idx: HashMap<u32, usize> = HashMap::new();
    let mut tex_var: HashMap<(u32, usize), usize> = HashMap::new();
    let mut scene = vec![];

    // ---- skeleton
    let skinned = !model.joints.is_empty()
        && model.objects.iter().any(|o| !o.weight_sets.is_empty());
    let mut joint_nodes = vec![];
    let mut skin_idx = None;
    if skinned {
        let worlds: Vec<M4> = model.joints.iter().map(|j| invert(&j.inv_bind).unwrap_or(IDENT)).collect();
        let parents = skeleton_parents(model, &worlds);
        let first = b.nodes.len();
        for (i, j) in model.joints.iter().enumerate() {
            let local = match parents[i] {
                Some(p) => mul(&invert(&worlds[p]).unwrap_or(IDENT), &worlds[i]),
                None => worlds[i],
            };
            let (t, r, s) = decompose(&local);
            b.nodes.push(json!({"name": j.name, "translation": t, "rotation": r, "scale": s}));
            joint_nodes.push(first + i);
        }
        let mut roots = vec![];
        for i in 0..model.joints.len() {
            match parents[i] {
                Some(p) => {
                    let n = &mut b.nodes[first + p];
                    if n.get("children").is_none() {
                        n["children"] = json!([]);
                    }
                    n["children"].as_array_mut().unwrap().push(json!(first + i));
                }
                None => roots.push(first + i),
            }
        }
        let ibm: Vec<f32> = model.joints.iter().flat_map(|j| j.inv_bind).collect();
        let acc = b.f32s(&ibm, "MAT4", model.joints.len(), None, false);
        b.skins.push(json!({"inverseBindMatrices": acc, "joints": joint_nodes, "name": format!("{name}_skeleton")}));
        skin_idx = Some(0);
        let root = b.nodes.len();
        b.nodes.push(json!({"name": "skeleton", "children": roots}));
        scene.push(root);
    }

    // ---- meshes (model objects, then joint attachments when there is a skeleton)
    let mut work: Vec<(&crate::model::Object, Option<usize>)> = model.objects.iter().map(|o| (o, None)).collect();
    if skin_idx.is_some() {
        for (ai, a) in model.attachments.iter().enumerate() {
            work.extend(a.objects.iter().map(|o| (o, Some(ai))));
        }
    }
    let mut attach_nodes: Vec<Vec<usize>> = vec![vec![]; model.attachments.len()];
    for (obj, attached) in work {
        if obj.prims.is_empty() {
            continue;
        }
        let n = obj.verts.len();
        let pos: Vec<f32> = obj.verts.iter().flat_map(|v| v.pos).collect();
        let pos_acc = b.f32s(&pos, "VEC3", n, Some(ARRAY_BUFFER), true);
        let mut attrs = json!({"POSITION": pos_acc});
        if obj.verts.iter().any(|v| v.nrm.is_some()) {
            let nrm: Vec<f32> = obj
                .verts
                .iter()
                .flat_map(|v| {
                    let mut q = v.nrm.unwrap_or([0.0, 1.0, 0.0]);
                    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
                    if l > 1e-6 && l.is_finite() { q = [q[0] / l, q[1] / l, q[2] / l] } else { q = [0.0, 1.0, 0.0] }
                    q
                })
                .collect();
            attrs["NORMAL"] = json!(b.f32s(&nrm, "VEC3", n, Some(ARRAY_BUFFER), false));
        }
        if obj.verts.iter().any(|v| v.uv.is_some()) {
            let uv: Vec<f32> = obj.verts.iter().flat_map(|v| v.uv.unwrap_or([0.0, 0.0])).map(|f| if f.is_finite() { f } else { 0.0 }).collect();
            attrs["TEXCOORD_0"] = json!(b.f32s(&uv, "VEC2", n, Some(ARRAY_BUFFER), false));
        }
        if obj.verts.iter().any(|v| v.col.is_some()) {
            let col: Vec<f32> = obj
                .verts
                .iter()
                .flat_map(|v| {
                    let c = v.col.unwrap_or([0x80, 0x80, 0x80, 0x80]);
                    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, (c[3] as f32 / 128.0).min(1.0)]
                })
                .collect();
            attrs["COLOR_0"] = json!(b.f32s(&col, "VEC4", n, Some(ARRAY_BUFFER), false));
        }
        // rigid objects named after a joint (a fighter's hands, shoes) ride on that joint
        let own_joint = model.joints.iter().any(|j| j.name == obj.name);
        let obj_skinned = attached.is_none() && skin_idx.is_some() && (!obj.weight_sets.is_empty() || own_joint);
        if obj_skinned {
            let mut js: Vec<u8> = Vec::with_capacity(n * 8);
            let mut ws: Vec<f32> = Vec::with_capacity(n * 4);
            let nj = model.joints.len() as u32;
            // vertices without a weight tag are rigid: they follow the joint named after their object
            // (MTX1 holds one per object), else the joint the object's weight sets use most
            let rigid = model.joints.iter().position(|j| j.name == obj.name).map(|i| i as u32).unwrap_or_else(|| {
                let mut tally = std::collections::BTreeMap::<u32, f32>::new();
                for set in &obj.weight_sets {
                    for (b, w) in set {
                        if *b < nj && w.is_finite() && *w > 0.0 {
                            *tally.entry(*b).or_default() += *w;
                        }
                    }
                }
                tally.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0).unwrap_or(0)
            });
            for v in &obj.verts {
                let set = v.wset.and_then(|i| obj.weight_sets.get(i as usize)).copied().unwrap_or([(rigid, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]);
                let mut wsum = 0.0;
                let mut row = [(0u16, 0f32); 4];
                for (k, (bone, w)) in set.iter().enumerate() {
                    let (bone, w) = if *bone < nj && w.is_finite() && *w > 0.0 { (*bone, *w) } else { (0, 0.0) };
                    row[k] = (bone as u16, w);
                    wsum += w;
                }
                if wsum <= 0.0 {
                    row = [(row[0].0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)];
                    wsum = 1.0;
                }
                for (bone, w) in row {
                    js.extend_from_slice(&bone.to_le_bytes());
                    ws.push(w / wsum);
                }
            }
            let ja = b.accessor(&js, U16, n, "VEC4", Some(ARRAY_BUFFER), None);
            attrs["JOINTS_0"] = json!(ja);
            attrs["WEIGHTS_0"] = json!(b.f32s(&ws, "VEC4", n, Some(ARRAY_BUFFER), false));
        }
        let mut prims = vec![];
        for p in &obj.prims {
            let idx: Vec<u8> = p.tris.iter().flatten().flat_map(|i| i.to_le_bytes()).collect();
            let ia = b.accessor(&idx, U32, p.tris.len() * 3, "SCALAR", Some(ELEMENT_ARRAY_BUFFER), None);
            let key = p.texture.filter(|t| textures.contains_key(t));
            // GS REGION_CLAMP: clamp UVs into the texel box the game samples (keeps texture borders out)
            let mut pattrs = attrs.clone();
            if let (Some(t), true) = (key, p.region.iter().any(|r| r.is_some())) {
                let (w, h) = textures[&t].size;
                if w > 0 && h > 0 && obj.verts.iter().any(|v| v.uv.is_some()) {
                    let cl = |x: f32, size: u32, r: Option<(u16, u16)>| match r {
                        Some((lo, hi)) if lo <= hi => (x * size as f32).clamp(lo as f32 + 0.5, hi as f32 + 0.5) / size as f32,
                        _ => x,
                    };
                    let uv: Vec<f32> = obj
                        .verts
                        .iter()
                        .flat_map(|v| {
                            let [u, vv] = v.uv.unwrap_or([0.0, 0.0]).map(|f| if f.is_finite() { f } else { 0.0 });
                            [cl(u, w, p.region[0]), cl(vv, h, p.region[1])]
                        })
                        .collect();
                    pattrs["TEXCOORD_0"] = json!(b.f32s(&uv, "VEC2", n, Some(ARRAY_BUFFER), false));
                }
            }
            let add = model.scenery && p.additive;
            // Vertex-coloured scenery uses El3D's normal-light path, which
            // ignores material. Without COLOR_0 its ambient/diffuse apply.
            let material_lit = !model.scenery || attrs.get("COLOR_0").is_none();
            let mat = match tex_mat.get(&(key, p.blend, add, p.clamp, material_lit)) {
                Some(&m) => m,
                None => {
                    let mut mj = json!({"name": match key { Some(t) => format!("tex_{t}"), None => "untextured".into() },
                        "doubleSided": true,
                        "pbrMetallicRoughness": {"metallicFactor": 0.0, "roughnessFactor": 0.85}});
                    if let Some(t) = key.filter(|t| textures[t].png.is_empty()) {
                        mj["name"] = json!(format!("flat_{t}"));
                        if material_lit {
                            mj["pbrMetallicRoughness"]["baseColorFactor"] = json!(textures[&t].color);
                        }
                        if material_lit && textures[&t].ambient != 1.0 {
                            mj["extras"] = json!({"ambient": textures[&t].ambient});
                        }
                        if material_lit && textures[&t].color[3] < 1.0 {
                            mj["alphaMode"] = json!("BLEND");
                            mj["pbrMetallicRoughness"]["metallicFactor"] = json!(0.2);
                            mj["pbrMetallicRoughness"]["roughnessFactor"] = json!(0.25);
                        }
                    } else if let Some(t) = key {
                        let tr = &textures[&t];
                        let base = *tex_idx.entry(t).or_insert_with(|| b.image_png(&tr.png, &format!("tex_{t}")));
                        let sampler = p.clamp.0 as usize | (p.clamp.1 as usize) << 1;
                        let ti = if sampler == 0 { base } else { *tex_var.entry((t, sampler)).or_insert_with(|| b.texture_variant(base, sampler)) };
                        mj["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index": ti});
                        if material_lit && tr.color != [1.0; 4] {
                            mj["pbrMetallicRoughness"]["baseColorFactor"] = json!(tr.color);
                        }
                        if material_lit && tr.ambient != 1.0 {
                            mj["extras"] = json!({"ambient": tr.ambient});
                        }
                        // smooth alpha is transparency only when the game blends with it (hair, glass);
                        // otherwise it is a gloss factor for an additive pass and the surface is opaque
                        match (tr.alpha, p.blend) {
                            (2, true) => mj["alphaMode"] = json!("BLEND"),
                            (1, _) => {
                                mj["alphaMode"] = json!("MASK");
                                mj["alphaCutoff"] = json!(0.5);
                            }
                            _ => {}
                        }
                        if p.blend {
                            mj["name"] = json!(format!("tex_{t}_blend"));
                        }
                        // additive light (halos, reflections): BLEND for generic viewers; the
                        // gallery switches `_add` materials to additive blending
                        if add {
                            mj["alphaMode"] = json!("BLEND");
                            mj["name"] = json!(format!("tex_{t}_add"));
                        }
                    } else {
                        mj["pbrMetallicRoughness"]["baseColorFactor"] = json!([0.75, 0.75, 0.75, 1.0]);
                    }
                    if let Some(t) = key.filter(|t| textures[t].mapping_flags != 0) {
                        mj["extras"]["mapping_flags"] = json!(textures[&t].mapping_flags);
                    }
                    if let Some(t) = key.filter(|t| material_lit && textures[t].specular.iter().any(|v| *v > 0.0)) {
                        mj["extras"]["specular"] = json!(textures[&t].specular);
                        mj["extras"]["spec_power"] = json!(textures[&t].spec_power);
                    }
                    b.materials.push(mj);
                    tex_mat.insert((key, p.blend, add, p.clamp, material_lit), b.materials.len() - 1);
                    b.materials.len() - 1
                }
            };
            prims.push(json!({"attributes": pattrs, "indices": ia, "material": mat, "mode": 4}));
        }
        b.meshes.push(json!({"name": obj.name, "primitives": prims}));
        let mut node = json!({"name": obj.name, "mesh": b.meshes.len() - 1});
        if let (true, Some(g)) = (model.scenery, obj.group) {
            node["extras"] = json!({"group": g, "flags": obj.flags});
        } else if obj.flags != 0 {
            node["extras"] = json!({"flags": obj.flags});
        }
        if obj.verts.iter().any(|v| v.col.is_some()) {
            // glTF restricts COLOR_0 to [0,1]. Retain PS2 overbright RGB
            // losslessly and let native readers restore its 128-neutral scale.
            if node.get("extras").is_none() { node["extras"] = json!({}); }
            node["extras"]["color_scale"] = json!(255.0 / 128.0);
        }
        if obj_skinned {
            node["skin"] = json!(skin_idx.unwrap());
        }
        b.nodes.push(node);
        match attached {
            Some(ai) => attach_nodes[ai].push(b.nodes.len() - 1),
            None => scene.push(b.nodes.len() - 1),
        }
    }
    // attachment groups become children of their joint nodes
    for (ai, a) in model.attachments.iter().enumerate() {
        let Some(ji) = model.joints.iter().position(|j| j.name == a.joint) else { continue };
        if attach_nodes[ai].is_empty() || joint_nodes.is_empty() {
            continue;
        }
        let s = if a.visible { 1.0 } else { 0.0 };
        b.nodes.push(json!({"name": a.group, "scale": [s, s, s], "children": attach_nodes[ai]}));
        let gi = b.nodes.len() - 1;
        let jn = &mut b.nodes[joint_nodes[ji]];
        if jn.get("children").is_none() {
            jn["children"] = json!([]);
        }
        jn["children"].as_array_mut().unwrap().push(json!(gi));
    }
    let extras = json!({"source": name, "objects": model.objects.len(), "joints": model.joints.len()});
    b.glb(scene, extras)
}

pub const IDENT: M4 = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

/// One baked clip: name, sample rate and, per frame, local (translation, rotation xyzw) per joint.
#[derive(Clone)]
pub struct Clip {
    pub name: String,
    pub fps: f32,
    pub frames: Vec<Vec<([f32; 3], [f32; 4])>>,
    /// per frame, hand shape index (0 fist .. 7 open) for the left and right hand
    pub hands: Vec<[u8; 2]>,
}

/// Attachment group names for hand shapes: `hand_l_3`, `hand_r_0`.
pub fn hand_group(side: usize, shape: usize) -> String {
    format!("hand_{}_{shape}", if side == 0 { "l" } else { "r" })
}

/// Animation-only GLB: the model's joint hierarchy (same node names and parents as
/// `model_to_glb`, so clips can be bound to the model by name) plus one animation per clip.
/// Tracks equal to the bind pose for the whole clip are omitted.
pub fn animation_glb(model: &Model, clips: &[Clip]) -> Result<Vec<u8>> {
    let mut b = Builder::default();
    let worlds: Vec<M4> = model.joints.iter().map(|j| invert(&j.inv_bind).unwrap_or(IDENT)).collect();
    let parents = skeleton_parents(model, &worlds);
    let mut bind = vec![];
    for (i, j) in model.joints.iter().enumerate() {
        let local = match parents[i] {
            Some(p) => mul(&invert(&worlds[p]).unwrap_or(IDENT), &worlds[i]),
            None => worlds[i],
        };
        let (t, r, s) = decompose(&local);
        bind.push((t, r));
        b.nodes.push(json!({"name": j.name, "translation": t, "rotation": r, "scale": s}));
    }
    let mut roots = vec![];
    for i in 0..model.joints.len() {
        match parents[i] {
            Some(p) => {
                let n = &mut b.nodes[p];
                if n.get("children").is_none() {
                    n["children"] = json!([]);
                }
                n["children"].as_array_mut().unwrap().push(json!(i));
            }
            None => roots.push(i),
        }
    }
    // hand-shape groups (same names as in the model) so clips can switch them by scale
    let mut groups: Vec<(usize, usize, usize)> = vec![]; // (node, side, shape)
    for a in &model.attachments {
        let Some(ji) = model.joints.iter().position(|j| j.name == a.joint) else { continue };
        let Some((side, shape)) = (0..2).flat_map(|sd| (0..8).map(move |k| (sd, k))).find(|&(sd, k)| hand_group(sd, k) == a.group) else { continue };
        let s = if a.visible { 1.0 } else { 0.0 };
        b.nodes.push(json!({"name": a.group, "scale": [s, s, s]}));
        let gi = b.nodes.len() - 1;
        let jn = &mut b.nodes[ji];
        if jn.get("children").is_none() {
            jn["children"] = json!([]);
        }
        jn["children"].as_array_mut().unwrap().push(json!(gi));
        groups.push((gi, side, shape));
    }
    let root = b.nodes.len();
    b.nodes.push(json!({"name": "skeleton", "children": roots}));
    let near = |a: &[f32], c: &[f32], eps: f32| a.iter().zip(c).all(|(x, y)| (x - y).abs() <= eps);
    for clip in clips {
        let n = clip.frames.len();
        if n == 0 {
            continue;
        }
        let times: Vec<f32> = (0..n).map(|i| i as f32 / clip.fps).collect();
        let tacc = b.f32s(&times, "SCALAR", n, None, true);
        let (mut samplers, mut channels) = (vec![], vec![]);
        for (ji, (bt, br)) in bind.iter().enumerate() {
            let tr: Vec<[f32; 3]> = clip.frames.iter().map(|f| f[ji].0).collect();
            let mut rot: Vec<[f32; 4]> = clip.frames.iter().map(|f| f[ji].1).collect();
            for i in 1..rot.len() {
                let dot: f32 = (0..4).map(|k| rot[i - 1][k] * rot[i][k]).sum();
                if dot < 0.0 {
                    rot[i] = rot[i].map(|x| -x);
                }
            }
            if !tr.iter().all(|t| near(t, bt, 1e-4)) {
                let flat: Vec<f32> = tr.iter().flatten().copied().collect();
                let a = b.f32s(&flat, "VEC3", n, None, false);
                samplers.push(json!({"input": tacc, "output": a, "interpolation": "LINEAR"}));
                channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": ji, "path": "translation"}}));
            }
            let same_rot = rot.iter().all(|r| near(r, br, 1e-4) || near(&r.map(|x| -x), br, 1e-4));
            if !same_rot {
                let flat: Vec<f32> = rot.iter().flatten().copied().collect();
                let a = b.f32s(&flat, "VEC4", n, None, false);
                samplers.push(json!({"input": tacc, "output": a, "interpolation": "LINEAR"}));
                channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": ji, "path": "rotation"}}));
            }
        }
        // hand shapes: one STEP scale track per group, keys only where visibility changes
        if clip.hands.len() == n {
            for &(gi, side, shape) in &groups {
                let mut times = vec![];
                let mut vals: Vec<f32> = vec![];
                let mut last = None;
                for (f, h) in clip.hands.iter().enumerate() {
                    let on = h[side] as usize == shape;
                    if last != Some(on) {
                        times.push(f as f32 / clip.fps);
                        vals.extend(if on { [1.0f32; 3] } else { [0.0; 3] });
                        last = Some(on);
                    }
                }
                let ta = b.f32s(&times, "SCALAR", times.len(), None, true);
                let va = b.f32s(&vals, "VEC3", times.len(), None, false);
                samplers.push(json!({"input": ta, "output": va, "interpolation": "STEP"}));
                channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": gi, "path": "scale"}}));
            }
        }
        if channels.is_empty() {
            continue;
        }
        b.animations.push(json!({"name": clip.name, "samplers": samplers, "channels": channels}));
    }
    b.glb(vec![root], json!({}))
}
