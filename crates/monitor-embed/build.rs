use std::fmt::Write as _;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

fn read_vendor_version(cargo_toml: &Path) -> String {
    let raw = fs::read_to_string(cargo_toml).expect("read vendor/monitor-server/Cargo.toml");
    let mut in_package = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package {
            if let Some(rest) = trimmed.strip_prefix("version") {
                let rest = rest.trim_start();
                if let Some(rest) = rest.strip_prefix('=') {
                    let val = rest.trim().trim_matches('"');
                    if !val.is_empty() {
                        return val.to_string();
                    }
                }
            }
        }
    }
    panic!("missing [package].version in {}", cargo_toml.display());
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    let _ = fs::remove_dir_all(dst);
    fs::create_dir_all(dst).expect("create dst dir");
    let Ok(entries) = fs::read_dir(src) else { return };
    for entry in entries.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            copy_dir_recursive(&from, &to);
        } else {
            let _ = fs::copy(&from, &to);
        }
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let vendor_dir = manifest_dir.join("../../vendor/monitor-server");

    println!("cargo:rerun-if-changed={}", vendor_dir.join("Cargo.toml").display());
    println!("cargo:rerun-if-changed={}", vendor_dir.join("web-theme.pin").display());
    println!("cargo:rerun-if-changed={}", vendor_dir.join("scripts/theme.sh").display());
    println!("cargo:rerun-if-changed={}", vendor_dir.join("src/main.rs").display());
    println!("cargo:rerun-if-changed={}", vendor_dir.join("src/api.rs").display());
    println!("cargo:rerun-if-changed={}", vendor_dir.join("src/db.rs").display());
    println!("cargo:rerun-if-changed={}", vendor_dir.join("web-admin/dist").display());
    println!("cargo:rerun-if-changed={}", vendor_dir.join("install.sh").display());

    let vendor_version = read_vendor_version(&vendor_dir.join("Cargo.toml"));
    let vendor_version_lit = format!("{vendor_version:?}");

    // Fetch pinned upstream theme into vendor/monitor-server/target/theme if missing/stale
    match Command::new("sh")
        .arg("scripts/theme.sh")
        .current_dir(&vendor_dir)
        .status()
    {
        Ok(status) if status.success() => {}
        Ok(status) => panic!("vendor/monitor-server/scripts/theme.sh failed ({status})"),
        Err(e) => panic!("could not run vendor/monitor-server/scripts/theme.sh: {e}"),
    }

    // Mirror target/theme and web-admin/dist into crates/monitor-embed/ so #[derive(RustEmbed)] resolves relative to CARGO_MANIFEST_DIR
    let vendor_theme = vendor_dir.join("target/theme");
    let local_theme = manifest_dir.join("target/theme");
    if vendor_theme.is_dir() {
        copy_dir_recursive(&vendor_theme, &local_theme);
    } else {
        fs::create_dir_all(local_theme.join("dist")).expect("create fallback theme dist");
    }

    let vendor_admin = vendor_dir.join("web-admin/dist");
    let local_admin = manifest_dir.join("web-admin/dist");
    if vendor_admin.is_dir() {
        copy_dir_recursive(&vendor_admin, &local_admin);
    } else {
        fs::create_dir_all(&local_admin).expect("create fallback web-admin dist");
    }

    let release = env::var_os("CARGO_CFG_DEBUG_ASSERTIONS").is_none();
    println!("cargo:rustc-check-cfg=cfg(packed_assets)");
    if release {
        println!("cargo:rustc-cfg=packed_assets");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let mut code = String::new();
    for (table, dist) in [("ADMIN", local_admin.clone()), ("THEME", local_theme.join("dist"))] {
        let mut files = Vec::new();
        if release {
            println!("cargo:rerun-if-changed={}", dist.display());
            list(&dist, "assets", &mut files);
        }
        files.sort();
        let _ = fs::remove_dir_all(out.join(table));
        writeln!(code, "pub static {table}: &[(&str, Body)] = &[").expect("String");
        for name in files {
            let source = dist.join(&name).canonicalize().expect("listed file");
            let body = pack(&source, &out.join(table).join(&name));
            writeln!(code, "    ({name:?}, {body}),").expect("String");
        }
        writeln!(code, "];").expect("String");
    }
    fs::write(out.join("packed.rs"), code).expect("write packed.rs");

    // Generate $OUT_DIR/upstream_main.rs from vendor/monitor-server/src/main.rs without modifying vendor/
    let main_src = fs::read_to_string(vendor_dir.join("src/main.rs"))
        .expect("read vendor/monitor-server/src/main.rs");
    let mut patched = main_src
        .replace(
            "mod agent_ws;\nmod api;\nmod auth;\nmod db;\nmod frontend;\nmod notify;\nmod recurring;\nmod zone;\n",
            "",
        )
        .replace(
            "include_str!(\"../install.sh\")",
            "include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../../vendor/monitor-server/install.sh\"))",
        )
        .replace("fn main() -> Result<()>", "#[allow(dead_code)]\nfn _unused_upstream_main() -> Result<()>")
        .replace("async fn run() -> Result<()>", "#[allow(dead_code)]\nasync fn _unused_upstream_run() -> Result<()>")
        .replace(".block_on(run())", ".block_on(_unused_upstream_run())")
        .replace(
            "let _ = rustix::thread::disable_transparent_huge_pages(true);",
            "#[cfg(target_os = \"linux\")]\n    let _ = rustix::thread::disable_transparent_huge_pages(true);",
        )
        .replace(
            "let _ = rustix::net::sockopt::set_tcp_user_timeout(&stream, STALL.as_millis() as u32);",
            "#[cfg(target_os = \"linux\")]\n        let _ = rustix::net::sockopt::set_tcp_user_timeout(&stream, STALL.as_millis() as u32);",
        )
        .replace("fn new(db: Db, site: String, themes: PathBuf, notes: tokio::sync::mpsc::Sender<notify::Note>) -> Self",
                 "pub fn new(db: Db, site: String, themes: PathBuf, notes: tokio::sync::mpsc::Sender<notify::Note>) -> Self")
        .replace("fn router(app: Shared) -> Router", "pub fn router(app: Shared) -> Router")
        .replace("fn first_run(app: &App, url: &str) -> Result<()>", "pub fn first_run(app: &App, url: &str) -> Result<()>")
        .replace("async fn housekeeping(app: Shared)", "pub async fn housekeeping(app: Shared)")
        .replace("async fn commit_batches(app: Shared)", "pub async fn commit_batches(app: Shared)")
        .replace("fn advertised_url(site: &str, listen: SocketAddr) -> String", "pub fn advertised_url(site: &str, listen: SocketAddr) -> String")
        .replace("fn cycle_months(", "pub(crate) fn cycle_months(")
        .replace("fn cycle_name(", "pub(crate) fn cycle_name(")
        .replace("fn release_url(", "pub(crate) fn release_url(")
        .replace("env!(\"CARGO_PKG_VERSION\")", &vendor_version_lit);

    // Strip duplicate Shown + macro_rules! refuse since lib.rs defines them before modules
    if let Some(mod_idx) = patched.find("use std::collections::HashMap;") {
        patched = format!("#[derive(Debug)]\npub struct Shown(pub String);\nimpl std::fmt::Display for Shown {{\n    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {{\n        f.write_str(&self.0)\n    }}\n}}\n{}", &patched[mod_idx..]);
    }
    fs::write(out.join("upstream_main.rs"), patched).expect("write upstream_main.rs");

    // Expose `with_visible_nodes` and `invalidate_snapshot` in `$OUT_DIR/upstream_api.rs` without modifying vendor/
    let api_src = fs::read_to_string(vendor_dir.join("src/api.rs"))
        .expect("read vendor/monitor-server/src/api.rs");
    let patched_api = api_src
        .replace("//! ", "/// ")
        .replace("struct NodeView<'a> {", "pub struct NodeView<'a> {")
        .replace("fn with_visible_nodes<T>(", "pub fn with_visible_nodes<T>(")
        .replace("fn invalidate_snapshot(app: &App)", "pub fn invalidate_snapshot(app: &App)")
        .replace("env!(\"CARGO_PKG_VERSION\")", &vendor_version_lit);
    fs::write(out.join("upstream_api.rs"), patched_api).expect("write upstream_api.rs");

    // Generate `$OUT_DIR/upstream_db.rs` to normalize `1.3.0+node-agent-*` agent versions to `1.3.0`
    // so Monitor-Probe's strict semver check recognizes unified node-agent without altering vendor/.
    let db_src = fs::read_to_string(vendor_dir.join("src/db.rs"))
        .expect("read vendor/monitor-server/src/db.rs");
    let patched_db = db_src
        .replace("//! ", "/// ")
        .replace(
            "        let reader = match main_file(&conn) {",
            "        let _ = conn.execute(\n            \"UPDATE node SET agent_version = substr(agent_version, 1, instr(agent_version, '+') - 1) WHERE agent_version LIKE '%+node-agent-%'\",\n            [],\n        );\n        let reader = match main_file(&conn) {",
        )
        .replace(
            "                s(\"agent_version\"),",
            "                { let v = s(\"agent_version\"); v.split('+').next().unwrap_or(&v).to_string() },",
        );
    fs::write(out.join("upstream_db.rs"), patched_db).expect("write upstream_db.rs");
}

fn list(dir: &Path, relative: &str, files: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir.join(relative)) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().into_string().expect("UTF-8 asset name");
        let path = format!("{relative}/{name}");
        if entry.file_type().expect("file type").is_dir() {
            list(dir, &path, files);
        } else {
            files.push(path);
        }
    }
}

fn pack(source: &Path, dest: &Path) -> String {
    let data = fs::read(source).expect("read asset");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    gz.write_all(&data).expect("gzip into memory");
    let gz = gz.finish().expect("gzip into memory");
    if gz.len() >= data.len() {
        return format!("Body::Plain(include_bytes!({source:?}))");
    }
    let mut br = brotli::CompressorWriter::new(Vec::new(), 4096, 11, 22);
    br.write_all(&data).expect("brotli into memory");
    let br = br.into_inner();

    let mut back = Vec::new();
    flate2::read::GzDecoder::new(&gz[..]).read_to_end(&mut back).expect("gunzip");
    assert!(back == data, "gzip mismatch for {}", source.display());
    back.clear();
    brotli::Decompressor::new(&br[..], 4096).read_to_end(&mut back).expect("unbrotli");
    assert!(back == data, "brotli mismatch for {}", source.display());

    let (br_path, gz_path) = (
        PathBuf::from(format!("{}.br", dest.display())),
        PathBuf::from(format!("{}.gz", dest.display())),
    );
    fs::create_dir_all(dest.parent().expect("dest parent")).expect("create out dir");
    fs::write(&br_path, br).expect("write .br");
    fs::write(&gz_path, gz).expect("write .gz");
    format!("Body::Packed {{ br: include_bytes!({br_path:?}), gzip: include_bytes!({gz_path:?}) }}")
}
