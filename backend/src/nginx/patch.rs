use crate::nginx::find::{parse_server_blocks, server_name_matches};
use std::fmt::Write as _;

pub fn build_snippet(domain: &str, proxy_port: u16) -> String {
    let proxy_url = format!("http://127.0.0.1:{proxy_port}");
    format!(
        r#"    # proxy-agent:begin {domain}
    proxy_pass {proxy_url};
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
    # proxy-agent:end"#
    )
}

const BEGIN_MARKER: &str = "# proxy-agent:begin";
const END_MARKER: &str = "# proxy-agent:end";

pub fn patch_file(content: &str, domain: &str, proxy_port: u16) -> Result<String, String> {
    let blocks = parse_server_blocks(content);
    let matching: Vec<_> = blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| server_name_matches(&b.server_names, domain))
        .collect();

    if matching.is_empty() {
        return Err(format!("no server block with server_name {domain} in file"));
    }

    let lines: Vec<String> = content.lines().map(String::from).collect();
    let mut out_lines = lines.clone();
    let mut offset: i32 = 0;

    for (_, block) in matching.iter().rev() {
        let start = block.start_line as i32 + offset;
        let end = block.end_line as i32 + offset;
        let block_lines: Vec<String> = out_lines[start as usize..=end as usize].to_vec();
        let patched = patch_server_block_lines(&block_lines, domain, proxy_port)?;
        let new_len = patched.len() as i32;
        let old_len = (end - start + 1) as i32;
        out_lines.splice(start as usize..=end as usize, patched);
        offset += new_len - old_len;
    }

    let mut result = out_lines.join("\n");
    if content.ends_with('\n') {
        result.push('\n');
    }
    Ok(result)
}

fn patch_server_block_lines(
    block_lines: &[String],
    domain: &str,
    proxy_port: u16,
) -> Result<Vec<String>, String> {
    let content = block_lines.join("\n");
    if content.contains(BEGIN_MARKER) && content.contains(END_MARKER) {
        return replace_existing_snippet(block_lines, domain, proxy_port);
    }

    let loc = find_location_root(block_lines)
        .ok_or_else(|| "no `location /` block found in matching server".to_string())?;
    inject_into_location(block_lines, loc, domain, proxy_port)
}

fn replace_existing_snippet(
    lines: &[String],
    domain: &str,
    proxy_port: u16,
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    let snippet_lines: Vec<String> = build_snippet(domain, proxy_port)
        .lines()
        .map(String::from)
        .collect();

    while i < lines.len() {
        if lines[i].trim().starts_with(BEGIN_MARKER) {
            out.extend(snippet_lines.clone());
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with(END_MARKER) {
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            continue;
        }
        out.push(lines[i].clone());
        i += 1;
    }
    Ok(out)
}

struct LocationRange {
    start: usize,
    end: usize,
}

fn find_location_root(lines: &[String]) -> Option<LocationRange> {
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim();
        if t.starts_with("location") && (t.contains('/') || t == "location /") {
            let is_root = t.starts_with("location /")
                || t.starts_with("location = /")
                || t == "location / {"
                || t.starts_with("location / {");
            if !is_root {
                i += 1;
                continue;
            }
            let start = i;
            let mut depth = brace_delta(t);
            i += 1;
            while i < lines.len() && depth > 0 {
                depth += brace_delta(lines[i].trim());
                i += 1;
            }
            return Some(LocationRange {
                start,
                end: i.saturating_sub(1),
            });
        }
        i += 1;
    }
    None
}

fn inject_into_location(
    block_lines: &[String],
    loc: LocationRange,
    domain: &str,
    proxy_port: u16,
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let snippet_lines: Vec<String> = build_snippet(domain, proxy_port)
        .lines()
        .map(String::from)
        .collect();
    let proxy_pass_line = format!("    proxy_pass http://127.0.0.1:{proxy_port};");

    for (i, line) in block_lines.iter().enumerate() {
        if i < loc.start || i > loc.end {
            out.push(line.clone());
            continue;
        }

        if i == loc.start {
            out.push(line.clone());
            continue;
        }

        if i == loc.end {
            for sl in &snippet_lines {
                out.push(sl.clone());
            }
            out.push(line.clone());
            continue;
        }

        let trimmed = line.trim();
        if trimmed.starts_with("proxy_pass") {
            out.push(proxy_pass_line.clone());
            continue;
        }
        if trimmed.starts_with("root ")
            || trimmed.starts_with("try_files")
            || trimmed.starts_with("index ")
        {
            continue;
        }
        out.push(line.clone());
    }

    Ok(out)
}

fn brace_delta(line: &str) -> i32 {
    let open = line.chars().filter(|&c| c == '{').count() as i32;
    let close = line.chars().filter(|&c| c == '}').count() as i32;
    open - close
}

pub fn diff_preview(old: &str, new: &str) -> String {
    let mut buf = String::new();
    if old == new {
        writeln!(buf, "(no changes)").ok();
        return buf;
    }
    writeln!(buf, "--- before").ok();
    writeln!(buf, "+++ after").ok();
    for line in new.lines() {
        if !old.lines().any(|o| o == line) {
            writeln!(buf, "+ {line}").ok();
        }
    }
    for line in old.lines() {
        if !new.lines().any(|n| n == line) {
            writeln!(buf, "- {line}").ok();
        }
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_snippet() {
        let input = r#"server {
    listen 80;
    server_name example.com;
    location / {
        root /var/www/html;
    }
}
"#;
        let out = patch_file(input, "example.com", 7070).unwrap();
        assert!(out.contains("proxy-agent:begin example.com"));
        assert!(out.contains("proxy_pass http://127.0.0.1:7070"));
        assert!(!out.contains("root /var/www"));
    }

    #[test]
    fn idempotent_second_run() {
        let input = r#"server {
    listen 80;
    server_name example.com;
    location / {
        root /var/www;
    }
}
"#;
        let once = patch_file(input, "example.com", 7070).unwrap();
        let twice = patch_file(&once, "example.com", 8080).unwrap();
        assert!(twice.contains("127.0.0.1:8080"));
        assert_eq!(twice.matches("# proxy-agent:begin").count(), 1);
    }
}
