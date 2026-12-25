use super::{extract_openai_model_ids, http_get_local, AiBackendAdapter, FrameworkProbeResult};

const DEFAULT_LEMONADE_ENDPOINT: &str = "http://127.0.0.1:13305/v1";
const NPU_WORKER_ORIGIN: &str = "http://127.0.0.1:13306";

pub struct LemonadeAdapter;

fn probe_npu_worker_13306() -> Option<String> {
    let (status, body) = http_get_local(NPU_WORKER_ORIGIN, "/health", 13306, 700).ok()?;
    if status != 200 {
        return None;
    }
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
        let provider = json
            .get("provider")
            .and_then(|v| v.as_str())
            .unwrap_or("ONNX Worker");
        let npu_hw = json
            .get("npu_hardware_active")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if npu_hw {
            return Some(format!("AMD XDNA NPU ({provider})"));
        }
        return Some(format!("NPU Worker ({provider})"));
    }
    Some("NPU Worker (:13306)".to_string())
}

fn origin_without_v1(endpoint: &str) -> String {
    let trimmed = endpoint.trim().trim_end_matches('/');
    trimmed
        .strip_suffix("/api/v1")
        .or_else(|| trimmed.strip_suffix("/v1"))
        .unwrap_or(trimmed)
        .trim_end_matches('/')
        .to_string()
}

impl AiBackendAdapter for LemonadeAdapter {
    fn framework_id(&self) -> &'static str {
        "LEMONADE_AMD"
    }

    fn default_endpoint(&self) -> &'static str {
        DEFAULT_LEMONADE_ENDPOINT
    }

    fn list_models(&self, endpoint: Option<&str>) -> Result<Vec<String>, String> {
        let target = endpoint
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_LEMONADE_ENDPOINT);
        let origin = origin_without_v1(target);

        for path in ["/v1/models", "/api/v1/models"] {
            if let Ok((200, body)) = http_get_local(&origin, path, 13305, 1800) {
                return Ok(extract_openai_model_ids(&body));
            }
        }
        Err(format!("Lemonade Server not reachable at {target}."))
    }

    fn probe(&self, endpoint: Option<&str>) -> FrameworkProbeResult {
        let target = endpoint
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_LEMONADE_ENDPOINT)
            .to_string();

        let llm_models = self.list_models(Some(&target));
        let npu_info = probe_npu_worker_13306();

        match (llm_models, npu_info) {
            (Ok(models), Some(npu_label)) => FrameworkProbeResult {
                framework: self.framework_id().to_string(),
                compiled: true,
                online: true,
                endpoint: target,
                active_device: format!("AMD Radeon iGPU (Lemonade :13305) + {npu_label}"),
                message: format!(
                    "Lemonade Server online ({} model(s)) + {npu_label} ready on port 13306.",
                    models.len()
                ),
                models,
            },
            (Ok(models), None) => FrameworkProbeResult {
                framework: self.framework_id().to_string(),
                compiled: true,
                online: true,
                endpoint: target,
                active_device: "AMD Radeon iGPU (Lemonade :13305)".to_string(),
                message: format!(
                    "Lemonade Server online ({} model(s) loaded). Optional NPU worker (:13306) offline.",
                    models.len()
                ),
                models,
            },
            (Err(_), Some(npu_label)) => FrameworkProbeResult {
                framework: self.framework_id().to_string(),
                compiled: true,
                online: true,
                endpoint: NPU_WORKER_ORIGIN.to_string(),
                active_device: npu_label.clone(),
                models: vec!["multilingual-e5-small (INT8 ONNX)".to_string()],
                message: format!(
                    "{npu_label} online on :13306. Start Lemonade Server (:13305) for generative chat LLMs."
                ),
            },
            (Err(_), None) => FrameworkProbeResult {
                framework: self.framework_id().to_string(),
                compiled: true,
                online: false,
                endpoint: target.clone(),
                active_device: "AMD Lemonade / Ryzen AI (Offline)".to_string(),
                models: vec![],
                message: format!(
                    "Lemonade Server (:13305) and NPU worker (:13306) not detected at {target}. Install Lemonade Server or launch 'lemonade serve'."
                ),
            },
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
