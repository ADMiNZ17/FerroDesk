use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

#[cfg(feature = "ai-cuda")]
pub mod cuda;
#[cfg(feature = "ai-lemonade")]
pub mod lemonade;
#[cfg(feature = "ai-openvino")]
pub mod openvino;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FrameworkProbeResult {
    pub framework: String,
    pub compiled: bool,
    pub online: bool,
    pub endpoint: String,
    pub active_device: String,
    pub models: Vec<String>,
    pub message: String,
}

/// Alias matching the FerroDesk v0.1.0 modular AI backend contract.
#[allow(dead_code)]
pub type AiFrameworkStatus = FrameworkProbeResult;

#[allow(dead_code)]
pub trait AiBackendAdapter: Send + Sync {
    fn framework_id(&self) -> &'static str;
    fn default_endpoint(&self) -> &'static str;
    fn probe(&self, endpoint: Option<&str>) -> FrameworkProbeResult;
    fn list_models(&self, endpoint: Option<&str>) -> Result<Vec<String>, String>;
    fn health_summary(&self, endpoint: Option<&str>) -> String;
}

/// Returns the list of AI backend Cargo feature flags compiled into this binary.
pub fn enabled_features() -> Vec<String> {
    #[allow(unused_mut)]
    let mut features = Vec::new();
    #[cfg(feature = "ai-lemonade")]
    features.push("ai-lemonade".to_string());
    #[cfg(feature = "ai-cuda")]
    features.push("ai-cuda".to_string());
    #[cfg(feature = "ai-openvino")]
    features.push("ai-openvino".to_string());
    features
}

/// Returns the canonical AI framework identifiers compiled into this binary.
#[allow(dead_code)]
pub fn compiled_frameworks() -> Vec<&'static str> {
    let mut frameworks = Vec::new();
    #[cfg(feature = "ai-lemonade")]
    frameworks.push("LEMONADE_AMD");
    #[cfg(feature = "ai-cuda")]
    frameworks.push("CUDA_NVIDIA");
    #[cfg(feature = "ai-openvino")]
    frameworks.push("OPENVINO_INTEL");
    frameworks.push("CLOUD_ONLY");
    frameworks
}

pub fn normalize_framework_id(framework: &str) -> String {
    match framework.trim().to_uppercase().as_str() {
        "LEMONADE_AMD" | "LEMONADE" | "AMD" | "RYZEN_AI" | "IGPU_780M" | "NPU_XDNA1" => {
            "LEMONADE_AMD".to_string()
        }
        "CUDA_NVIDIA" | "CUDA" | "NVIDIA" | "OLLAMA" => "CUDA_NVIDIA".to_string(),
        "OPENVINO_INTEL" | "OPENVINO" | "INTEL" => "OPENVINO_INTEL".to_string(),
        "CLOUD_ONLY" | "CLOUD" | "CLOUD_API" => "CLOUD_ONLY".to_string(),
        other => other.to_string(),
    }
}

/// Instantiates a boxed `AiBackendAdapter` for the requested framework when enabled at compile time.
pub fn build_adapter(framework: &str) -> Option<Box<dyn AiBackendAdapter>> {
    match normalize_framework_id(framework).as_str() {
        #[cfg(feature = "ai-lemonade")]
        "LEMONADE_AMD" => Some(Box::new(lemonade::LemonadeAdapter)),
        #[cfg(feature = "ai-cuda")]
        "CUDA_NVIDIA" => Some(Box::new(cuda::CudaAdapter)),
        #[cfg(feature = "ai-openvino")]
        "OPENVINO_INTEL" => Some(Box::new(openvino::OpenVinoAdapter)),
        _ => None,
    }
}

/// Convenience probe using the framework's default local endpoint.
#[allow(dead_code)]
pub fn probe_framework(id: &str) -> AiFrameworkStatus {
    probe_ai_framework(id, None)
}

/// Probes the selected AI framework (feature-gated) and returns a unified `AiFrameworkStatus`.
pub fn probe_ai_framework(framework: &str, endpoint: Option<&str>) -> FrameworkProbeResult {
    let canonical = normalize_framework_id(framework);
    if canonical == "CLOUD_ONLY" {
        return FrameworkProbeResult {
            framework: "CLOUD_ONLY".to_string(),
            compiled: true,
            online: true,
            endpoint: endpoint
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "cloud://api".to_string()),
            active_device: "Cloud API (0% Local GPU/NPU)".to_string(),
            models: vec![
                "gemini-2.5-flash".to_string(),
                "gpt-4o-mini".to_string(),
            ],
            message: "Cloud-only mode active. Configure your Gemini or OpenAI API key in Analytics & AI settings."
                .to_string(),
        };
    }

    if let Some(adapter) = build_adapter(&canonical) {
        return adapter.probe(endpoint);
    }

    let required_feature = match canonical.as_str() {
        "LEMONADE_AMD" => Some("ai-lemonade"),
        "CUDA_NVIDIA" => Some("ai-cuda"),
        "OPENVINO_INTEL" => Some("ai-openvino"),
        _ => None,
    };

    let msg = match required_feature {
        Some(feat) => format!(
            "Backend '{canonical}' is not enabled in this build (compile with Cargo feature '{feat}' or 'ai-all')."
        ),
        None => format!("Unknown AI framework '{framework}'."),
    };

    FrameworkProbeResult {
        framework: canonical,
        compiled: false,
        online: false,
        endpoint: endpoint.unwrap_or("").trim().to_string(),
        active_device: "Unavailable".to_string(),
        models: vec![],
        message: msg,
    }
}

/// Lightweight pure-Rust synchronous HTTP/1.0 GET helper for probing local AI endpoints
/// (`127.0.0.1` / `localhost`) without blocking an async executor.
#[allow(dead_code)]
pub(crate) fn http_get_local(
    base_url: &str,
    path: &str,
    default_port: u16,
    timeout_ms: u64,
) -> Result<(u16, String), String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .unwrap_or(trimmed);

    let (host_port, base_path) = match without_scheme.find('/') {
        Some(idx) => (&without_scheme[..idx], &without_scheme[idx..]),
        None => (without_scheme, ""),
    };

    let addr_str = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:{default_port}")
    };

    let req_path = if path.starts_with('/') {
        if !base_path.is_empty() && path.starts_with(base_path) {
            path.to_string()
        } else {
            format!("{}{}", base_path.trim_end_matches('/'), path)
        }
    } else {
        format!("{}/{}", base_path.trim_end_matches('/'), path)
    };

    let sock_addr = addr_str
        .to_socket_addrs()
        .ok()
        .and_then(|mut it| it.next())
        .ok_or_else(|| format!("Could not resolve host '{addr_str}'."))?;

    let timeout = Duration::from_millis(timeout_ms);
    let mut stream = TcpStream::connect_timeout(&sock_addr, timeout)
        .map_err(|e| format!("Could not connect to {addr_str}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {req_path} HTTP/1.0\r\nHost: {addr_str}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("Failed writing HTTP request to {addr_str}: {e}"))?;

    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);

    let status_code = raw
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);

    let body = raw
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .or_else(|| raw.split_once("\n\n").map(|(_, b)| b.to_string()))
        .unwrap_or_default();

    Ok((status_code, body))
}

#[allow(dead_code)]
pub(crate) fn extract_openai_model_ids(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                    if !id.trim().is_empty() {
                        out.push(id.to_string());
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_enabled_features_compiled_frameworks_and_adapter_factory() {
        let feats = enabled_features();
        let compiled = compiled_frameworks();
        assert!(compiled.contains(&"CLOUD_ONLY"));

        #[cfg(feature = "ai-lemonade")]
        {
            assert!(feats.contains(&"ai-lemonade".to_string()));
            assert!(compiled.contains(&"LEMONADE_AMD"));
            let adapter = build_adapter("LEMONADE_AMD").expect("ai-lemonade adapter must build");
            assert_eq!(adapter.framework_id(), "LEMONADE_AMD");
            assert!(adapter.default_endpoint().contains("13305"));
            assert!(build_adapter("lemonade").is_some());
        }
        #[cfg(not(feature = "ai-lemonade"))]
        {
            assert!(!feats.contains(&"ai-lemonade".to_string()));
            assert!(!compiled.contains(&"LEMONADE_AMD"));
            assert!(build_adapter("LEMONADE_AMD").is_none());
            let res = probe_framework("LEMONADE_AMD");
            assert!(!res.compiled);
            assert!(!res.online);
            assert!(res.message.contains("ai-lemonade"));
        }

        #[cfg(feature = "ai-cuda")]
        {
            assert!(feats.contains(&"ai-cuda".to_string()));
            assert!(compiled.contains(&"CUDA_NVIDIA"));
            let adapter = build_adapter("CUDA_NVIDIA").expect("ai-cuda adapter must build");
            assert_eq!(adapter.framework_id(), "CUDA_NVIDIA");
            assert!(adapter.default_endpoint().contains("11434"));
        }
        #[cfg(not(feature = "ai-cuda"))]
        {
            assert!(!feats.contains(&"ai-cuda".to_string()));
            assert!(!compiled.contains(&"CUDA_NVIDIA"));
            assert!(build_adapter("CUDA_NVIDIA").is_none());
            let res = probe_framework("CUDA_NVIDIA");
            assert!(!res.compiled);
            assert!(!res.online);
            assert!(res.message.contains("ai-cuda"));
        }

        #[cfg(feature = "ai-openvino")]
        {
            assert!(feats.contains(&"ai-openvino".to_string()));
            assert!(compiled.contains(&"OPENVINO_INTEL"));
            let adapter = build_adapter("OPENVINO_INTEL").expect("ai-openvino adapter must build");
            assert_eq!(adapter.framework_id(), "OPENVINO_INTEL");
            assert!(adapter.default_endpoint().contains("8000"));
        }
        #[cfg(not(feature = "ai-openvino"))]
        {
            assert!(!feats.contains(&"ai-openvino".to_string()));
            assert!(!compiled.contains(&"OPENVINO_INTEL"));
            assert!(build_adapter("OPENVINO_INTEL").is_none());
            let res = probe_framework("OPENVINO_INTEL");
            assert!(!res.compiled);
            assert!(!res.online);
            assert!(res.message.contains("ai-openvino"));
        }

        let cloud = probe_framework("CLOUD_ONLY");
        assert!(cloud.compiled);
        assert!(cloud.online);
        assert_eq!(cloud.framework, "CLOUD_ONLY");

        let unknown = probe_framework("NONEXISTENT_ENGINE");
        assert!(!unknown.compiled);
        assert!(!unknown.online);
    }
}
