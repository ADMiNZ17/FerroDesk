use reqwest::Client;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::io::{BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Serialize, Clone)]
pub struct AiSettingsView {
    pub active_engine: String,
    pub local_endpoint: String,
    pub local_agent_id: String,
    pub cloud_provider: String,
    pub cloud_model: String,
    pub has_api_token: bool,
    pub masked_token_dots: String,
    pub updated_at: String,
}

#[derive(Deserialize, Clone)]
pub struct SaveAiSettingsInput {
    pub active_engine: String,
    pub local_endpoint: String,
    pub local_agent_id: String,
    pub cloud_provider: String,
    pub cloud_model: String,
    pub new_api_token: Option<String>,
    pub clear_api_token: bool,
}

#[derive(Serialize, Clone)]
pub struct LemonadeProbeResult {
    pub online: bool,
    pub endpoint: String,
    pub models: Vec<String>,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LemonadeModelStatus {
    pub id: String,
    pub downloaded: bool,
    pub size_gb: f64,
}

#[derive(Serialize, Clone, Debug)]
pub struct LemonadeModelProgressEvent {
    pub model_id: String,
    pub status: String,
    pub progress_pct: u8,
    pub detail: String,
}

fn validate_model_id(model_id: &str) -> Result<String, String> {
    let trimmed = model_id.trim();
    if trimmed.is_empty() {
        return Err("Model ID cannot be empty.".to_string());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/'))
    {
        return Err(format!("Invalid characters in model ID '{trimmed}'."));
    }
    Ok(trimmed.to_string())
}

pub fn resolve_lemonade_cli() -> PathBuf {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let candidate = PathBuf::from(local_app)
            .join("lemonade_server")
            .join("bin")
            .join("lemonade.exe");
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("lemonade")
}

fn lemonade_origin_from_endpoint(endpoint: &str) -> String {
    let trimmed = endpoint.trim().trim_end_matches('/');
    let without_api = trimmed
        .strip_suffix("/api/v1")
        .or_else(|| trimmed.strip_suffix("/v1"))
        .unwrap_or(trimmed);
    without_api.trim_end_matches('/').to_string()
}

pub async fn list_lemonade_catalog(endpoint: &str) -> Result<Vec<LemonadeModelStatus>, String> {
    let origin = lemonade_origin_from_endpoint(endpoint);
    let url = format!("{origin}/api/v1/models?show_all=true");
    let client = Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|_| format!("Lemonade Server offline at {origin}."))?;

    if !resp.status().is_success() {
        return Err(format!("Lemonade catalog HTTP {}", resp.status()));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid Lemonade catalog JSON: {e}"))?;

    let mut out = Vec::new();
    if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                let downloaded = item
                    .get("downloaded")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let size_gb = item.get("size").and_then(|v| v.as_f64()).unwrap_or(0.0);
                out.push(LemonadeModelStatus {
                    id: id.to_string(),
                    downloaded,
                    size_gb,
                });
            }
        }
    }
    Ok(out)
}

fn parse_progress_pct(line: &str) -> Option<u8> {
    let idx = line.find("Progress:")?;
    let rest = &line[idx + 9..];
    let pct_idx = rest.find('%')?;
    let num_str = rest[..pct_idx].trim();
    num_str.parse::<u8>().ok().map(|v| v.min(100))
}

pub fn pull_lemonade_model_cli<F>(model_id: &str, mut on_progress: F) -> Result<String, String>
where
    F: FnMut(u8, String),
{
    let safe_id = validate_model_id(model_id)?;
    let cli = resolve_lemonade_cli();
    let mut cmd = Command::new(&cli);
    cmd.arg("pull")
        .arg(&safe_id)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    on_progress(1, format!("Starting download for {safe_id}..."));

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start lemonade CLI ({}): {e}", cli.display()))?;

    let mut last_line = String::new();
    let mut last_pct: u8 = 1;
    if let Some(stdout) = child.stdout.take() {
        let mut reader = BufReader::new(stdout);
        let mut buf = [0u8; 512];
        let mut line_acc = String::new();

        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            let chunk = String::from_utf8_lossy(&buf[..n]);
            for ch in chunk.chars() {
                if ch == '\r' || ch == '\n' {
                    let trimmed = line_acc.trim();
                    if !trimmed.is_empty() {
                        last_line = trimmed.to_string();
                        if let Some(pct) = parse_progress_pct(trimmed) {
                            if pct != last_pct {
                                last_pct = pct;
                                on_progress(pct, trimmed.to_string());
                            }
                        } else {
                            on_progress(last_pct, trimmed.to_string());
                        }
                    }
                    line_acc.clear();
                } else {
                    line_acc.push(ch);
                }
            }
        }
        let trimmed = line_acc.trim();
        if !trimmed.is_empty() {
            last_line = trimmed.to_string();
        }
    }

    let stderr_text = child
        .stderr
        .take()
        .map(|mut s| {
            let mut txt = String::new();
            let _ = s.read_to_string(&mut txt);
            txt
        })
        .unwrap_or_default();

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for lemonade pull: {e}"))?;

    if !status.success() {
        let detail = if !stderr_text.trim().is_empty() {
            stderr_text.trim().to_string()
        } else if !last_line.is_empty() {
            last_line
        } else {
            format!("Exit code {status}")
        };
        return Err(format!("Download failed for {safe_id}: {detail}"));
    }

    on_progress(100, format!("Downloaded {safe_id} successfully."));
    Ok(format!("Model '{safe_id}' downloaded and ready."))
}

pub fn delete_lemonade_model_cli(model_id: &str) -> Result<String, String> {
    let safe_id = validate_model_id(model_id)?;
    let cli = resolve_lemonade_cli();
    let mut cmd = Command::new(&cli);
    cmd.arg("delete").arg(&safe_id);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to start lemonade CLI ({}): {e}", cli.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if !stderr.trim().is_empty() {
            stderr.trim()
        } else if !stdout.trim().is_empty() {
            stdout.trim()
        } else {
            "Unknown error"
        };
        return Err(format!("Delete failed for {safe_id}: {detail}"));
    }

    Ok(format!("Deleted '{safe_id}' to free disk space."))
}

pub fn load_ai_settings(conn: &Connection) -> Result<AiSettingsView, String> {
    conn.query_row(
        "SELECT active_engine, local_endpoint, local_agent_id, cloud_provider, cloud_model, api_token, updated_at
         FROM ai_settings WHERE id = 1",
        [],
        |r| {
            let token_opt: Option<String> = r.get(5)?;
            let (has_token, dots) = match token_opt {
                Some(ref t) if !t.trim().is_empty() => {
                    let count = t.trim().chars().count().clamp(8, 24);
                    (true, "•".repeat(count))
                }
                _ => (false, String::new()),
            };
            Ok(AiSettingsView {
                active_engine: r.get(0)?,
                local_endpoint: r.get(1)?,
                local_agent_id: r.get(2)?,
                cloud_provider: r.get(3)?,
                cloud_model: r.get(4)?,
                has_api_token: has_token,
                masked_token_dots: dots,
                updated_at: r.get(6)?,
            })
        },
    )
    .map_err(|e| format!("Failed to load AI settings: {e}"))
}

pub fn save_ai_settings(
    conn: &Connection,
    input: &SaveAiSettingsInput,
) -> Result<AiSettingsView, String> {
    let endpoint = input.local_endpoint.trim();
    if endpoint.is_empty() {
        return Err("Local endpoint URL cannot be empty.".to_string());
    }

    conn.execute(
        "UPDATE ai_settings
         SET active_engine = ?1, local_endpoint = ?2, local_agent_id = ?3,
             cloud_provider = ?4, cloud_model = ?5, updated_at = CURRENT_TIMESTAMP
         WHERE id = 1",
        params![
            input.active_engine.trim(),
            endpoint,
            input.local_agent_id.trim(),
            input.cloud_provider.trim(),
            input.cloud_model.trim()
        ],
    )
    .map_err(|e| format!("Failed to update AI settings: {e}"))?;

    if input.clear_api_token {
        conn.execute(
            "UPDATE ai_settings SET api_token = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = 1",
            [],
        )
        .map_err(|e| format!("Failed to clear API token: {e}"))?;
    } else if let Some(ref tok) = input.new_api_token {
        let trimmed = tok.trim();
        if !trimmed.is_empty() {
            conn.execute(
                "UPDATE ai_settings SET api_token = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = 1",
                params![trimmed],
            )
            .map_err(|e| format!("Failed to save API token: {e}"))?;
        }
    }

    load_ai_settings(conn)
}

/// Fast pure-Rust TCP HTTP probe for OpenAI-compatible local Lemonade Server (`/v1/models`).
pub fn probe_lemonade_server(endpoint: &str) -> LemonadeProbeResult {
    let trimmed = endpoint.trim().trim_end_matches('/');
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .unwrap_or(trimmed);

    let (host_port, base_path) = match without_scheme.find('/') {
        Some(idx) => (&without_scheme[..idx], &without_scheme[idx..]),
        None => (without_scheme, "/v1"),
    };
    let addr_str = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:13305")
    };
    let models_path = format!("{}/models", base_path.trim_end_matches('/'));

    let sock_addr = match addr_str.to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => {
            return LemonadeProbeResult {
                online: false,
                endpoint: trimmed.to_string(),
                models: vec![],
                message: format!("Could not resolve host '{addr_str}'."),
            };
        }
    };

    let mut stream = match TcpStream::connect_timeout(&sock_addr, Duration::from_secs(2)) {
        Ok(s) => s,
        Err(_) => {
            return LemonadeProbeResult {
                online: false,
                endpoint: trimmed.to_string(),
                models: vec![],
                message: format!(
                    "Lemonade Server not detected at {trimmed}. Install lemonade.msi from lemonade-server.ai or run 'lemonade serve'."
                ),
            };
        }
    };

    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let req = format!(
        "GET {models_path} HTTP/1.1\r\nHost: {addr_str}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return LemonadeProbeResult {
            online: false,
            endpoint: trimmed.to_string(),
            models: vec![],
            message: format!("Failed to send HTTP request to {trimmed}."),
        };
    }

    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);

    let status_ok = resp.lines().next().map(|l| l.contains("200")).unwrap_or(false);
    let body = resp.split("\r\n\r\n").nth(1).unwrap_or("");
    let mut models = Vec::new();
    if status_ok {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
            if let Some(arr) = json.get("data").and_then(|d| d.as_array()) {
                for item in arr {
                    if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                        models.push(id.to_string());
                    }
                }
            }
        }
        return LemonadeProbeResult {
            online: true,
            endpoint: trimmed.to_string(),
            message: format!(
                "Connected to Lemonade Server ({} model(s) loaded).",
                models.len()
            ),
            models,
        };
    }

    LemonadeProbeResult {
        online: false,
        endpoint: trimmed.to_string(),
        models: vec![],
        message: format!("Endpoint {trimmed} responded unexpectedly (not HTTP 200)."),
    }
}
