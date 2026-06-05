use std::path::{Path, PathBuf};

const SCAN_DIRS: &[&str] = &["sites-enabled", "sites-available", "conf.d"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub path: PathBuf,
    pub server_index: usize,
}

/// Find config files containing a server block with matching server_name.
pub fn find_configs(nginx_root: &Path, domain: &str) -> Result<Vec<Match>, String> {
    let mut matches = Vec::new();

    for dir_name in SCAN_DIRS {
        let dir = nginx_root.join(dir_name);
        if !dir.is_dir() {
            continue;
        }
        collect_from_dir(&dir, domain, &mut matches)?;
    }

    Ok(matches)
}

fn collect_from_dir(dir: &Path, domain: &str, out: &mut Vec<Match>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("read {}: {e}", dir.display()))?;

    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            collect_from_dir(&path, domain, out)?;
            continue;
        }
        if !is_nginx_config(&path) {
            continue;
        }
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        for (idx, block) in parse_server_blocks(&content).iter().enumerate() {
            if server_name_matches(&block.server_names, domain) {
                out.push(Match {
                    path: path.clone(),
                    server_index: idx,
                });
            }
        }
    }

    Ok(())
}

fn is_nginx_config(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e == "conf")
        .unwrap_or(true)
}

#[derive(Debug)]
pub struct ServerBlock {
    pub server_names: Vec<String>,
    pub start_line: usize,
    pub end_line: usize,
}

pub fn parse_server_blocks(content: &str) -> Vec<ServerBlock> {
    let lines: Vec<&str> = content.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.starts_with("server") && trimmed.contains('{') {
            let start = i;
            let mut depth = brace_delta(trimmed);
            let mut server_names = Vec::new();
            i += 1;
            while i < lines.len() && depth > 0 {
                let line = lines[i].trim();
                if let Some(names) = parse_server_name_line(line) {
                    server_names.extend(names);
                }
                depth += brace_delta(line);
                i += 1;
            }
            blocks.push(ServerBlock {
                server_names,
                start_line: start,
                end_line: i.saturating_sub(1),
            });
        } else {
            i += 1;
        }
    }

    blocks
}

fn brace_delta(line: &str) -> i32 {
    let open = line.chars().filter(|&c| c == '{').count() as i32;
    let close = line.chars().filter(|&c| c == '}').count() as i32;
    open - close
}

fn parse_server_name_line(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    if line.starts_with('#') || !line.starts_with("server_name") {
        return None;
    }
    let rest = line.strip_prefix("server_name")?.trim().trim_end_matches(';');
    if rest.is_empty() || rest == "_" {
        return None;
    }
    Some(
        rest.split_whitespace()
            .map(|s| s.trim_matches('"').to_string())
            .collect(),
    )
}

pub fn server_name_matches(server_names: &[String], domain: &str) -> bool {
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    for name in server_names {
        let name = name.trim().trim_end_matches('.').to_ascii_lowercase();
        if name == domain {
            return true;
        }
        if name.starts_with("*.") {
            let suffix = name.strip_prefix('*').unwrap_or(&name);
            if domain.ends_with(suffix) && domain.len() > suffix.len() {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_server_name() {
        let content = r#"
server {
    listen 80;
    server_name example.com www.example.com;
    location / {
        root /var/www;
    }
}
"#;
        let blocks = parse_server_blocks(content);
        assert_eq!(blocks.len(), 1);
        assert!(server_name_matches(&blocks[0].server_names, "example.com"));
        assert!(server_name_matches(&blocks[0].server_names, "www.example.com"));
    }

    #[test]
    fn wildcard_match() {
        assert!(server_name_matches(&["*.example.com".to_string()], "api.example.com"));
    }
}
