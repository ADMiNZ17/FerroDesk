use super::{extract_openai_model_ids, http_get_local, AiBackendAdapter, FrameworkProbeResult};

const DEFAULT_OPENVINO_ENDPOINT: &str = "http://127.0.0.1:8000";
const OPENVINO_AUTO_DEVICE: &str = "AUTO:NPU,GPU,CPU";

pub struct OpenVinoAdapter;

fn origin_without_version(endpoint: &str) -> String {
    let trimmed = endpoint.trim().trim_end_matches('/');
    trimmed
        .strip_suffix("/v3")
        .or_else(|| trimmed.strip_suffix("/v1"))
        .unwrap_or(trimmed)
        .trim_end_matches('/')
        .to_string()
}

fn extract_ovms_config_models(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(body) {
        for (model_name, _) in map {
            if !model_name.trim().is_empty() {
                out.push(model_name);
            }
        }
    }
    out
}

impl AiBackendAdapter for OpenVinoAdapter {
    fn framework_id(&self) -> &'static str {
        "OPENVINO_INTEL"
    }

    fn default_endpoint(&self) -> &'static str {
        DEFAULT_OPENVINO_ENDPOINT
    }

    fn list_models(&self, endpoint: Option<&str>) -> Result<Vec<String>, String> {
        let target = endpoint
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_OPENVINO_ENDPOINT);
        let origin = origin_without_version(target);

        // 1. OpenVINO Model Server OpenAI-compatible v3 endpoint
        if let Ok((200, body)) = http_get_local(&origin, "/v3/models", 8000, 1800) {
            return Ok(extract_openai_model_ids(&body));
        }

        // 2. Standard OpenAI-compatible /v1/models (OpenVINO GenAI server)
        if let Ok((200, body)) = http_get_local(&origin, "/v1/models", 8000, 1800) {
            return Ok(extract_openai_model_ids(&body));
        }

        // 3. OVMS /v1/config status endpoint
        if let Ok((200, body)) = http_get_local(&origin, "/v1/config", 8000, 1800) {
            return Ok(extract_ovms_config_models(&body));
        }

        Err(format!(
            "OpenVINO Model Server / GenAI endpoint not reachable at {target}."
        ))
    }

    fn probe(&self, endpoint: Option<&str>) -> FrameworkProbeResult {
        let target = endpoint
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_OPENVINO_ENDPOINT)
            .to_string();

        match self.list_models(Some(&target)) {
            Ok(models) => FrameworkProbeResult {
                framework: self.framework_id().to_string(),
                compiled: true,
                online: true,
                endpoint: target,
                active_device: format!("Intel OpenVINO ({OPENVINO_AUTO_DEVICE})"),
                message: format!(
                    "OpenVINO inference server online ({} model(s) ready, device target {OPENVINO_AUTO_DEVICE}).",
                    models.len()
                ),
                models,
            },
            Err(_) => FrameworkProbeResult {
                framework: self.framework_id().to_string(),
                compiled: true,
                online: false,
                endpoint: target.clone(),
                active_device: format!("Intel OpenVINO ({OPENVINO_AUTO_DEVICE} — Offline)"),
                models: vec![],
                message: format!(
                    "OpenVINO server not detected at {target}. Start OpenVINO Model Server (OVMS) or OpenVINO GenAI server targeting {OPENVINO_AUTO_DEVICE}."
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
