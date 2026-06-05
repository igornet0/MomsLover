use std::path::{Path, PathBuf};
use std::process::Command;

pub fn detect_nginx_bin(explicit: Option<&PathBuf>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return Ok(path.clone());
    }
    let output = Command::new("which")
        .arg("nginx")
        .output()
        .map_err(|e| format!("which nginx: {e}"))?;
    if !output.status.success() {
        return Err("nginx binary not found (use --nginx-bin)".to_string());
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(PathBuf::from(path))
}

pub fn test_config(nginx_bin: &Path) -> Result<(), String> {
    let status = Command::new(nginx_bin)
        .arg("-t")
        .status()
        .map_err(|e| format!("nginx -t: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("nginx -t failed (exit {:?})", status.code()))
    }
}

pub fn reload(nginx_bin: &Path) -> Result<(), String> {
    let status = Command::new(nginx_bin)
        .arg("-s")
        .arg("reload")
        .status()
        .map_err(|e| format!("nginx -s reload: {e}"))?;
    if status.success() {
        return Ok(());
    }

    let status = Command::new("systemctl")
        .args(["reload", "nginx"])
        .status()
        .map_err(|e| format!("systemctl reload nginx: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("nginx reload failed (exit {:?})", status.code()))
    }
}
