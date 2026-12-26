use crate::ai::{LemonadeModelProgressEvent, LemonadeModelStatus, LemonadeProbeResult};
use crate::chatbot::normalize_lemonade_model_id;
use crate::npu::{
    synthesize_deliberative_npu_reply, DeliberationResponse, NpuBenchmarkResult,
    NpuCategorySuggestion, NpuStatusInfo,
};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use zip::ZipArchive;

pub const DEFAULT_CUDA_LLAMA_ENDPOINT: &str = "http://127.0.0.1:13305/v1";
const LLAMA_SERVER_HOST: &str = "127.0.0.1";
const LLAMA_SERVER_PORT: u16 = 13305;
const OLLAMA_BASE_URL: &str = "http://127.0.0.1:11434";
const CUDA_WORKER_BASE_URL: &str = "http://127.0.0.1:13306";
const GITHUB_LLAMA_RELEASES_URL: &str =
    "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=10";
const FERRODESK_USER_AGENT: &str = "FerroDesk";

/// Pure dual-framework routing predicate:
/// - `ai-lemonade`-only build -> always `false`
/// - `ai-cuda`-only build -> always `true`
/// - Dual-framework (`ai-lemonade,ai-cuda`) or `ai-all` -> `true` iff `active_framework == "CUDA_NVIDIA"`
pub fn is_cuda_framework_active_for(active_framework: &str, enabled_features: &[String]) -> bool {
    let has_cuda = enabled_features
        .iter()
        .any(|f| f.eq_ignore_ascii_case("ai-cuda"));
    if !has_cuda {
        return false;
    }
    let has_lemonade = enabled_features
        .iter()
        .any(|f| f.eq_ignore_ascii_case("ai-lemonade"));
    if !has_lemonade {
        return true;
    }
    active_framework.trim().eq_ignore_ascii_case("CUDA_NVIDIA")
}

/// Evaluates whether local AI commands should route to `cuda_runtime` vs AMD Lemonade / NPU.
pub fn is_cuda_framework_active() -> bool {
    let enabled = crate::ai_backends::enabled_features();
    let active = crate::workspace::get_bootstrap_status()
        .map(|st| st.active_ai_framework)
        .unwrap_or_default();
    is_cuda_framework_active_for(&active, &enabled)
}

#[derive(Clone, Debug)]
pub struct CudaGgufSpec {
    pub model_id: &'static str,
    pub filename: &'static str,
    pub download_url: &'static str,
    pub approx_size_gb: f64,
}

/// Verified public Hugging Face GGUF URLs (Q4_K_M) for all 6 models in `LOCAL_AGENT_PROFILES`.
pub const CUDA_GGUF_MODELS: &[CudaGgufSpec] = &[
    CudaGgufSpec {
        model_id: "Qwen3-4B-Instruct-2507-GGUF",
        filename: "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/main/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        approx_size_gb: 2.33,
    },
    CudaGgufSpec {
        model_id: "Qwen3-8B-GGUF",
        filename: "Qwen3-8B-Q4_K_M.gguf",
        download_url: "https://huggingface.co/Qwen/Qwen3-8B-GGUF/resolve/main/Qwen3-8B-Q4_K_M.gguf",
        approx_size_gb: 4.68,
    },
    CudaGgufSpec {
        model_id: "Llama-3.2-3B-Instruct-GGUF",
        filename: "Llama-3.2-3B-Instruct-Q4_K_M.gguf",
        download_url: "https://huggingface.co/bartowski/Llama-3.2-3B-Instruct-GGUF/resolve/main/Llama-3.2-3B-Instruct-Q4_K_M.gguf",
        approx_size_gb: 1.88,
    },
    CudaGgufSpec {
        model_id: "Phi-4-mini-instruct-GGUF",
        filename: "Phi-4-mini-instruct-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/Phi-4-mini-instruct-GGUF/resolve/main/Phi-4-mini-instruct-Q4_K_M.gguf",
        approx_size_gb: 2.32,
    },
    CudaGgufSpec {
        model_id: "Gemma-3-4b-it-GGUF",
        filename: "gemma-3-4b-it-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/gemma-3-4b-it-GGUF/resolve/main/gemma-3-4b-it-Q4_K_M.gguf",
        approx_size_gb: 2.32,
    },
    CudaGgufSpec {
        model_id: "DeepSeek-Qwen3-8B-GGUF",
        filename: "DeepSeek-R1-0528-Qwen3-8B-Q4_K_M.gguf",
        download_url: "https://huggingface.co/unsloth/DeepSeek-R1-0528-Qwen3-8B-GGUF/resolve/main/DeepSeek-R1-0528-Qwen3-8B-Q4_K_M.gguf",
        approx_size_gb: 4.68,
    },
];

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CudaRuntimeStatus {
    pub llama_server_installed: bool,
    pub llama_server_path: String,
    pub llama_server_running: bool,
    pub running_model_id: Option<String>,
    pub endpoint: String,
    pub models_dir: String,
    pub cuda_worker_venv_ready: bool,
    pub cuda_worker_online: bool,
    pub cuda_worker_provider: String,
    pub gpu_name: String,
    pub vram_total_mb: u64,
    pub vram_free_mb: u64,
    pub message: String,
}

struct ManagedLlamaServer {
    child: Child,
    model_id: String,
}

#[derive(Default)]
struct ManagedProcesses {
    llama_server: Option<ManagedLlamaServer>,
    cuda_worker: Option<Child>,
}

static MANAGED_PROCESSES: OnceLock<Mutex<ManagedProcesses>> = OnceLock::new();

fn process_registry() -> &'static Mutex<ManagedProcesses> {
    MANAGED_PROCESSES.get_or_init(|| Mutex::new(ManagedProcesses::default()))
}

fn is_under_program_files(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_lowercase();
    lower.contains("\\program files\\") || lower.contains("\\program files (x86)\\")
}

/// Binary directory for CUDA `llama-server.exe` & CUDA runtime DLLs:
/// `%LOCALAPPDATA%\FerroDesk\bin\llama-cuda` (fallback `<exe_dir>\bin\llama-cuda`, never Program Files).
pub fn cuda_bin_dir() -> PathBuf {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let trimmed = local_app.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("FerroDesk")
                .join("bin")
                .join("llama-cuda");
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if !is_under_program_files(dir) {
                return dir.join("bin").join("llama-cuda");
            }
        }
    }
    std::env::temp_dir()
        .join("FerroDesk")
        .join("bin")
        .join("llama-cuda")
}

/// Models directory for downloaded `.gguf` weights:
/// `%LOCALAPPDATA%\FerroDesk\models\gguf` (fallback `<workspace>\models\gguf`).
pub fn cuda_models_dir() -> PathBuf {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let trimmed = local_app.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("FerroDesk")
                .join("models")
                .join("gguf");
        }
    }
    crate::workspace::resolve_ssm_root()
        .join("models")
        .join("gguf")
}

pub fn lookup_cuda_gguf_spec(model_id: &str) -> Option<&'static CudaGgufSpec> {
    let normalized = normalize_lemonade_model_id(model_id.trim());
    CUDA_GGUF_MODELS
        .iter()
        .find(|s| s.model_id.eq_ignore_ascii_case(normalized))
}

fn bytes_to_gb_rounded(bytes: u64) -> f64 {
    let gb = (bytes as f64) / (1024.0 * 1024.0 * 1024.0);
    (gb * 100.0).round() / 100.0
}

pub fn find_downloaded_gguf_in_dir(dir: &Path, model_id: &str) -> Option<PathBuf> {
    let normalized = normalize_lemonade_model_id(model_id.trim());
    if let Some(spec) = lookup_cuda_gguf_spec(normalized) {
        let direct = dir.join(spec.filename);
        if direct.is_file() {
            return Some(direct);
        }
    }

    let exact_id_gguf = dir.join(format!("{normalized}.gguf"));
    if exact_id_gguf.is_file() {
        return Some(exact_id_gguf);
    }

    if let Ok(entries) = fs::read_dir(dir) {
        let target_filename = lookup_cuda_gguf_spec(normalized).map(|s| s.filename.to_lowercase());
        let target_id_lower = normalized.to_lowercase();
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|f| f.to_str()) else {
                continue;
            };
            let lower = fname.to_lowercase();
            if !lower.ends_with(".gguf") {
                continue;
            }
            if let Some(ref tf) = target_filename {
                if lower == *tf {
                    return Some(path);
                }
            }
            let stem = lower.trim_end_matches(".gguf");
            if stem == target_id_lower {
                return Some(path);
            }
        }
    }
    None
}

pub fn find_downloaded_gguf(model_id: &str) -> Option<PathBuf> {
    find_downloaded_gguf_in_dir(&cuda_models_dir(), model_id)
}

fn find_exe_on_path(exe_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn find_llama_server_binary() -> Option<PathBuf> {
    let local_bin = cuda_bin_dir().join("llama-server.exe");
    if local_bin.is_file() {
        return Some(local_bin);
    }
    find_exe_on_path("llama-server.exe").or_else(|| find_exe_on_path("llama-server"))
}

pub fn resolve_cuda_worker_dir(ssm_root: &Path) -> PathBuf {
    let primary = ssm_root.join("Automation").join("cuda_worker");
    if primary.join("cuda_server.py").is_file() {
        return primary;
    }

    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent();
        for _ in 0..6 {
            if let Some(dir) = cur {
                let c1 = dir.join("Automation").join("cuda_worker");
                if c1.join("cuda_server.py").is_file() {
                    return c1;
                }
                let c2 = dir.join("cuda_worker");
                if c2.join("cuda_server.py").is_file() {
                    return c2;
                }
                cur = dir.parent();
            } else {
                break;
            }
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        let mut cur: Option<&Path> = Some(cwd.as_path());
        for _ in 0..5 {
            if let Some(dir) = cur {
                let c1 = dir.join("Automation").join("cuda_worker");
                if c1.join("cuda_server.py").is_file() {
                    return c1;
                }
                let c2 = dir.join("cuda_worker");
                if c2.join("cuda_server.py").is_file() {
                    return c2;
                }
                cur = dir.parent();
            } else {
                break;
            }
        }
    }

    primary
}

fn cuda_worker_venv_ready(ssm_root: &Path) -> bool {
    let dir = resolve_cuda_worker_dir(ssm_root);
    dir.join(".venv")
        .join("Scripts")
        .join("python.exe")
        .is_file()
        && dir.join("cuda_server.py").is_file()
}

pub fn query_nvidia_smi_vram() -> (String, u64, u64) {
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
                    if parts.len() >= 3 && !parts[0].is_empty() {
                        let total = parts[1].parse::<u64>().unwrap_or(0);
                        let free = parts[2].parse::<u64>().unwrap_or(0);
                        return (parts[0].to_string(), total, free);
                    }
                }
            }
        }
    }
    (String::new(), 0, 0)
}

fn emit_progress(app: &AppHandle, model_id: &str, status: &str, progress_pct: u8, detail: String) {
    let _ = app.emit(
        "lemonade-model-progress",
        LemonadeModelProgressEvent {
            model_id: model_id.to_string(),
            status: status.to_string(),
            progress_pct,
            detail,
        },
    );
}

fn refresh_managed_llama_state(guard: &mut ManagedProcesses) -> Option<String> {
    if let Some(ref mut proc) = guard.llama_server {
        match proc.child.try_wait() {
            Ok(Some(_)) => {
                guard.llama_server = None;
                return None;
            }
            Ok(None) => return Some(proc.model_id.clone()),
            Err(_) => {
                guard.llama_server = None;
                return None;
            }
        }
    }
    None
}

fn stop_managed_llama_server_locked(guard: &mut ManagedProcesses) {
    if let Some(mut proc) = guard.llama_server.take() {
        let _ = proc.child.kill();
        let _ = proc.child.wait();
    }
}

pub fn stop_managed_llama_server() {
    if let Ok(mut guard) = process_registry().lock() {
        stop_managed_llama_server_locked(&mut guard);
    }
}

/// Cleanly kills all managed child processes (`llama-server.exe` and `cuda_worker`)
/// so 0% VRAM and zero orphan processes remain on FerroDesk exit.
pub fn shutdown_all() {
    if let Ok(mut guard) = process_registry().lock() {
        stop_managed_llama_server_locked(&mut guard);
        if let Some(mut worker) = guard.cuda_worker.take() {
            let _ = worker.kill();
            let _ = worker.wait();
        }
    }
}

fn origin_from_endpoint(endpoint: &str) -> String {
    let trimmed = endpoint.trim().trim_end_matches('/');
    trimmed
        .strip_suffix("/api/v1")
        .or_else(|| trimmed.strip_suffix("/v1"))
        .or_else(|| trimmed.strip_suffix("/api"))
        .unwrap_or(trimmed)
        .trim_end_matches('/')
        .to_string()
}

async fn fetch_openai_models(origin: &str, timeout_ms: u64) -> Option<Vec<String>> {
    let client = Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
        .ok()?;
    let resp = client
        .get(format!("{origin}/v1/models"))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let mut models = Vec::new();
    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                if !id.trim().is_empty() {
                    models.push(id.trim().to_string());
                }
            }
        }
    }
    Some(models)
}

async fn check_llama_health_ok(origin: &str, timeout_ms: u64) -> bool {
    let Ok(client) = Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
    else {
        return false;
    };
    if let Ok(resp) = client.get(format!("{origin}/health")).send().await {
        if resp.status().is_success() {
            return true;
        }
    }
    if let Ok(resp) = client.get(format!("{origin}/v1/models")).send().await {
        if resp.status().is_success() {
            return true;
        }
    }
    false
}

async fn fetch_ollama_models(timeout_ms: u64) -> Option<Vec<String>> {
    let client = Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
        .ok()?;
    let resp = client
        .get(format!("{OLLAMA_BASE_URL}/api/tags"))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let mut models = Vec::new();
    if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(name) = item
                .get("name")
                .or_else(|| item.get("model"))
                .and_then(|v| v.as_str())
            {
                if !name.trim().is_empty() {
                    models.push(name.trim().to_string());
                }
            }
        }
    }
    Some(models)
}

async fn probe_cuda_worker_health(timeout_ms: u64) -> Option<NpuStatusInfo> {
    let client = Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
        .ok()?;
    let resp = client
        .get(format!("{CUDA_WORKER_BASE_URL}/health"))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<NpuStatusInfo>().await.ok()
}

/// Pure directory scanner for local `.gguf` model weights (unit-testable with temp folders).
pub fn scan_gguf_models_in_dir(models_dir: &Path) -> Vec<LemonadeModelStatus> {
    let mut out = Vec::with_capacity(CUDA_GGUF_MODELS.len());
    let mut matched_paths: HashSet<PathBuf> = HashSet::new();

    for spec in CUDA_GGUF_MODELS {
        if let Some(path) = find_downloaded_gguf_in_dir(models_dir, spec.model_id) {
            let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if bytes > 0 {
                matched_paths.insert(path);
                out.push(LemonadeModelStatus {
                    id: spec.model_id.to_string(),
                    downloaded: true,
                    size_gb: bytes_to_gb_rounded(bytes),
                });
                continue;
            }
        }
        out.push(LemonadeModelStatus {
            id: spec.model_id.to_string(),
            downloaded: false,
            size_gb: spec.approx_size_gb,
        });
    }

    // Include any user-placed extra `.gguf` files not already in the 6 standard profiles
    if let Ok(entries) = fs::read_dir(models_dir) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if !path.is_file() || matched_paths.contains(&path) {
                continue;
            }
            let is_gguf = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("gguf"))
                .unwrap_or(false);
            if !is_gguf {
                continue;
            }
            let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if bytes == 0 {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                out.push(LemonadeModelStatus {
                    id: stem.to_string(),
                    downloaded: true,
                    size_gb: bytes_to_gb_rounded(bytes),
                });
            }
        }
    }

    out
}

/// Scans `cuda_models_dir()` for downloaded `.gguf` files and merges any online models
/// reported by `:13305/v1/models` or Ollama `:11434/api/tags`.
pub async fn list_cuda_models(endpoint: &str) -> Vec<LemonadeModelStatus> {
    let models_dir = cuda_models_dir();
    let mut catalog = scan_gguf_models_in_dir(&models_dir);

    let origin = if endpoint.trim().is_empty() {
        format!("http://{LLAMA_SERVER_HOST}:{LLAMA_SERVER_PORT}")
    } else {
        origin_from_endpoint(endpoint)
    };

    let mut online_ids = Vec::new();
    if let Some(models) = fetch_openai_models(&origin, 900).await {
        online_ids.extend(models);
    }
    if origin != format!("http://{LLAMA_SERVER_HOST}:{LLAMA_SERVER_PORT}") {
        if let Some(models) =
            fetch_openai_models(&format!("http://{LLAMA_SERVER_HOST}:{LLAMA_SERVER_PORT}"), 700)
                .await
        {
            online_ids.extend(models);
        }
    }
    if let Some(ollama_models) = fetch_ollama_models(700).await {
        online_ids.extend(ollama_models);
    }

    for online_id in online_ids {
        let normalized = normalize_lemonade_model_id(&online_id);
        if let Some(existing) = catalog
            .iter_mut()
            .find(|m| m.id.eq_ignore_ascii_case(normalized) || m.id.eq_ignore_ascii_case(&online_id))
        {
            existing.downloaded = true;
        } else {
            catalog.push(LemonadeModelStatus {
                id: online_id,
                downloaded: true,
                size_gb: 0.0,
            });
        }
    }

    catalog
}

/// Probes the local NVIDIA CUDA inference endpoint (`llama-server` on `:13305` or Ollama `:11434`).
pub async fn probe_cuda_server(endpoint: &str) -> LemonadeProbeResult {
    let trimmed = if endpoint.trim().is_empty() {
        DEFAULT_CUDA_LLAMA_ENDPOINT.to_string()
    } else {
        endpoint.trim().trim_end_matches('/').to_string()
    };
    let origin = origin_from_endpoint(&trimmed);
    let (gpu_name, vram_total_mb, _) = query_nvidia_smi_vram();
    let gpu_label = if gpu_name.is_empty() {
        "NVIDIA CUDA GPU".to_string()
    } else if vram_total_mb > 0 {
        format!("{gpu_name} ({:.1} GB VRAM)", vram_total_mb as f64 / 1024.0)
    } else {
        gpu_name.clone()
    };

    if let Some(models) = fetch_openai_models(&origin, 1500).await {
        return LemonadeProbeResult {
            online: true,
            endpoint: trimmed,
            message: format!(
                "Connected to CUDA llama-server on {gpu_label} ({} model(s) loaded).",
                models.len()
            ),
            models,
        };
    }

    if let Some(models) = fetch_ollama_models(1000).await {
        return LemonadeProbeResult {
            online: true,
            endpoint: format!("{OLLAMA_BASE_URL}/v1"),
            message: format!(
                "Connected to Ollama CUDA server on {gpu_label} ({} model(s) available).",
                models.len()
            ),
            models,
        };
    }

    let downloaded_count = scan_gguf_models_in_dir(&cuda_models_dir())
        .into_iter()
        .filter(|m| m.downloaded)
        .count();
    let bin_ready = find_llama_server_binary().is_some();

    let message = if bin_ready && downloaded_count > 0 {
        format!(
            "CUDA llama-server is stopped on {gpu_label} ({downloaded_count} GGUF model(s) ready). Click 'Start CUDA Server' or send a chat message to auto-start."
        )
    } else if bin_ready {
        format!(
            "CUDA llama-server installed on {gpu_label}, but no GGUF models are downloaded yet. Download a model below to start local GPU inference."
        )
    } else {
        format!(
            "CUDA llama-server not running at {trimmed} on {gpu_label}. Download a GGUF model or click 'Install CUDA Engine' to set up local GPU inference."
        )
    };

    LemonadeProbeResult {
        online: false,
        endpoint: trimmed,
        models: vec![],
        message,
    }
}

pub async fn get_cuda_runtime_status(ssm_root: &Path) -> CudaRuntimeStatus {
    let bin_path = find_llama_server_binary();
    let llama_server_installed = bin_path.is_some();
    let llama_server_path = bin_path
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| cuda_bin_dir().join("llama-server.exe").to_string_lossy().to_string());

    let managed_model = process_registry()
        .lock()
        .ok()
        .and_then(|mut g| refresh_managed_llama_state(&mut g));

    let origin = format!("http://{LLAMA_SERVER_HOST}:{LLAMA_SERVER_PORT}");
    let server_models = fetch_openai_models(&origin, 900).await;
    let llama_server_running = server_models.is_some() || check_llama_health_ok(&origin, 600).await;
    let running_model_id = if llama_server_running {
        managed_model.or_else(|| {
            server_models
                .as_ref()
                .and_then(|v| v.first().cloned())
        })
    } else {
        None
    };

    let worker_venv_ready = cuda_worker_venv_ready(ssm_root);
    let worker_health = probe_cuda_worker_health(800).await;
    let cuda_worker_online = worker_health.as_ref().map(|h| h.online).unwrap_or(false);
    let cuda_worker_provider = worker_health
        .as_ref()
        .map(|h| h.provider.clone())
        .unwrap_or_else(|| {
            if worker_venv_ready {
                "CUDA Worker Ready (Idle)".to_string()
            } else {
                "Direct Rust CUDA Probe".to_string()
            }
        });

    let (gpu_name, vram_total_mb, vram_free_mb) = query_nvidia_smi_vram();
    let models_dir = cuda_models_dir().to_string_lossy().to_string();

    let message = if llama_server_running {
        format!(
            "CUDA llama-server online on {} ({}).",
            if gpu_name.is_empty() { "NVIDIA GPU" } else { &gpu_name },
            running_model_id.as_deref().unwrap_or("loaded model")
        )
    } else if llama_server_installed {
        format!(
            "CUDA llama-server installed and ready on {} ({} / {} MB free VRAM).",
            if gpu_name.is_empty() { "NVIDIA GPU" } else { &gpu_name },
            vram_free_mb,
            vram_total_mb
        )
    } else {
        "CUDA llama-server binary not installed yet. Click 'Install CUDA Engine' to download from ggml-org/llama.cpp.".to_string()
    };

    CudaRuntimeStatus {
        llama_server_installed,
        llama_server_path,
        llama_server_running,
        running_model_id,
        endpoint: DEFAULT_CUDA_LLAMA_ENDPOINT.to_string(),
        models_dir,
        cuda_worker_venv_ready: worker_venv_ready,
        cuda_worker_online,
        cuda_worker_provider,
        gpu_name,
        vram_total_mb,
        vram_free_mb,
        message,
    }
}

/// Streams a verified Hugging Face `.gguf` file into `%LOCALAPPDATA%\FerroDesk\models\gguf\`,
/// writing to `<file>.part` and atomically renaming on completion while emitting
/// `lemonade-model-progress` every ~2%.
pub async fn pull_cuda_model(app: &AppHandle, model_id: &str) -> Result<String, String> {
    let spec = lookup_cuda_gguf_spec(model_id).ok_or_else(|| {
        format!(
            "Model '{}' is not in FerroDesk's verified CUDA GGUF catalog.",
            model_id.trim()
        )
    })?;

    let models_dir = cuda_models_dir();
    fs::create_dir_all(&models_dir)
        .map_err(|e| format!("Failed to create CUDA models folder {}: {e}", models_dir.display()))?;

    let final_path = models_dir.join(spec.filename);
    let part_path = models_dir.join(format!("{}.part", spec.filename));

    emit_progress(
        app,
        spec.model_id,
        "DOWNLOADING",
        1,
        format!("Connecting to Hugging Face for {}...", spec.model_id),
    );

    let client = Client::builder()
        .user_agent(FERRODESK_USER_AGENT)
        .connect_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let resp_res = client.get(spec.download_url).send().await;
    let mut resp = match resp_res {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            let msg = format!(
                "Hugging Face returned HTTP {} for {} ({}).",
                r.status(),
                spec.model_id,
                spec.download_url
            );
            emit_progress(app, spec.model_id, "FAILED", 0, msg.clone());
            return Err(msg);
        }
        Err(e) => {
            let msg = format!("Failed to download {}: {e}", spec.model_id);
            emit_progress(app, spec.model_id, "FAILED", 0, msg.clone());
            return Err(msg);
        }
    };

    let total_bytes = resp.content_length().unwrap_or(0);
    let file = File::create(&part_path).map_err(|e| {
        let msg = format!("Failed to create temp GGUF {}: {e}", part_path.display());
        emit_progress(app, spec.model_id, "FAILED", 0, msg.clone());
        msg
    })?;
    let mut writer = BufWriter::with_capacity(256 * 1024, file);

    let mut downloaded: u64 = 0;
    let mut last_emitted_pct: u8 = 1;
    let mut last_emitted_bytes: u64 = 0;

    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if let Err(e) = writer.write_all(&chunk) {
                    drop(writer);
                    let _ = fs::remove_file(&part_path);
                    let msg = format!("Disk write error while downloading {}: {e}", spec.model_id);
                    emit_progress(app, spec.model_id, "FAILED", 0, msg.clone());
                    return Err(msg);
                }
                downloaded += chunk.len() as u64;

                if total_bytes > 0 {
                    let pct = ((downloaded as f64 / total_bytes as f64) * 100.0)
                        .floor()
                        .clamp(1.0, 99.0) as u8;
                    if pct >= last_emitted_pct.saturating_add(2) {
                        last_emitted_pct = pct;
                        let dl_gb = downloaded as f64 / (1024.0 * 1024.0 * 1024.0);
                        let tot_gb = total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                        emit_progress(
                            app,
                            spec.model_id,
                            "DOWNLOADING",
                            pct,
                            format!(
                                "Downloading {}... {}% ({:.2} / {:.2} GB)",
                                spec.model_id, pct, dl_gb, tot_gb
                            ),
                        );
                    }
                } else if downloaded.saturating_sub(last_emitted_bytes) >= 15 * 1024 * 1024 {
                    last_emitted_bytes = downloaded;
                    let dl_gb = downloaded as f64 / (1024.0 * 1024.0 * 1024.0);
                    let approx_pct = ((dl_gb / spec.approx_size_gb.max(0.5)) * 95.0)
                        .clamp(2.0, 95.0) as u8;
                    emit_progress(
                        app,
                        spec.model_id,
                        "DOWNLOADING",
                        approx_pct,
                        format!("Downloading {}... {:.2} GB", spec.model_id, dl_gb),
                    );
                }
            }
            Ok(None) => break,
            Err(e) => {
                drop(writer);
                let _ = fs::remove_file(&part_path);
                let msg = format!("Network stream interrupted for {}: {e}", spec.model_id);
                emit_progress(app, spec.model_id, "FAILED", 0, msg.clone());
                return Err(msg);
            }
        }
    }

    if let Err(e) = writer.flush() {
        drop(writer);
        let _ = fs::remove_file(&part_path);
        let msg = format!("Failed to flush GGUF file {}: {e}", part_path.display());
        emit_progress(app, spec.model_id, "FAILED", 0, msg.clone());
        return Err(msg);
    }
    drop(writer);

    if downloaded < 1024 * 1024 {
        let _ = fs::remove_file(&part_path);
        let msg = format!(
            "Downloaded file for {} was unexpectedly small ({} bytes); aborted.",
            spec.model_id, downloaded
        );
        emit_progress(app, spec.model_id, "FAILED", 0, msg.clone());
        return Err(msg);
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    if let Err(e) = fs::rename(&part_path, &final_path) {
        let _ = fs::remove_file(&part_path);
        let msg = format!(
            "Failed to finalize GGUF file {}: {e}",
            final_path.display()
        );
        emit_progress(app, spec.model_id, "FAILED", 0, msg.clone());
        return Err(msg);
    }

    let final_gb = bytes_to_gb_rounded(downloaded);
    let ok_msg = format!(
        "Model '{}' downloaded ({:.2} GB) and ready for NVIDIA CUDA.",
        spec.model_id, final_gb
    );
    emit_progress(app, spec.model_id, "SUCCEEDED", 100, ok_msg.clone());
    Ok(ok_msg)
}

pub fn delete_cuda_model_in_dir(models_dir: &Path, model_id: &str) -> Result<String, String> {
    let normalized = normalize_lemonade_model_id(model_id.trim());
    if normalized.is_empty() {
        return Err("Model ID cannot be empty.".to_string());
    }

    // Stop managed llama-server if it currently holds an open handle to this model
    if let Ok(mut guard) = process_registry().lock() {
        let is_same = guard
            .llama_server
            .as_ref()
            .map(|p| p.model_id.eq_ignore_ascii_case(normalized))
            .unwrap_or(false);
        if is_same {
            stop_managed_llama_server_locked(&mut guard);
        }
    }

    let mut removed = false;
    if let Some(path) = find_downloaded_gguf_in_dir(models_dir, normalized) {
        fs::remove_file(&path)
            .map_err(|e| format!("Failed to delete GGUF {}: {e}", path.display()))?;
        removed = true;
    }

    if let Some(spec) = lookup_cuda_gguf_spec(normalized) {
        let part_path = models_dir.join(format!("{}.part", spec.filename));
        if part_path.is_file() {
            let _ = fs::remove_file(part_path);
            removed = true;
        }
    }

    if !removed {
        return Err(format!(
            "Model '{normalized}' was not found in {}.",
            models_dir.display()
        ));
    }

    Ok(format!("Deleted '{normalized}' to free disk space."))
}

pub fn delete_cuda_model(model_id: &str) -> Result<String, String> {
    delete_cuda_model_in_dir(&cuda_models_dir(), model_id)
}

/// Selects the latest Windows x64 CUDA 12.x `llama-server` release zip (and optional `cudart` DLL zip)
/// from the GitHub releases API payload.
pub fn select_llama_cuda_release_assets(releases: &Value) -> Option<(String, String, Option<String>)> {
    let arr = releases.as_array()?;
    for rel in arr {
        let tag = rel
            .get("tag_name")
            .and_then(|v| v.as_str())
            .unwrap_or("latest")
            .to_string();
        let Some(assets) = rel.get("assets").and_then(|v| v.as_array()) else {
            continue;
        };

        let mut main_cuda12: Option<String> = None;
        let mut cudart_cuda12: Option<String> = None;
        let mut main_cuda_any: Option<String> = None;
        let mut cudart_cuda_any: Option<String> = None;

        for asset in assets {
            let name = asset
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let url = asset
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if name.is_empty() || url.is_empty() {
                continue;
            }
            let lower = name.to_lowercase();
            if !lower.ends_with(".zip") || !lower.contains("win-cuda-") || !lower.contains("x64") {
                continue;
            }
            let is_cuda12 = lower.contains("win-cuda-12");
            if lower.starts_with("cudart-") {
                if is_cuda12 && cudart_cuda12.is_none() {
                    cudart_cuda12 = Some(url.to_string());
                } else if cudart_cuda_any.is_none() {
                    cudart_cuda_any = Some(url.to_string());
                }
            } else if lower.contains("bin-win-cuda-") {
                if is_cuda12 && main_cuda12.is_none() {
                    main_cuda12 = Some(url.to_string());
                } else if main_cuda_any.is_none() {
                    main_cuda_any = Some(url.to_string());
                }
            }
        }

        if let Some(main_url) = main_cuda12 {
            return Some((tag, main_url, cudart_cuda12));
        }
        if let Some(main_url) = main_cuda_any {
            return Some((tag, main_url, cudart_cuda_any));
        }
    }
    None
}

async fn download_zip_with_progress(
    client: &Client,
    app: &AppHandle,
    url: &str,
    dest_path: &Path,
    label: &str,
    pct_start: u8,
    pct_end: u8,
) -> Result<(), String> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed downloading {label}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub returned HTTP {} for {label}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let file = File::create(dest_path)
        .map_err(|e| format!("Failed creating temp archive {}: {e}", dest_path.display()))?;
    let mut writer = BufWriter::with_capacity(256 * 1024, file);

    let mut downloaded: u64 = 0;
    let mut last_pct = pct_start;
    let span = pct_end.saturating_sub(pct_start).max(1) as f64;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Interrupted download of {label}: {e}"))?
    {
        writer
            .write_all(&chunk)
            .map_err(|e| format!("Disk write error for {label}: {e}"))?;
        downloaded += chunk.len() as u64;

        if total > 0 {
            let pct = (pct_start as f64 + (downloaded as f64 / total as f64) * span)
                .floor()
                .clamp(pct_start as f64, pct_end as f64) as u8;
            if pct >= last_pct.saturating_add(2) {
                last_pct = pct;
                let mb = downloaded as f64 / (1024.0 * 1024.0);
                let tot_mb = total as f64 / (1024.0 * 1024.0);
                emit_progress(
                    app,
                    "__cuda_runtime__",
                    "DOWNLOADING",
                    pct,
                    format!("Downloading {label}... {mb:.0} / {tot_mb:.0} MB"),
                );
            }
        }
    }

    writer
        .flush()
        .map_err(|e| format!("Failed flushing temp archive {}: {e}", dest_path.display()))?;
    Ok(())
}

fn extract_binaries_flat(zip_path: &Path, dest_dir: &Path) -> Result<usize, String> {
    let file = File::open(zip_path)
        .map_err(|e| format!("Failed to open archive {}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("Invalid ZIP archive {}: {e}", zip_path.display()))?;

    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed to create dir {}: {e}", dest_dir.display()))?;

    let mut extracted = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading ZIP entry #{i}: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(safe_rel) = entry.enclosed_name() else {
            continue;
        };
        let Some(fname) = safe_rel.file_name().and_then(|f| f.to_str()) else {
            continue;
        };
        let lower = fname.to_lowercase();
        if !lower.ends_with(".exe") && !lower.ends_with(".dll") {
            continue;
        }

        let out_path = dest_dir.join(fname);
        let mut out_file = File::create(&out_path)
            .map_err(|e| format!("Failed extracting {}: {e}", out_path.display()))?;
        io::copy(&mut entry, &mut out_file)
            .map_err(|e| format!("Failed writing {}: {e}", out_path.display()))?;
        extracted += 1;
    }

    Ok(extracted)
}

/// Ensures Windows CUDA 12.x `llama-server.exe` (+ `cudart` DLLs) exist in
/// `%LOCALAPPDATA%\FerroDesk\bin\llama-cuda`, auto-downloading from GitHub Releases if absent.
pub async fn ensure_cuda_llama_server_binary(app: &AppHandle) -> Result<String, String> {
    if let Some(existing) = find_llama_server_binary() {
        return Ok(existing.to_string_lossy().to_string());
    }

    let bin_dir = cuda_bin_dir();
    fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("Failed to create CUDA bin folder {}: {e}", bin_dir.display()))?;

    emit_progress(
        app,
        "__cuda_runtime__",
        "DOWNLOADING",
        1,
        "Checking latest ggml-org/llama.cpp Windows CUDA 12.x release...".to_string(),
    );

    let client = Client::builder()
        .user_agent(FERRODESK_USER_AGENT)
        .connect_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Failed creating HTTP client: {e}"))?;

    let rel_resp = client
        .get(GITHUB_LLAMA_RELEASES_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| {
            let msg = format!("Failed querying llama.cpp GitHub releases: {e}");
            emit_progress(app, "__cuda_runtime__", "FAILED", 0, msg.clone());
            msg
        })?;

    if !rel_resp.status().is_success() {
        let msg = format!(
            "GitHub releases API returned HTTP {} while locating CUDA llama-server.",
            rel_resp.status()
        );
        emit_progress(app, "__cuda_runtime__", "FAILED", 0, msg.clone());
        return Err(msg);
    }

    let releases_json: Value = rel_resp.json().await.map_err(|e| {
        let msg = format!("Invalid GitHub releases JSON: {e}");
        emit_progress(app, "__cuda_runtime__", "FAILED", 0, msg.clone());
        msg
    })?;

    let Some((tag, main_url, cudart_url)) = select_llama_cuda_release_assets(&releases_json) else {
        let msg = "No Windows x64 CUDA llama.cpp release archive was found on GitHub.".to_string();
        emit_progress(app, "__cuda_runtime__", "FAILED", 0, msg.clone());
        return Err(msg);
    };

    let main_zip = bin_dir.join("_llama_bin.zip.part");
    let cudart_zip = bin_dir.join("_cudart_bin.zip.part");

    let has_cudart = cudart_url.is_some();
    let main_end = if has_cudart { 45 } else { 88 };

    if let Err(err) = download_zip_with_progress(
        &client,
        app,
        &main_url,
        &main_zip,
        &format!("llama.cpp {tag} CUDA binaries"),
        2,
        main_end,
    )
    .await
    {
        let _ = fs::remove_file(&main_zip);
        emit_progress(app, "__cuda_runtime__", "FAILED", 0, err.clone());
        return Err(err);
    }

    emit_progress(
        app,
        "__cuda_runtime__",
        "DOWNLOADING",
        main_end.saturating_add(2),
        format!("Extracting llama.cpp {tag} binaries..."),
    );

    let bin_dir_clone = bin_dir.clone();
    let main_zip_clone = main_zip.clone();
    let extract_res =
        tauri::async_runtime::spawn_blocking(move || extract_binaries_flat(&main_zip_clone, &bin_dir_clone))
            .await
            .map_err(|e| format!("Extraction task failed: {e}"))?;
    let _ = fs::remove_file(&main_zip);
    if let Err(err) = extract_res {
        emit_progress(app, "__cuda_runtime__", "FAILED", 0, err.clone());
        return Err(err);
    }

    if let Some(cu_url) = cudart_url {
        if let Err(err) = download_zip_with_progress(
            &client,
            app,
            &cu_url,
            &cudart_zip,
            "CUDA 12 runtime DLLs (cudart/cublas)",
            50,
            92,
        )
        .await
        {
            let _ = fs::remove_file(&cudart_zip);
            emit_progress(app, "__cuda_runtime__", "FAILED", 0, err.clone());
            return Err(err);
        }

        emit_progress(
            app,
            "__cuda_runtime__",
            "DOWNLOADING",
            95,
            "Extracting CUDA 12 runtime DLLs...".to_string(),
        );

        let bin_dir_clone2 = bin_dir.clone();
        let cudart_zip_clone = cudart_zip.clone();
        let cu_extract = tauri::async_runtime::spawn_blocking(move || {
            extract_binaries_flat(&cudart_zip_clone, &bin_dir_clone2)
        })
        .await
        .map_err(|e| format!("CUDA DLL extraction task failed: {e}"))?;
        let _ = fs::remove_file(&cudart_zip);
        if let Err(err) = cu_extract {
            emit_progress(app, "__cuda_runtime__", "FAILED", 0, err.clone());
            return Err(err);
        }
    }

    let final_exe = bin_dir.join("llama-server.exe");
    if !final_exe.is_file() {
        let msg = format!(
            "Extracted llama.cpp {tag}, but llama-server.exe was not found in {}.",
            bin_dir.display()
        );
        emit_progress(app, "__cuda_runtime__", "FAILED", 0, msg.clone());
        return Err(msg);
    }

    let path_str = final_exe.to_string_lossy().to_string();
    emit_progress(
        app,
        "__cuda_runtime__",
        "SUCCEEDED",
        100,
        format!("Installed CUDA llama-server ({tag}) ready at {path_str}."),
    );
    Ok(path_str)
}

/// Starts managed `llama-server.exe` on `127.0.0.1:13305` with full GPU offload (`-ngl 99`).
pub async fn start_cuda_llama_server(
    app: &AppHandle,
    ssm_root: &Path,
    model_id: &str,
) -> Result<CudaRuntimeStatus, String> {
    let raw = if model_id.trim().is_empty() {
        "Qwen3-4B-Instruct-2507-GGUF"
    } else {
        model_id.trim()
    };
    let canonical_id = normalize_lemonade_model_id(raw).to_string();

    let gguf_path = find_downloaded_gguf(&canonical_id).ok_or_else(|| {
        format!(
            "Model '{canonical_id}' is not downloaded yet in {}. Click Download in Settings first.",
            cuda_models_dir().display()
        )
    })?;

    let server_bin_str = ensure_cuda_llama_server_binary(app).await?;
    let server_bin = PathBuf::from(&server_bin_str);
    let origin = format!("http://{LLAMA_SERVER_HOST}:{LLAMA_SERVER_PORT}");

    // If our managed server is already running this exact model and healthy, reuse it immediately
    let already_same = process_registry()
        .lock()
        .ok()
        .and_then(|mut g| refresh_managed_llama_state(&mut g))
        .map(|running| running.eq_ignore_ascii_case(&canonical_id))
        .unwrap_or(false);
    if already_same && check_llama_health_ok(&origin, 900).await {
        return Ok(get_cuda_runtime_status(ssm_root).await);
    }

    stop_managed_llama_server();
    tokio::time::sleep(Duration::from_millis(250)).await;

    let work_dir = server_bin
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(cuda_bin_dir);
    let log_path = work_dir.join("llama-server.log");
    let stderr_stdio = File::create(&log_path)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());

    let mut cmd = Command::new(&server_bin);
    cmd.args([
        "-m",
        &gguf_path.to_string_lossy(),
        "--host",
        LLAMA_SERVER_HOST,
        "--port",
        &LLAMA_SERVER_PORT.to_string(),
        "-ngl",
        "99",
        "-c",
        "4096",
        "--alias",
        &canonical_id,
    ])
    .current_dir(&work_dir)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(stderr_stdio);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let child = cmd.spawn().map_err(|e| {
        format!(
            "Failed to launch CUDA llama-server ({}): {e}",
            server_bin.display()
        )
    })?;

    if let Ok(mut guard) = process_registry().lock() {
        guard.llama_server = Some(ManagedLlamaServer {
            child,
            model_id: canonical_id.clone(),
        });
    }

    // Poll /health or /v1/models up to 45 seconds while checking for early crash
    for _ in 0..90 {
        tokio::time::sleep(Duration::from_millis(500)).await;

        let exited_early = process_registry()
            .lock()
            .ok()
            .map(|mut g| refresh_managed_llama_state(&mut g).is_none())
            .unwrap_or(false);
        if exited_early {
            let tail = fs::read_to_string(&log_path)
                .ok()
                .map(|s| {
                    s.lines()
                        .rev()
                        .take(6)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join(" | ")
                })
                .unwrap_or_default();
            return Err(format!(
                "CUDA llama-server exited prematurely while loading '{canonical_id}'. {}",
                if tail.is_empty() {
                    "Check GPU driver/VRAM availability.".to_string()
                } else {
                    format!("Log: {tail}")
                }
            ));
        }

        if check_llama_health_ok(&origin, 800).await {
            return Ok(get_cuda_runtime_status(ssm_root).await);
        }
    }

    stop_managed_llama_server();
    Err(format!(
        "CUDA llama-server did not become healthy on {origin} within 45s while loading '{canonical_id}'."
    ))
}

pub async fn stop_cuda_llama_server(ssm_root: &Path) -> Result<CudaRuntimeStatus, String> {
    stop_managed_llama_server();
    tokio::time::sleep(Duration::from_millis(200)).await;
    Ok(get_cuda_runtime_status(ssm_root).await)
}

/// Ensures the local CUDA chat endpoint is live (auto-starting managed `llama-server` on-demand
/// if a downloaded GGUF exists and neither `:13305` nor Ollama `:11434` is currently running).
pub async fn resolve_live_cuda_chat_endpoint(
    app: &AppHandle,
    ssm_root: &Path,
    configured_endpoint: &str,
    local_agent_id: &str,
) -> Result<String, String> {
    let target = if configured_endpoint.trim().is_empty() {
        DEFAULT_CUDA_LLAMA_ENDPOINT.to_string()
    } else {
        configured_endpoint.trim().trim_end_matches('/').to_string()
    };
    let origin = origin_from_endpoint(&target);

    if check_llama_health_ok(&origin, 700).await {
        return Ok(target);
    }

    if fetch_ollama_models(700).await.is_some() {
        return Ok(format!("{OLLAMA_BASE_URL}/v1"));
    }

    if find_downloaded_gguf(local_agent_id).is_some() {
        start_cuda_llama_server(app, ssm_root, local_agent_id).await?;
        return Ok(DEFAULT_CUDA_LLAMA_ENDPOINT.to_string());
    }

    Ok(target)
}

/// Ensures the optional Python CUDA worker (`Automation\cuda_worker\cuda_server.py`) is running on `:13306`.
pub async fn ensure_cuda_worker_running(ssm_root: &Path) -> Result<NpuStatusInfo, String> {
    if let Some(info) = probe_cuda_worker_health(900).await {
        return Ok(info);
    }

    let worker_dir = resolve_cuda_worker_dir(ssm_root);
    let py = worker_dir.join(".venv").join("Scripts").join("python.exe");
    let script = worker_dir.join("cuda_server.py");
    if !py.is_file() || !script.is_file() {
        return Err(format!(
            "Optional Python CUDA worker not installed at {}.",
            worker_dir.display()
        ));
    }

    let mut cmd = Command::new(&py);
    cmd.arg(&script)
        .current_dir(&worker_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start CUDA Python worker ({}): {e}", py.display()))?;

    if let Ok(mut guard) = process_registry().lock() {
        if let Some(mut old) = guard.cuda_worker.take() {
            let _ = old.kill();
            let _ = old.wait();
        }
        guard.cuda_worker = Some(child);
    }

    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if let Some(info) = probe_cuda_worker_health(900).await {
            return Ok(info);
        }
    }

    Err("CUDA Python worker did not respond on http://127.0.0.1:13306 within 15s.".to_string())
}

pub async fn get_cuda_worker_as_npu_status(ssm_root: &Path) -> NpuStatusInfo {
    if let Some(info) = probe_cuda_worker_health(800).await {
        return info;
    }

    if cuda_worker_venv_ready(ssm_root) {
        if let Ok(info) = ensure_cuda_worker_running(ssm_root).await {
            return info;
        }
    }

    let (gpu_name, vram_total_mb, vram_free_mb) = query_nvidia_smi_vram();
    let has_gpu = !gpu_name.is_empty();
    let bin_ready = find_llama_server_binary().is_some();

    NpuStatusInfo {
        online: has_gpu,
        model_ready: bin_ready || cuda_worker_venv_ready(ssm_root),
        provider: if has_gpu {
            format!("NVIDIA CUDA ({gpu_name})")
        } else {
            "NVIDIA CUDA (Offline)".to_string()
        },
        npu_hardware_active: has_gpu,
        available_providers: if has_gpu {
            vec!["CUDAExecutionProvider".to_string(), "llama.cpp CUDA".to_string()]
        } else {
            vec![]
        },
        model_id: "NVIDIA CUDA Runtime".to_string(),
        model_size_mb: vram_total_mb as f64,
        ryzen_ai_detected: false,
        python_path: resolve_cuda_worker_dir(ssm_root)
            .join(".venv")
            .join("Scripts")
            .join("python.exe")
            .to_string_lossy()
            .to_string(),
        message: if has_gpu {
            format!(
                "{gpu_name} detected ({vram_free_mb} / {vram_total_mb} MB free VRAM).{}",
                if cuda_worker_venv_ready(ssm_root) {
                    " CUDA Python worker installed."
                } else {
                    " Direct Rust CUDA runtime active (Python worker optional)."
                }
            )
        } else {
            "No NVIDIA GPU reported by nvidia-smi.".to_string()
        },
    }
}

/// Runs the RTX/CUDA GPU benchmark via `cuda_worker` (`POST :13306/benchmark`) when `.venv` is installed,
/// or gracefully falls back to a clean Rust `nvidia-smi` + `llama-server` hardware probe when `.venv` is absent.
pub async fn run_cuda_worker_benchmark(ssm_root: &Path) -> Result<NpuBenchmarkResult, String> {
    if ensure_cuda_worker_running(ssm_root).await.is_ok() {
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        if let Ok(resp) = client
            .post(format!("{CUDA_WORKER_BASE_URL}/benchmark"))
            .json(&json!({ "iterations": 20 }))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(bench) = resp.json::<NpuBenchmarkResult>().await {
                    return Ok(bench);
                }
            }
        }
    }

    // Graceful zero-Python fallback: Rust nvidia-smi + llama-server probe
    let started = Instant::now();
    let (gpu_name, vram_total_mb, vram_free_mb) = query_nvidia_smi_vram();
    let llama_installed = find_llama_server_binary().is_some();
    let llama_origin = format!("http://{LLAMA_SERVER_HOST}:{LLAMA_SERVER_PORT}");
    let llama_online = check_llama_health_ok(&llama_origin, 800).await;
    let elapsed_ms = ((started.elapsed().as_secs_f64() * 1000.0) * 10.0).round() / 10.0;

    let has_gpu = !gpu_name.is_empty();
    let provider = if has_gpu {
        format!("NVIDIA CUDA ({gpu_name}) • Direct Probe")
    } else {
        "NVIDIA CUDA • Probe Only".to_string()
    };

    let message = if has_gpu {
        format!(
            "{gpu_name} verified ({vram_free_mb} MB free / {vram_total_mb} MB total VRAM) • llama-server: {} ({}).",
            if llama_online {
                "Online"
            } else if llama_installed {
                "Installed (Stopped)"
            } else {
                "Not Installed"
            },
            if cuda_worker_venv_ready(ssm_root) {
                "CUDA worker offline"
            } else {
                "Direct Rust CUDA mode"
            }
        )
    } else {
        "nvidia-smi not detected on this system. Install NVIDIA Game Ready/Studio drivers for CUDA acceleration.".to_string()
    };

    Ok(NpuBenchmarkResult {
        provider,
        npu_hardware_active: has_gpu,
        iterations: 1,
        total_ms: elapsed_ms,
        avg_ms_per_query: elapsed_ms,
        message,
    })
}

pub async fn suggest_cashflow_category_cuda(
    ssm_root: &Path,
    description: &str,
    flow_type: Option<&str>,
) -> Result<NpuCategorySuggestion, String> {
    ensure_cuda_worker_running(ssm_root).await?;
    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let desc = description.trim();
    let mut body = json!({ "description": desc, "text": desc });
    if let Some(ft) = flow_type {
        body["flow_type"] = json!(ft);
    }

    let resp = client
        .post(format!("{CUDA_WORKER_BASE_URL}/categorize_cashflow"))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("CUDA categorize failed: {e}"))?;

    let final_resp = if resp.status().as_u16() == 404 {
        client
            .post(format!("{CUDA_WORKER_BASE_URL}/classify_category"))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("CUDA classify_category failed: {e}"))?
    } else {
        resp
    };

    if !final_resp.status().is_success() {
        return Err(format!("CUDA categorize HTTP {}", final_resp.status()));
    }
    final_resp
        .json::<NpuCategorySuggestion>()
        .await
        .map_err(|e| format!("Invalid CUDA categorize JSON: {e}"))
}

pub async fn deliberate_cuda(
    ssm_root: &Path,
    user_prompt: &str,
) -> Result<DeliberationResponse, String> {
    let status = ensure_cuda_worker_running(ssm_root).await?;
    let client = Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(format!("{CUDA_WORKER_BASE_URL}/deliberate"))
        .json(&json!({ "text": user_prompt }))
        .send()
        .await
        .map_err(|e| format!("CUDA deliberation failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("CUDA deliberate HTTP {}", resp.status()));
    }

    let mut delib: DeliberationResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid CUDA deliberation JSON: {e}"))?;
    delib.npu_hardware_active = delib.npu_hardware_active || status.npu_hardware_active;
    Ok(delib)
}

pub async fn answer_via_cuda_worker_engine(
    ssm_root: &Path,
    ctx: Value,
    user_prompt: &str,
    language: &str,
) -> Result<(String, String), String> {
    let delib = deliberate_cuda(ssm_root, user_prompt).await?;
    let reply = synthesize_deliberative_npu_reply(&delib, user_prompt, language, &ctx);
    let badge = if delib.mode == "deep" {
        format!("NVIDIA CUDA Worker • Deep ({} passes)", delib.npu_passes)
    } else {
        format!("NVIDIA CUDA Worker • {}", delib.provider)
    };
    Ok((reply, badge))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ferrodesk_cuda_test_{}_{}",
            label,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp cuda test dir");
        dir
    }

    #[test]
    fn test_gguf_catalog_has_six_verified_public_urls() {
        assert_eq!(CUDA_GGUF_MODELS.len(), 6);
        let expected_ids = [
            "Qwen3-4B-Instruct-2507-GGUF",
            "Qwen3-8B-GGUF",
            "Llama-3.2-3B-Instruct-GGUF",
            "Phi-4-mini-instruct-GGUF",
            "Gemma-3-4b-it-GGUF",
            "DeepSeek-Qwen3-8B-GGUF",
        ];
        for id in expected_ids {
            let spec = lookup_cuda_gguf_spec(id).expect("model spec must exist");
            assert!(spec.download_url.starts_with("https://huggingface.co/"));
            assert!(spec.download_url.ends_with(".gguf"));
            assert!(spec.filename.ends_with(".gguf"));
            assert!(spec.approx_size_gb > 1.0);
        }

        // Legacy model ID aliases normalize cleanly
        assert_eq!(
            lookup_cuda_gguf_spec("qwen2.5-3b-instruct").unwrap().model_id,
            "Qwen3-4B-Instruct-2507-GGUF"
        );
        assert_eq!(
            lookup_cuda_gguf_spec("deepseek-r1-qwen-7b").unwrap().model_id,
            "DeepSeek-Qwen3-8B-GGUF"
        );
        assert!(lookup_cuda_gguf_spec("unknown-model-xyz").is_none());
    }

    #[test]
    fn test_scan_and_delete_gguf_models_in_temp_dir() {
        let tmp = make_temp_dir("scan_delete");

        // Empty dir: all 6 models present with downloaded=false
        let initial = scan_gguf_models_in_dir(&tmp);
        assert_eq!(initial.len(), 6);
        assert!(initial.iter().all(|m| !m.downloaded));

        // Write a dummy GGUF for Llama-3.2-3B-Instruct-GGUF
        let llama_spec = lookup_cuda_gguf_spec("Llama-3.2-3B-Instruct-GGUF").unwrap();
        let llama_file = tmp.join(llama_spec.filename);
        fs::write(&llama_file, vec![0u8; 4096]).unwrap();

        // Also add a custom user GGUF
        let custom_file = tmp.join("Custom-Finance-7B.gguf");
        fs::write(&custom_file, vec![0u8; 2048]).unwrap();

        let scanned = scan_gguf_models_in_dir(&tmp);
        assert_eq!(scanned.len(), 7);
        let llama_entry = scanned
            .iter()
            .find(|m| m.id == "Llama-3.2-3B-Instruct-GGUF")
            .unwrap();
        assert!(llama_entry.downloaded);
        let custom_entry = scanned.iter().find(|m| m.id == "Custom-Finance-7B").unwrap();
        assert!(custom_entry.downloaded);

        // Delete Llama model cleanly
        let del_msg = delete_cuda_model_in_dir(&tmp, "Llama-3.2-3B-Instruct-GGUF").unwrap();
        assert!(del_msg.contains("Deleted"));
        assert!(!llama_file.exists());

        let after_del = scan_gguf_models_in_dir(&tmp);
        assert!(
            !after_del
                .iter()
                .find(|m| m.id == "Llama-3.2-3B-Instruct-GGUF")
                .unwrap()
                .downloaded
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_select_llama_cuda_release_assets_prefers_cuda12_x64() {
        let sample = json!([
            {
                "tag_name": "b13716",
                "assets": []
            },
            {
                "tag_name": "b13721",
                "assets": [
                    {
                        "name": "llama-b13721-bin-win-cuda-13.5-x64.zip",
                        "browser_download_url": "https://example.com/cuda13.zip"
                    },
                    {
                        "name": "cudart-llama-bin-win-cuda-12.4-x64.zip",
                        "browser_download_url": "https://example.com/cudart12.zip"
                    },
                    {
                        "name": "llama-b13721-bin-win-cuda-12.4-x64.zip",
                        "browser_download_url": "https://example.com/llama12.zip"
                    }
                ]
            }
        ]);

        let (tag, main_url, cudart_url) =
            select_llama_cuda_release_assets(&sample).expect("must find cuda-12 release");
        assert_eq!(tag, "b13721");
        assert_eq!(main_url, "https://example.com/llama12.zip");
        assert_eq!(cudart_url.as_deref(), Some("https://example.com/cudart12.zip"));
    }

    #[test]
    fn test_cuda_dirs_never_point_into_program_files() {
        let bin = cuda_bin_dir();
        let models = cuda_models_dir();
        assert!(!is_under_program_files(&bin));
        assert!(!is_under_program_files(&models));
        assert!(bin.ends_with(Path::new("bin").join("llama-cuda")));
        assert!(models.ends_with(Path::new("models").join("gguf")));
    }

    #[test]
    fn test_dual_framework_cuda_routing_predicate() {
        let dual = vec!["ai-lemonade".to_string(), "ai-cuda".to_string()];
        let cuda_only = vec!["ai-cuda".to_string()];
        let lemonade_only = vec!["ai-lemonade".to_string()];

        // Dual-framework build dynamically follows active_ai_framework
        assert!(is_cuda_framework_active_for("CUDA_NVIDIA", &dual));
        assert!(!is_cuda_framework_active_for("LEMONADE_AMD", &dual));
        assert!(!is_cuda_framework_active_for("CLOUD_ONLY", &dual));

        // Single-vendor ai-cuda build always routes local GPU calls to CUDA
        assert!(is_cuda_framework_active_for("CUDA_NVIDIA", &cuda_only));
        assert!(is_cuda_framework_active_for("CLOUD_ONLY", &cuda_only));

        // Single-vendor ai-lemonade build never routes to CUDA
        assert!(!is_cuda_framework_active_for("CUDA_NVIDIA", &lemonade_only));
        assert!(!is_cuda_framework_active_for("LEMONADE_AMD", &lemonade_only));
    }
}
