use super::{extract_openai_model_ids, http_get_local, AiBackendAdapter, FrameworkProbeResult};
use std::process::Command;

const DEFAULT_CUDA_ENDPOINT: &str = "http://127.0.0.1:11434";
const SECONDARY_CUDA_ENDPOINT: &str = "http://127.0.0.1:13305";

pub struct CudaAdapter;

fn probe_nvidia_smi_summary() -> Option<String> {
    let candidates = [
        "nvidia-smi",
        r"C:\Windows\System32\nvidia-smi.exe",
        r"C:\Program Files\NVIDIA Corporation\NVSMI\nvidia-smi.exe",
    ];
    for bin in candidates {
        let mut cmd = Command::new(bin);
        cmd.args([
            "--query-gpu=name,memory.total,memory.free",
            "--format=csv,noheader,nounits",
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                if let Some(first) = text.lines().next() {
                    let parts: Vec<&str> = first.split(',').map(|s| s.trim()).collect();
                    if parts.len() >= 3 {
                        return Some(format!(
                            "{} ({} MB total / {} MB free VRAM)",
                            parts[0], parts[1], parts[2]
                        ));
                    } else if !parts.is_empty() && !parts[0].is_empty() {
                        return Some(parts[0].to_string());
                    }
                }
            }
        }
    }
    None
}

fn extract_ollama_tags(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(arr) = json.get("models").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(name) = item
                    .get("name")
                    .or_else(|| item.get("model"))
                    .and_then(|v| v.as_str())
                {
                    if !name.trim().is_empty() {
                        out.push(name.to_string());
                    }
                }
            }
        }
    }
    out
}

fn origin_without_api(endpoint: &str) -> String {
    let trimmed = endpoint.trim().trim_end_matches('/');
    trimmed
        .strip_suffix("/v1")
        .or_else(|| trimmed.strip_suffix("/api"))
        .unwrap_or(trimmed)
        .trim_end_matches('/')
        .to_string()
}

fn probe_cuda_origin(origin: &str, default_port: u16) -> Option<Vec<String>> {
    // 1. Ollama native /api/tags
    if let Ok((200, body)) = http_get_local(origin, "/api/tags", default_port, 1200) {
        return Some(extract_ollama_tags(&body));
    }
    // 2. OpenAI-compatible /v1/models (llama-server CUDA, Ollama OpenAI shim, or local :13305 server)
    if let Ok((200, body)) = http_get_local(origin, "/v1/models", default_port, 1200) {
        return Some(extract_openai_model_ids(&body));
    }
    None
}

impl AiBackendAdapter for CudaAdapter {
    fn framework_id(&self) -> &'static str {
        "CUDA_NVIDIA"
    }

    fn default_endpoint(&self) -> &'static str {
        DEFAULT_CUDA_ENDPOINT
    }

    fn list_models(&self, endpoint: Option<&str>) -> Result<Vec<String>, String> {
        let explicit = endpoint.map(|s| s.trim()).filter(|s| !s.is_empty());
        let target = explicit.unwrap_or(DEFAULT_CUDA_ENDPOINT);
        let origin = origin_without_api(target);

        if let Some(models) = probe_cuda_origin(&origin, 11434) {
            return Ok(models);
        }

        // If no explicit custom endpoint was supplied, also check OpenAI-compatible :13305
        if explicit.is_none() {
            if let Some(models) = probe_cuda_origin(SECONDARY_CUDA_ENDPOINT, 13305) {
                return Ok(models);
            }
        }

        Err(format!(
            "No Ollama (:11434) or CUDA OpenAI-compatible server (:13305) responded at {target}."
        ))
    }

    fn probe(&self, endpoint: Option<&str>) -> FrameworkProbeResult {
        let explicit = endpoint.map(|s| s.trim()).filter(|s| !s.is_empty());
        let primary_target = explicit.unwrap_or(DEFAULT_CUDA_ENDPOINT).to_string();
        let primary_origin = origin_without_api(&primary_target);

        let gpu_label = probe_nvidia_smi_summary();
        let active_device = gpu_label
            .clone()
            .unwrap_or_else(|| "NVIDIA CUDA GPU (nvidia-smi not found)".to_string());

        let found = probe_cuda_origin(&primary_origin, 11434)
            .map(|models| (primary_target.clone(), models))
            .or_else(|| {
                if explicit.is_none() {
                    probe_cuda_origin(SECONDARY_CUDA_ENDPOINT, 13305)
                        .map(|models| (format!("{SECONDARY_CUDA_ENDPOINT}/v1"), models))
                } else {
                    None
                }
            });

        match found {
            Some((resolved_endpoint, models)) => FrameworkProbeResult {
                framework: self.framework_id().to_string(),
                compiled: true,
                online: true,
                endpoint: resolved_endpoint,
                active_device,
                message: format!(
                    "CUDA local inference server online ({} model(s) available).",
                    models.len()
                ),
                models,
            },
            None => {
                let msg = if gpu_label.is_some() {
                    format!(
                        "NVIDIA GPU detected, but local CUDA server is offline at {primary_target} (and :13305). Start Ollama ('ollama serve') or llama-server with CUDA."
                    )
                } else {
                    format!(
                        "NVIDIA CUDA runtime/server not detected at {primary_target}. Install NVIDIA drivers + Ollama or CUDA llama-server."
                    )
                };
                FrameworkProbeResult {
                    framework: self.framework_id().to_string(),
                    compiled: true,
                    online: false,
                    endpoint: primary_target,
                    active_device,
                    models: vec![],
                    message: msg,
                }
            }
        }
    }

    fn health_summary(&self, endpoint: Option<&str>) -> String {
        let r = self.probe(endpoint);
        format!(
            "[{}] {} — {} ({})",
            r.framework,
            if r.online { "ONLINE" } else { "OFFLINE" },
            r.active_device,
            r.message
        )
    }
}
