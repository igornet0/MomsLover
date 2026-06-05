mod find;
mod patch;
mod reload;

use crate::config::NginxConfig;
use find::{find_configs, Match};
use patch::{diff_preview, patch_file};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn run(cfg: NginxConfig) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let domain = cfg.domain.trim().to_string();
    if domain.is_empty() {
        return Err("domain must not be empty".into());
    }

    let matches = find_configs(&cfg.nginx_root, &domain)?;
    let unique_files = unique_file_matches(&matches);

    if unique_files.is_empty() {
        eprintln!(
            "no nginx config found for {domain} under {}",
            cfg.nginx_root.display()
        );
        eprintln!("searched: sites-enabled, sites-available, conf.d");
        return Err("domain not found".into());
    }

    if unique_files.len() > 1 {
        eprintln!("multiple config files match {domain}:");
        for p in &unique_files {
            eprintln!("  {}", p.display());
        }
        return Err("ambiguous domain — specify one file manually".into());
    }

    let config_path = &unique_files[0];
    let original = fs::read_to_string(config_path)?;
    let nginx_bin = reload::detect_nginx_bin(cfg.nginx_bin.as_ref())?;

    if cfg.test_only {
        reload::test_config(&nginx_bin)?;
        println!("nginx -t OK (test-only, file unchanged)");
        return Ok(());
    }

    let patched = patch_file(&original, &domain, cfg.proxy_port)?;

    if original == patched {
        println!("already configured: {}", config_path.display());
    } else if cfg.dry_run {
        println!("dry-run: {}", config_path.display());
        print!("{}", diff_preview(&original, &patched));
        return Ok(());
    } else {
        let backup = backup_path(config_path);
        fs::copy(config_path, &backup)?;
        fs::write(config_path, &patched)?;
        println!("updated: {}", config_path.display());
        println!("backup: {}", backup.display());

        if !cfg.no_reload {
            if let Err(e) = reload::test_config(&nginx_bin) {
                fs::copy(&backup, config_path)?;
                eprintln!("rolled back {} due to: {e}", config_path.display());
                return Err(e.into());
            }
            reload::reload(&nginx_bin)?;
            println!("nginx reloaded");
        } else {
            println!("skipped reload (--no-reload)");
        }
    }

    Ok(())
}

fn unique_file_matches(matches: &[Match]) -> Vec<std::path::PathBuf> {
    let mut paths = Vec::new();
    for m in matches {
        if !paths.contains(&m.path) {
            paths.push(m.path.clone());
        }
    }
    paths
}

fn backup_path(path: &Path) -> std::path::PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("nginx.conf");
    path.parent()
        .unwrap_or(Path::new("."))
        .join(format!("{name}.bak.{ts}"))
}
