use anyhow::{Context, Result};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub listen: String,
    pub admin_listen: Option<String>,
    pub admin_prefix: String,
    pub db_path: PathBuf,
    pub data_dir: PathBuf,
    pub web_dir: PathBuf,
    pub monitor_url: Option<String>,
    pub monitor_db_path: PathBuf,
    pub monitor_themes_dir: PathBuf,
    pub monitor_site: String,
    pub master_key: [u8; 32],
    pub bootstrap_admin_user: String,
    pub bootstrap_admin_pass: Option<String>,
}

impl AppConfig {
    pub fn from_env_and_args() -> Result<Self> {
        let mut listen = std::env::var("PANEL_LISTEN").unwrap_or_else(|_| "0.0.0.0:8080".into());
        let mut admin_listen = std::env::var("PANEL_ADMIN_LISTEN").ok().filter(|s| !s.trim().is_empty());
        let mut admin_prefix = std::env::var("PANEL_ADMIN_PREFIX").unwrap_or_else(|_| "/admin".into());
        let mut db_path = PathBuf::from(
            std::env::var("PANEL_DB_PATH").unwrap_or_else(|_| "./data/panel.db".into()),
        );
        let mut data_dir =
            PathBuf::from(std::env::var("PANEL_DATA_DIR").unwrap_or_else(|_| "./data".into()));
        let mut web_dir =
            PathBuf::from(std::env::var("PANEL_WEB_DIR").unwrap_or_else(|_| "./web/dist".into()));
        let mut monitor_url = std::env::var("PANEL_MONITOR_URL")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let mut monitor_db_path = std::env::var("PANEL_MONITOR_DB")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        let mut monitor_themes_dir = std::env::var("PANEL_MONITOR_THEMES_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        let monitor_site = std::env::var("PANEL_MONITOR_SITE")
            .unwrap_or_default()
            .trim()
            .to_string();

        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--listen" => listen = args.next().context("--listen requires value")?,
                "--admin-listen" => {
                    admin_listen = Some(args.next().context("--admin-listen requires value")?)
                }
                "--admin-prefix" => {
                    admin_prefix = args.next().context("--admin-prefix requires value")?
                }
                "--db" => db_path = PathBuf::from(args.next().context("--db requires value")?),
                "--data-dir" => {
                    data_dir = PathBuf::from(args.next().context("--data-dir requires value")?)
                }
                "--web-dir" => {
                    web_dir = PathBuf::from(args.next().context("--web-dir requires value")?)
                }
                "--monitor-url" => {
                    monitor_url = Some(args.next().context("--monitor-url requires value")?)
                }
                "--monitor-db" => {
                    monitor_db_path = Some(PathBuf::from(args.next().context("--monitor-db requires value")?))
                }
                "--monitor-themes" => {
                    monitor_themes_dir = Some(PathBuf::from(args.next().context("--monitor-themes requires value")?))
                }
                _ => {}
            }
        }

        if !admin_prefix.starts_with('/') {
            admin_prefix.insert(0, '/');
        }
        let admin_prefix = admin_prefix.trim_end_matches('/').to_string();
        let admin_prefix = if admin_prefix.is_empty() {
            "/admin".to_string()
        } else {
            admin_prefix
        };

        std::fs::create_dir_all(&data_dir)?;
        std::fs::create_dir_all(data_dir.join("rules"))?;
        std::fs::create_dir_all(data_dir.join("kernels"))?;
        let monitor_db_path = monitor_db_path.unwrap_or_else(|| data_dir.join("monitor.db"));
        let monitor_themes_dir =
            monitor_themes_dir.unwrap_or_else(|| data_dir.join("monitor-themes"));
        std::fs::create_dir_all(&monitor_themes_dir)?;
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }

        let master_key = load_or_derive_master_key(&data_dir)?;
        let bootstrap_admin_user =
            std::env::var("PANEL_ADMIN_USER").unwrap_or_else(|_| "admin".into());
        let bootstrap_admin_pass = std::env::var("PANEL_ADMIN_PASS")
            .ok()
            .filter(|s| !s.trim().is_empty());

        Ok(Self {
            listen,
            admin_listen,
            admin_prefix,
            db_path,
            data_dir,
            web_dir,
            monitor_url,
            monitor_db_path,
            monitor_themes_dir,
            monitor_site,
            master_key,
            bootstrap_admin_user,
            bootstrap_admin_pass,
        })
    }
}

fn load_or_derive_master_key(data_dir: &PathBuf) -> Result<[u8; 32]> {
    if let Ok(raw) = std::env::var("PANEL_MASTER_KEY") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            if let Ok(bytes) = hex::decode(trimmed) {
                if bytes.len() == 32 {
                    let mut out = [0u8; 32];
                    out.copy_from_slice(&bytes);
                    return Ok(out);
                }
            }
            use sha2::{Digest, Sha256};
            let digest = Sha256::digest(trimmed.as_bytes());
            let mut out = [0u8; 32];
            out.copy_from_slice(&digest);
            return Ok(out);
        }
    }

    // Local dev convenience: persist generated key in a 0600 file OUTSIDE the SQLite DB
    // so database backups never contain the master encryption key.
    let key_file = data_dir.join(".master.key");
    if key_file.exists() {
        let text = std::fs::read_to_string(&key_file)?;
        let bytes = hex::decode(text.trim()).context("invalid .master.key")?;
        if bytes.len() == 32 {
            let mut out = [0u8; 32];
            out.copy_from_slice(&bytes);
            return Ok(out);
        }
    }

    let mut out = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut out);
    std::fs::write(&key_file, hex::encode(out))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&key_file, std::fs::Permissions::from_mode(0o600));
    }
    tracing::warn!(
        "PANEL_MASTER_KEY not set; generated local key at {:?}. Set PANEL_MASTER_KEY in production!",
        key_file
    );
    Ok(out)
}
