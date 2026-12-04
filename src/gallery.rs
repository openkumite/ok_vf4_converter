//! Offline HTML5 gallery: static files are embedded in the binary and written
//! next to manifest.json; `serve` runs a small local HTTP server with Range support.

use anyhow::{Context, Result};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

const STATIC: &[(&str, &[u8])] = &[
    ("index.html", include_bytes!("../gallery/index.html")),
    ("app.js", include_bytes!("../gallery/app.js")),
    ("menu_demo.js", include_bytes!("../gallery/menu_demo.js")),
    ("fight.js", include_bytes!("../gallery/fight.js")),
    ("fight_rules.js", include_bytes!("../gallery/fight_rules.js")),
    ("fight_input.js", include_bytes!("../gallery/fight_input.js")),
    ("cpu_ai.js", include_bytes!("../gallery/cpu_ai.js")),
    ("ctrl_vm.js", include_bytes!("../gallery/ctrl_vm.js")),
    ("fight_collision.js", include_bytes!("../gallery/fight_collision.js")),
    ("style.css", include_bytes!("../gallery/style.css")),
    ("vendor/three.module.min.js", include_bytes!("../gallery/vendor/three.module.min.js")),
    ("vendor/GLTFLoader.js", include_bytes!("../gallery/vendor/GLTFLoader.js")),
    ("vendor/OrbitControls.js", include_bytes!("../gallery/vendor/OrbitControls.js")),
    ("vendor/Reflector.js", include_bytes!("../gallery/vendor/Reflector.js")),
    ("vendor/BufferGeometryUtils.js", include_bytes!("../gallery/vendor/BufferGeometryUtils.js")),
];

pub fn write_static(out: &Path) -> Result<()> {
    for (p, d) in STATIC {
        ok_vf4_converter::util::write_file(&out.join(p), d)?;
    }
    Ok(())
}

fn mime(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "glb" => "model/gltf-binary",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "m1v" => "video/mpeg",
        _ => "application/octet-stream",
    }
}

fn header(k: &str, v: &str) -> tiny_http::Header {
    tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

/// Map a URL path to a file under root, rejecting traversal.
fn resolve(root: &Path, url: &str) -> Option<PathBuf> {
    let path = url.split(['?', '#']).next().unwrap_or("/");
    let decoded = percent_decode(path);
    let mut p = root.to_path_buf();
    for c in Path::new(decoded.trim_start_matches('/')).components() {
        match c {
            Component::Normal(s) => p.push(s),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if p.is_dir() {
        p.push("index.html");
    }
    Some(p)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn serve(dir: &Path, port: u16) -> Result<()> {
    let root = dir.canonicalize().with_context(|| format!("{} not found; run `convert` first", dir.display()))?;
    if !root.join("manifest.json").exists() {
        eprintln!("warning: {} has no manifest.json", root.display());
    }
    let server = tiny_http::Server::http(("127.0.0.1", port)).map_err(|e| anyhow::anyhow!("bind: {e}"))?;
    eprintln!("Gallery: http://127.0.0.1:{port}/   (Ctrl+C to stop)");
    for req in server.incoming_requests() {
        let url = req.url().to_string();
        let Some(path) = resolve(&root, &url) else {
            let _ = req.respond(tiny_http::Response::empty(400));
            continue;
        };
        let Ok(mut f) = std::fs::File::open(&path) else {
            let _ = req.respond(tiny_http::Response::from_string("not found").with_status_code(404));
            continue;
        };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let range = req
            .headers()
            .iter()
            .find(|h| h.field.equiv("Range"))
            .and_then(|h| parse_range(h.value.as_str(), len));
        let ct = header("Content-Type", mime(&path));
        let ar = header("Accept-Ranges", "bytes");
        let cc = header("Cache-Control", "no-cache");
        let res = match range {
            Some((a, b)) => {
                let n = b - a + 1;
                let _ = f.seek(SeekFrom::Start(a));
                let rd = f.take(n);
                let resp = tiny_http::Response::new(
                    tiny_http::StatusCode(206),
                    vec![ct, ar, cc, header("Content-Range", &format!("bytes {a}-{b}/{len}"))],
                    rd,
                    Some(n as usize),
                    None,
                );
                req.respond(resp)
            }
            None => {
                let resp = tiny_http::Response::new(tiny_http::StatusCode(200), vec![ct, ar, cc], f, Some(len as usize), None);
                req.respond(resp)
            }
        };
        if let Err(e) = res {
            if e.kind() != std::io::ErrorKind::BrokenPipe {
                eprintln!("  {url}: {e}");
            }
        }
    }
    Ok(())
}

fn parse_range(v: &str, len: u64) -> Option<(u64, u64)> {
    let r = v.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = r.split_once('-')?;
    if len == 0 {
        return None;
    }
    let (start, end) = if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        (len.saturating_sub(n), len - 1)
    } else {
        let s: u64 = a.parse().ok()?;
        let e = if b.is_empty() { len - 1 } else { b.parse::<u64>().ok()?.min(len - 1) };
        (s, e)
    };
    (start <= end && start < len).then_some((start, end))
}
