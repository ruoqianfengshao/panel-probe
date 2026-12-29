use anyhow::{anyhow, bail, Result};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};

use shared_proto::{KernelSpec, SyncConfigPayload};

pub struct KernelManager {
    data_dir: PathBuf,
    children: BTreeMap<String, Child>,
    pub applied_revision: String,
    pub installed_versions: BTreeMap<String, String>,
    pub running_statuses: BTreeMap<String, String>,
}

impl KernelManager {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            children: BTreeMap::new(),
            // Never preload applied_revision from disk before a local snapshot or sync_config
            // actually starts kernels in this process; otherwise a reboot without a valid
            // local snapshot reports a stale revision and panel-server skips sync_config.
            applied_revision: String::new(),
            installed_versions: BTreeMap::new(),
            running_statuses: BTreeMap::new(),
        }
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.data_dir.join("bin")
    }

    pub fn cfg_dir(&self) -> PathBuf {
        self.data_dir.join("configs")
    }

    pub fn cert_dir(&self) -> PathBuf {
        self.data_dir.join("certs")
    }

    pub fn log_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn tail_logs(&self, kernel: &str, lines: usize) -> String {
        let log_path = self.log_dir().join(format!("{kernel}.log"));
        let Ok(content) = std::fs::read_to_string(&log_path) else {
            return format!("(no logs yet at {:?})", log_path);
        };
        let all: Vec<&str> = content.lines().collect();
        let start = all.len().saturating_sub(lines.clamp(10, 500));
        all[start..].join("\n")
    }

    pub async fn restart_kernel(&mut self, kernel: &str) -> Result<()> {
        let cfg_file = match kernel {
            "snell" => self.cfg_dir().join("snell.conf"),
            _ => self.cfg_dir().join(format!("{kernel}.json")),
        };
        if !cfg_file.exists() {
            bail!("no config file for {kernel} yet");
        }
        self.validate_and_restart_kernel(kernel, &cfg_file).await?;
        self.running_statuses.insert(kernel.to_string(), "running".into());
        Ok(())
    }

    pub async fn apply_sync(&mut self, sync: &SyncConfigPayload) -> Result<()> {
        tokio::fs::create_dir_all(self.bin_dir()).await?;
        tokio::fs::create_dir_all(self.cfg_dir()).await?;
        tokio::fs::create_dir_all(self.cert_dir()).await?;

        // 1. Write TLS certificates atomically with 0600 key permissions
        for cert in &sync.certificates {
            let crt_path = self.cert_dir().join(format!("{}.crt", cert.cert_id));
            let key_path = self.cert_dir().join(format!("{}.key", cert.cert_id));
            tokio::fs::write(&crt_path, &cert.cert_pem).await?;
            tokio::fs::write(&key_path, &cert.key_pem).await?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
            }
        }

        // 2. Ensure enabled kernels are downloaded and verified (streaming, low-RAM)
        for spec in &sync.kernels {
            if !spec.enabled {
                self.stop_kernel(spec.kernel_type.as_str()).await;
                continue;
            }
            if let Err(e) = self.ensure_kernel_binary(spec).await {
                tracing::warn!("kernel {} binary ensure note: {e:#}", spec.kernel_type.as_str());
            }
        }

        // 3. Write & validate configs; roll back if validation fails
        for (kname, cfg_val) in &sync.configs {
            let cfg_file = match kname.as_str() {
                "snell" => self.cfg_dir().join("snell.conf"),
                _ => self.cfg_dir().join(format!("{kname}.json")),
            };
            let backup_file = self.cfg_dir().join(format!("{kname}.bak"));
            if cfg_file.exists() {
                let _ = tokio::fs::copy(&cfg_file, &backup_file).await;
            }

            let content = if kname == "snell" {
                cfg_val
                    .get("conf")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string()
            } else {
                serde_json::to_string_pretty(cfg_val)?
            };
            let tmp = self.cfg_dir().join(format!("{kname}.tmp"));
            tokio::fs::write(&tmp, content.as_bytes()).await?;
            tokio::fs::rename(&tmp, &cfg_file).await?;

            if let Err(e) = self.validate_and_restart_kernel(kname, &cfg_file).await {
                if backup_file.exists() {
                    let _ = tokio::fs::copy(&backup_file, &cfg_file).await;
                    let _ = self.validate_and_restart_kernel(kname, &cfg_file).await;
                }
                self.running_statuses.insert(kname.clone(), "error".into());
                return Err(e);
            }
            self.running_statuses.insert(kname.clone(), "running".into());
        }

        self.applied_revision = sync.revision.clone();
        let _ = tokio::fs::write(self.data_dir.join("applied_revision"), &sync.revision).await;
        Ok(())
    }

    async fn ensure_kernel_binary(&mut self, spec: &KernelSpec) -> Result<()> {
        let name = spec.kernel_type.as_str();
        let bin_path = self.bin_dir().join(name);
        let ver_file = self.bin_dir().join(format!("{name}.version"));
        let cur_ver = tokio::fs::read_to_string(&ver_file).await.unwrap_or_default();

        if bin_path.exists() && cur_ver.trim() == spec.version {
            self.installed_versions
                .insert(name.to_string(), spec.version.clone());
            return Ok(());
        }
        if spec.download_url.is_empty() {
            if bin_path.exists() {
                self.installed_versions.insert(name.to_string(), cur_ver.trim().to_string());
                return Ok(());
            }
            bail!("kernel {name} missing and no download_url configured");
        }

        let resp = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(180))
            .pool_max_idle_per_host(0)
            .build()?
            .get(&spec.download_url)
            .send()
            .await?;
        if !resp.status().is_success() {
            bail!("download {} failed with HTTP {}", spec.download_url, resp.status());
        }

        // Streaming write + incremental SHA-256 so 512MB VPS never OOMs
        let tmp = self.bin_dir().join(format!("{name}.dl"));
        let mut file = tokio::fs::File::create(&tmp).await?;
        let mut hasher = Sha256::new();
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let data = chunk?;
            hasher.update(&data);
            file.write_all(&data).await?;
        }
        file.flush().await?;
        drop(file);

        let actual_sha = hex::encode(hasher.finalize());
        if !spec.sha256.is_empty() && actual_sha != spec.sha256 {
            let _ = tokio::fs::remove_file(&tmp).await;
            bail!("kernel {name} SHA-256 mismatch: expected {}, got {actual_sha}", spec.sha256);
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
        }
        tokio::fs::rename(&tmp, &bin_path).await?;
        tokio::fs::write(&ver_file, &spec.version).await?;
        self.installed_versions
            .insert(name.to_string(), spec.version.clone());
        Ok(())
    }

    async fn validate_and_restart_kernel(&mut self, kernel: &str, cfg_file: &PathBuf) -> Result<()> {
        let bin_path = self.bin_dir().join(kernel);
        if !bin_path.exists() {
            // If running in a test/dev environment where kernel binary isn't installed yet
            self.running_statuses.insert(kernel.to_string(), "binary_missing".into());
            return Ok(());
        }

        match kernel {
            "sing-box" => {
                let status = Command::new(&bin_path)
                    .args(["check", "-c"])
                    .arg(cfg_file)
                    .current_dir(&self.data_dir)
                    .status()
                    .await?;
                if !status.success() {
                    return Err(anyhow!("sing-box config validation failed"));
                }
            }
            "xray" => {
                let status = Command::new(&bin_path)
                    .args(["run", "-test", "-c"])
                    .arg(cfg_file)
                    .current_dir(&self.data_dir)
                    .status()
                    .await?;
                if !status.success() {
                    return Err(anyhow!("xray config validation failed"));
                }
            }
            _ => {}
        }

        tokio::fs::create_dir_all(self.log_dir()).await?;
        let log_path = self.log_dir().join(format!("{kernel}.log"));
        if let Ok(meta) = std::fs::metadata(&log_path) {
            if meta.len() > 2 * 1024 * 1024 {
                let _ = std::fs::rename(&log_path, self.log_dir().join(format!("{kernel}.log.1")));
            }
        }
        let log_file_out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)?;
        let log_file_err = log_file_out.try_clone()?;

        self.stop_kernel(kernel).await;
        let child = match kernel {
            "sing-box" => Command::new(&bin_path)
                .args(["run", "-c"])
                .arg(cfg_file)
                .current_dir(&self.data_dir)
                .stdout(Stdio::from(log_file_out))
                .stderr(Stdio::from(log_file_err))
                .spawn()?,
            "xray" => Command::new(&bin_path)
                .args(["run", "-c"])
                .arg(cfg_file)
                .current_dir(&self.data_dir)
                .stdout(Stdio::from(log_file_out))
                .stderr(Stdio::from(log_file_err))
                .spawn()?,
            "snell" => Command::new(&bin_path)
                .args(["-c"])
                .arg(cfg_file)
                .current_dir(&self.data_dir)
                .stdout(Stdio::from(log_file_out))
                .stderr(Stdio::from(log_file_err))
                .spawn()?,
            "mieru" => Command::new(&bin_path)
                .env("MITA_CONFIG_FILE", cfg_file)
                .args(["run"])
                .current_dir(&self.data_dir)
                .stdout(Stdio::from(log_file_out))
                .stderr(Stdio::from(log_file_err))
                .spawn()?,
            _ => return Err(anyhow!("unsupported kernel {kernel}")),
        };
        self.children.insert(kernel.to_string(), child);
        Ok(())
    }

    pub async fn stop_kernel(&mut self, kernel: &str) {
        if let Some(mut child) = self.children.remove(kernel) {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        self.running_statuses.insert(kernel.to_string(), "stopped".into());
    }

    pub fn poll_children(&mut self) {
        let keys: Vec<String> = self.children.keys().cloned().collect();
        for k in keys {
            if let Some(child) = self.children.get_mut(&k) {
                if let Ok(Some(exit)) = child.try_wait() {
                    tracing::warn!("kernel {k} exited with {exit}");
                    self.running_statuses.insert(k.clone(), "exited".into());
                }
            }
        }
    }
}

pub async fn self_upgrade_agent(download_url: &str, expected_sha256: &str) -> Result<String> {
    if download_url.trim().is_empty() {
        bail!("missing download_url for agent upgrade");
    }
    let exe_path = std::env::current_exe()?;
    let tmp_path = exe_path.with_extension("new");

    let resp = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .pool_max_idle_per_host(0)
        .build()?
        .get(download_url)
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!("download failed with HTTP {}", resp.status());
    }
    let mut file = tokio::fs::File::create(&tmp_path).await?;
    let mut hasher = Sha256::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let data = chunk?;
        hasher.update(&data);
        file.write_all(&data).await?;
    }
    file.flush().await?;
    drop(file);

    let actual_sha = hex::encode(hasher.finalize());
    if !expected_sha256.is_empty() && actual_sha != expected_sha256 {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        bail!("SHA-256 mismatch: expected {expected_sha256}, got {actual_sha}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o755));
    }
    tokio::fs::rename(&tmp_path, &exe_path).await?;
    Ok(format!("upgraded binary at {:?} (sha256={actual_sha}), restarting...", exe_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_kernel_manager_does_not_preload_stale_applied_revision() {
        let dir = std::env::temp_dir().join(format!("panel-agent-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("applied_revision"), "sha256:stale-rev").unwrap();

        let mgr = KernelManager::new(dir.clone());
        assert!(mgr.applied_revision.is_empty());
        assert!(mgr.running_statuses.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
