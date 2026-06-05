use chrono::{SecondsFormat, Utc};
use std::io::{self, BufWriter, Write};
use std::sync::Arc;
use tokio::sync::Mutex;

pub struct Logger {
    writer: Arc<Mutex<BufWriter<LogWriter>>>,
}

enum LogWriter {
    Stdout(io::Stdout),
    File(std::fs::File),
}

impl Write for LogWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            LogWriter::Stdout(w) => w.write(buf),
            LogWriter::File(w) => w.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            LogWriter::Stdout(w) => w.flush(),
            LogWriter::File(w) => w.flush(),
        }
    }
}

impl Logger {
    pub fn new(log_file: &str) -> io::Result<Self> {
        let writer = if log_file == "-" {
            LogWriter::Stdout(io::stdout())
        } else {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log_file)?;
            LogWriter::File(file)
        };

        Ok(Self {
            writer: Arc::new(Mutex::new(BufWriter::new(writer))),
        })
    }

    pub async fn log_request(&self, client_ip: &str, method: &str, path: &str) {
        let line = format_log_request(client_ip, method, path);
        self.write_line(&line).await;
    }

    pub async fn log_response(
        &self,
        client_ip: &str,
        method: &str,
        path: &str,
        body_snippet: Option<&str>,
        status: u16,
    ) {
        let line = format_log_response(client_ip, method, path, body_snippet, status);
        self.write_line(&line).await;
    }

    async fn write_line(&self, line: &str) {
        let mut writer = self.writer.lock().await;
        let _ = writeln!(writer, "{line}");
        let _ = writer.flush();
    }
}

pub fn format_timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn format_log_request(client_ip: &str, method: &str, path: &str) -> String {
    format!(
        "{} {} : {} {}",
        format_timestamp(),
        client_ip,
        method,
        path
    )
}

pub fn format_log_response(
    client_ip: &str,
    method: &str,
    path: &str,
    body_snippet: Option<&str>,
    status: u16,
) -> String {
    match body_snippet {
        Some(body) => format!(
            "{} {} : {} {} {} {}",
            format_timestamp(),
            client_ip,
            method,
            path,
            body,
            status
        ),
        None => format!(
            "{} {} : {} {} {}",
            format_timestamp(),
            client_ip,
            method,
            path,
            status
        ),
    }
}

pub fn format_body_for_log(content_type: Option<&str>, raw: &[u8]) -> String {
    if raw.is_empty() {
        return "<empty>".to_string();
    }

    if is_binary_content_type(content_type) {
        return "<binary>".to_string();
    }

    let text = String::from_utf8_lossy(raw);
    truncate_to_char_limit(text.trim_end(), 256)
}

fn is_binary_content_type(content_type: Option<&str>) -> bool {
    let Some(ct) = content_type else {
        return false;
    };

    let ct = ct.split(';').next().unwrap_or(ct).trim().to_ascii_lowercase();

    if ct.starts_with("text/") {
        return false;
    }

    if matches!(
        ct.as_str(),
        "application/json"
            | "application/javascript"
            | "application/xml"
            | "application/xhtml+xml"
            | "application/ld+json"
    ) || ct.ends_with("+json")
        || ct.ends_with("+xml")
    {
        return false;
    }

    ct.starts_with("image/")
        || ct == "application/octet-stream"
        || ct.starts_with("video/")
        || ct.starts_with("audio/")
}

fn truncate_to_char_limit(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        text.chars().take(max_chars).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_log_request_matches_spec() {
        let line = format_log_request("192.168.1.10", "GET", "/api/users");
        assert!(line.ends_with("192.168.1.10 : GET /api/users"));
        assert!(line.contains('T'));
        assert!(line.contains('Z') || line.contains('+'));
    }

    #[test]
    fn format_log_response_with_body() {
        let line = format_log_response(
            "192.168.1.10",
            "GET",
            "/api/users",
            Some(r#"{"users":[]}"#),
            200,
        );
        assert!(line.contains(r#"{"users":[]}"#));
        assert!(line.ends_with(" 200"));
    }

    #[test]
    fn format_log_response_without_body() {
        let line = format_log_response("10.0.0.1", "GET", "/fail", None, 502);
        assert!(line.ends_with("GET /fail 502"));
        assert!(!line.contains("<empty>"));
    }

    #[test]
    fn truncate_body_to_256_chars() {
        let long = "a".repeat(300);
        let formatted = format_body_for_log(Some("application/json"), long.as_bytes());
        assert_eq!(formatted.chars().count(), 256);
    }

    #[test]
    fn binary_content_type() {
        let formatted = format_body_for_log(Some("image/png"), b"\x89PNG");
        assert_eq!(formatted, "<binary>");
    }

    #[test]
    fn empty_body() {
        assert_eq!(format_body_for_log(Some("text/plain"), b""), "<empty>");
    }

    #[test]
    fn json_is_text() {
        let formatted = format_body_for_log(Some("application/json"), br#"{"ok":true}"#);
        assert_eq!(formatted, r#"{"ok":true}"#);
    }
}
