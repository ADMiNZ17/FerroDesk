use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const NPU_BASE_URL: &str = "http://127.0.0.1:13306";
const MODEL_ID_LABEL: &str = "Xenova/multilingual-e5-small (INT8 ONNX)";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NpuStatusInfo {
    pub online: bool,
    pub model_ready: bool,
    pub provider: String,
    pub npu_hardware_active: bool,
    pub available_providers: Vec<String>,
    pub model_id: String,
    pub model_size_mb: f64,
    pub ryzen_ai_detected: bool,
    pub python_path: String,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NpuBenchmarkResult {
    pub provider: String,
    pub npu_hardware_active: bool,
    pub iterations: i64,
    pub total_ms: f64,
    pub avg_ms_per_query: f64,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NpuCategorySuggestion {
    pub code: String,
    pub flow_type: String,
    pub confidence: f64,
    pub provider: String,
    pub latency_ms: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ActivatedIntent {
    pub intent: String,
    pub confidence: f64,
    pub raw_score: f64,
    pub matched_clause: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ClauseTrace {
    pub clause: String,
    pub intent: String,
    pub confidence: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DeliberationResponse {
    pub mode: String,
    pub primary_intent: String,
    pub activated_intents: Vec<ActivatedIntent>,
    pub clause_trace: Vec<ClauseTrace>,
    pub npu_passes: i64,
    pub provider: String,
    pub npu_hardware_active: bool,
    pub latency_ms: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SmolLm2Response {
    pub reply: String,
    pub model_id: String,
    pub tokens_generated: i64,
    pub tokens_per_sec: f64,
    pub npu_dispatches: i64,
    pub npu_hardware_active: bool,
    pub provider: String,
    pub latency_ms: f64,
}

pub fn smollm2_model_ready(ssm_root: &Path) -> bool {
    let dir = npu_worker_dir(ssm_root)
        .join("models")
        .join("smollm2-135m-instruct");
    dir.join("backbone_int8.onnx").is_file()
        && dir.join("tokenizer.json").is_file()
        && dir.join("lm_head_meta.json").is_file()
}

fn npu_worker_dir(ssm_root: &Path) -> PathBuf {
    ssm_root.join("Automation").join("npu_worker")
}

fn npu_model_ready(ssm_root: &Path) -> bool {
    let model_dir = npu_worker_dir(ssm_root)
        .join("models")
        .join("multilingual-e5-small");
    model_dir.join("model_quantized.onnx").is_file() && model_dir.join("tokenizer.json").is_file()
}

fn resolve_ryzen_ai_install_dir() -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("RYZEN_AI_INSTALLATION_PATH") {
        let p = PathBuf::from(env_path.trim());
        if !env_path.trim().is_empty() && p.is_dir() {
            return Some(p);
        }
    }
    let root = Path::new(r"C:\Program Files\RyzenAI");
    if let Ok(entries) = std::fs::read_dir(root) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .filter(|p| p.join("voe-4.0-win_amd64").is_dir() || p.join("quicktest").is_dir())
            .collect();
        versions.sort();
        versions.reverse();
        if let Some(best) = versions.into_iter().next() {
            return Some(best);
        }
    }
    None
}

fn detect_ryzen_ai_install() -> bool {
    resolve_ryzen_ai_install_dir().is_some()
}

/// Prefers AMD Ryzen AI Software venv (`C:\Program Files\RyzenAI\ryzen-ai-*\Scripts\python.exe`)
/// and Conda envs when installed so VitisAI EP lights up automatically.
pub fn resolve_npu_python(ssm_root: &Path) -> PathBuf {
    let mut candidates = Vec::new();

    // 1. Official Ryzen AI Software installer venvs (e.g. C:\Program Files\RyzenAI\ryzen-ai-1.9.0\Scripts\python.exe)
    let root = Path::new(r"C:\Program Files\RyzenAI");
    if let Ok(entries) = std::fs::read_dir(root) {
        let mut ryzen_envs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.to_lowercase().starts_with("ryzen-ai"))
                        .unwrap_or(false)
            })
            .collect();
        ryzen_envs.sort();
        ryzen_envs.reverse();
        for env_dir in ryzen_envs {
            candidates.push(env_dir.join("Scripts").join("python.exe"));
            candidates.push(env_dir.join("python.exe"));
        }
    }

    // 2. Legacy Conda envs
    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        for conda_root in ["miniconda3", "anaconda3"] {
            let envs_dir = PathBuf::from(&user_profile).join(conda_root).join("envs");
            if let Ok(entries) = std::fs::read_dir(&envs_dir) {
                for e in entries.filter_map(Result::ok) {
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    if name.contains("ryzen-ai") || name.contains("ryzenai") {
                        candidates.push(e.path().join("python.exe"));
                    }
                }
            }
        }
    }

    // 3. Fallback lightweight .venv (CPUExecutionProvider, 0% GPU)
    candidates.push(
        npu_worker_dir(ssm_root)
            .join(".venv")
            .join("Scripts")
            .join("python.exe"),
    );

    for p in candidates {
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("python")
}

async fn probe_npu_health(timeout_ms: u64) -> Option<NpuStatusInfo> {
    let client = Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
        .ok()?;
    let resp = client
        .get(format!("{NPU_BASE_URL}/health"))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<NpuStatusInfo>().await.ok()
}

pub async fn ensure_npu_server_running(ssm_root: &Path) -> Result<NpuStatusInfo, String> {
    if let Some(info) = probe_npu_health(900).await {
        return Ok(info);
    }

    let script = npu_worker_dir(ssm_root).join("npu_server.py");
    if !script.is_file() {
        return Err("npu_worker\\npu_server.py not found.".to_string());
    }
    if !npu_model_ready(ssm_root) {
        return Err(
            "XDNA 1 NPU model not downloaded yet. Run npu_worker\\setup_npu.ps1 to download multilingual-e5-small (INT8 ONNX, ~118 MB)."
                .to_string(),
        );
    }

    let py = resolve_npu_python(ssm_root);
    let mut cmd = Command::new(&py);
    cmd.arg(&script)
        .current_dir(npu_worker_dir(ssm_root))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    if let Some(install_dir) = resolve_ryzen_ai_install_dir() {
        cmd.env("RYZEN_AI_INSTALLATION_PATH", install_dir);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    cmd.spawn()
        .map_err(|e| format!("Failed to start NPU ONNX worker ({}): {e}", py.display()))?;

    for _ in 0..24 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if let Some(info) = probe_npu_health(900).await {
            return Ok(info);
        }
    }

    Err("NPU ONNX worker did not respond on http://127.0.0.1:13306 within 12s.".to_string())
}

pub async fn get_npu_status(ssm_root: &Path) -> NpuStatusInfo {
    let model_ready = npu_model_ready(ssm_root);
    let ryzen_ai_detected = detect_ryzen_ai_install();
    let py = resolve_npu_python(ssm_root);

    if let Some(info) = probe_npu_health(800).await {
        return info;
    }

    if model_ready {
        if let Ok(info) = ensure_npu_server_running(ssm_root).await {
            return info;
        }
    }

    NpuStatusInfo {
        online: false,
        model_ready,
        provider: "Offline".to_string(),
        npu_hardware_active: false,
        available_providers: vec![],
        model_id: MODEL_ID_LABEL.to_string(),
        model_size_mb: 0.0,
        ryzen_ai_detected,
        python_path: py.to_string_lossy().to_string(),
        message: if model_ready {
            "Model downloaded; worker failed to start.".to_string()
        } else {
            "Run npu_worker\\setup_npu.ps1 to install the lightweight multilingual-e5-small INT8 ONNX model (~118 MB).".to_string()
        },
    }
}

pub async fn run_npu_benchmark(ssm_root: &Path) -> Result<NpuBenchmarkResult, String> {
    ensure_npu_server_running(ssm_root).await?;
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(format!("{NPU_BASE_URL}/benchmark"))
        .json(&json!({ "iterations": 12 }))
        .send()
        .await
        .map_err(|e| format!("NPU benchmark request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("NPU benchmark HTTP {}", resp.status()));
    }
    resp.json::<NpuBenchmarkResult>()
        .await
        .map_err(|e| format!("Invalid benchmark JSON: {e}"))
}

pub async fn suggest_cashflow_category_npu(
    ssm_root: &Path,
    description: &str,
    flow_type: Option<&str>,
) -> Result<NpuCategorySuggestion, String> {
    ensure_npu_server_running(ssm_root).await?;
    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let mut body = json!({ "description": description.trim() });
    if let Some(ft) = flow_type {
        body["flow_type"] = json!(ft);
    }
    let resp = client
        .post(format!("{NPU_BASE_URL}/categorize_cashflow"))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("NPU categorize failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("NPU categorize HTTP {}", resp.status()));
    }
    resp.json::<NpuCategorySuggestion>()
        .await
        .map_err(|e| format!("Invalid categorize JSON: {e}"))
}

fn fmt_rm(v: &Value) -> String {
    format!("RM {:.2}", v.as_f64().unwrap_or(0.0))
}

fn fmt_rm_f64(v: f64) -> String {
    format!("RM {:.2}", v)
}

fn build_npu_thought_block(delib: &DeliberationResponse, is_ms: bool) -> String {
    let hw_tag = if delib.npu_hardware_active {
        "XDNA 1 NPU (VitisAI EP)"
    } else {
        "ONNX INT8 CPU (0% GPU)"
    };
    let dim_count = delib.activated_intents.len();
    let is_deep = delib.mode == "deep";
    let header = if is_ms {
        if is_deep {
            format!(
                "Proses Pemikiran NPU (Analisis Mendalam • {} laluan XDNA 1 • {} dimensi • {:.1} ms)",
                delib.npu_passes, dim_count, delib.latency_ms
            )
        } else {
            format!(
                "Proses Pemikiran NPU (Laluan Pantas • {} laluan • {:.1} ms)",
                delib.npu_passes, delib.latency_ms
            )
        }
    } else if is_deep {
        format!(
            "NPU Thought Process (Deep Multi-Pass • {} XDNA 1 passes • {} dimensions • {:.1} ms)",
            delib.npu_passes, dim_count, delib.latency_ms
        )
    } else {
        format!(
            "NPU Thought Process (Quick Pass • {} pass • {:.1} ms)",
            delib.npu_passes, delib.latency_ms
        )
    };

    let mut lines = vec![header];
    lines.push(format!(
        "Engine: `{}` ({}) | Primary: `{}` | GPU Load: **0%**",
        delib.provider, hw_tag, delib.primary_intent
    ));

    if !delib.clause_trace.is_empty() {
        for (idx, tr) in delib.clause_trace.iter().enumerate() {
            let pct = (tr.confidence * 100.0).round() as i64;
            lines.push(format!(
                "Clause {}: \"{}\" → `{}` ({}%)",
                idx + 1,
                tr.clause,
                tr.intent,
                pct
            ));
        }
    }

    let dims: Vec<String> = delib
        .activated_intents
        .iter()
        .map(|a| format!("`{}` ({}%)", a.intent, (a.confidence * 100.0).round() as i64))
        .collect();
    if !dims.is_empty() {
        lines.push(format!("Activated Sections: {}", dims.join(", ")));
    }

    format!("<npu_thought>\n{}\n</npu_thought>", lines.join("\n"))
}

/// Multi-pass deliberative synthesizer driven by AMD XDNA 1 NPU QDQ classification + deterministic SQLite ledger data.
/// Quick single-intent queries stay fast & concise; multi-part/strategic prompts synthesize full executive Markdown reports.
pub fn synthesize_deliberative_npu_reply(
    delib: &DeliberationResponse,
    user_prompt: &str,
    language: &str,
    ctx: &Value,
) -> String {
    let is_ms = language == "ms";
    let thought = build_npu_thought_block(delib, is_ms);

    // Quick mode: single simple intent (greeting, weather, or 1-topic lookup)
    if delib.mode != "deep" && delib.activated_intents.len() <= 1 && delib.primary_intent != "executive_plan" {
        let first = delib.activated_intents.first();
        let intent = first.map(|a| a.intent.as_str()).unwrap_or(delib.primary_intent.as_str());
        let conf = first.map(|a| a.confidence).unwrap_or(0.85);
        if conf < 0.72 {
            let mode_tag = if delib.npu_hardware_active {
                "XDNA 1 NPU (VitisAI EP)"
            } else {
                "ONNX INT8 CPU (0% GPU)"
            };
            let conf_pct = (conf * 100.0).round() as i64;
            let guidance = if is_ms {
                format!(
                    "Soalan ini kelihatan berada di luar kategori lejar perniagaan SQLite tempatan (**keyakinan {conf_pct}%**).\n\n\
                    Mod **NPU Standalone** ialah pengelas semantik luar talian (offline SQLite classifier) khusus untuk ramalan hasil, aliran tunai, invois, pelanggan, aset tetap & kesediaan TCC LHDN.\n\n\
                    > **Cadangan:** Untuk jawapan umum, definisi teknikal, atau soalan bebas (contoh: *YA/TIDAK*, undang-undang, pengetahuan am), aktifkan **`NPU (1st) + iGPU (2nd)`** atau **`Cloud + NPU + iGPU`** di bahagian **Analytics & AI** supaya ejen AI generatif aktif anda menjawab secara semula jadi."
                )
            } else {
                format!(
                    "This question looks outside FerroDesk's offline SQLite business-ledger categories (**{conf_pct}% confidence**).\n\n\
                    **NPU Standalone** is a fast rule-based semantic classifier focused strictly on your revenue forecast, cashflow, unpaid invoices, top clients, fixed assets, and Malaysia LHDN TCC readiness.\n\n\
                    > **Tip:** For open-ended questions, definitions, or direct YES/NO reasoning, switch to **`NPU (1st) + iGPU (2nd)`** or **`Cloud + NPU + iGPU`** in **Analytics & AI** so your active generative AI agent answers naturally."
                )
            };
            return format!(
                "{thought}\n\n{guidance}\n\n[Intent: {intent} • {conf_pct}% • {:.1} ms • {mode_tag}]",
                delib.latency_ms
            );
        }
        let quick_body = format_npu_intent_reply(
            intent,
            user_prompt,
            language,
            ctx,
            conf,
            delib.latency_ms,
            delib.npu_hardware_active,
        );
        return format!("{thought}\n\n{quick_body}");
    }

    // Deep Multi-Pass Deliberative Synthesis
    let lower_prompt = user_prompt.to_lowercase();
    let company = ctx["company_name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Your Company");
    let ssm_no = ctx["ssm_reg_no"].as_str().unwrap_or("");
    let as_of = ctx["as_of_date"].as_str().unwrap_or("-");

    let f = &ctx["filings_summary"];
    let cf = &ctx["cashflow_ytd"];
    let fc = &ctx["rule_based_forecast"];
    let fa = &ctx["fixed_assets_summary"];
    let tcc = &ctx["tcc_readiness"];
    let clients = ctx["top_clients"].as_array().cloned().unwrap_or_default();

    let inv_total = f["invoices_total_rm"].as_f64().unwrap_or(0.0);
    let unpaid_rm = f["receivables_unpaid_rm"].as_f64().unwrap_or(0.0);
    let unpaid_cnt = f["invoices_unpaid_count"].as_i64().unwrap_or(0);
    let paid_cnt = f["invoices_paid_count"].as_i64().unwrap_or(0);
    let approved_pipe = f["approved_pipeline_rm"].as_f64().unwrap_or(0.0);
    let qt_total = f["quotations_total"].as_i64().unwrap_or(0);
    let qt_approved = f["quotations_approved"].as_i64().unwrap_or(0);
    let approval_rate = f["approval_rate_pct"].as_i64().unwrap_or(0);
    let lo_total = f["local_orders_total_rm"].as_f64().unwrap_or(0.0);
    let so_cnt = f["service_orders_count"].as_i64().unwrap_or(0);

    let tax_year = cf["tax_year"].as_i64().unwrap_or(2026);
    let gross_income = cf["gross_income_rm"].as_f64().unwrap_or(0.0);
    let cogs = cf["cogs_rm"].as_f64().unwrap_or(0.0);
    let allowable_opex = cf["allowable_expenses_rm"].as_f64().unwrap_or(0.0);
    let non_allowable = cf["non_allowable_addback_rm"].as_f64().unwrap_or(0.0);
    let gross_margin = cf["gross_margin_pct"].as_f64().unwrap_or(0.0);
    let adj_income = cf["adjusted_income_rm"].as_f64().unwrap_or(0.0);
    let receipt_pct = cf["receipt_coverage_pct"].as_i64().unwrap_or(0);

    let base_monthly = fc["baseline_monthly_inflow_rm"].as_f64().unwrap_or(0.0);
    let f30 = fc["forecast_30d_revenue_rm"].as_f64().unwrap_or(0.0);
    let f90 = fc["forecast_90d_revenue_rm"].as_f64().unwrap_or(0.0);
    let f180 = fc["forecast_180d_revenue_rm"].as_f64().unwrap_or(0.0);

    let fa_cnt = fa["active_count"].as_i64().unwrap_or(0);
    let fa_cost = fa["total_cost_rm"].as_f64().unwrap_or(0.0);
    let fa_ca = fa["accumulated_schedule3_ca_rm"].as_f64().unwrap_or(0.0);
    let fa_res = fa["residual_expenditure_rm"].as_f64().unwrap_or(0.0);

    let tcc_score = tcc["score_pct"].as_i64().unwrap_or(0);

    // Pre-compute top client concentration for both client section & dynamic TCC checklist
    let top_client_share = if inv_total > 0.0 && !clients.is_empty() {
        let top_billed = clients[0]["total_billed_rm"].as_f64().unwrap_or(0.0);
        ((top_billed / inv_total) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    let top_client_name = clients
        .first()
        .and_then(|c| c["name"].as_str())
        .unwrap_or("None");

    let mut sections: Vec<String> = Vec::new();
    let title = if is_ms {
        format!(
            "## Pelan & Analisis Eksekutif — {company}\n*SSM: `{ssm_no}` • Tarikh Data SQLite: {as_of} • Disintesis secara tempatan (0% GPU)*"
        )
    } else {
        format!(
            "## Executive Business Analysis — {company}\n*SSM: `{ssm_no}` • Live SQLite Snapshot: {as_of} • Deterministic Local Synthesis (0% GPU)*"
        )
    };
    sections.push(title);

    let mut sec_num = 0usize;
    for act in &delib.activated_intents {
        match act.intent.as_str() {
            "revenue_forecast" => {
                sec_num += 1;
                let c30 = f30 * 0.75;
                let o30 = f30 * 1.35;
                let c90 = f90 * 0.75;
                let o90 = f90 * 1.35;
                let c180 = f180 * 0.75;
                let o180 = f180 * 1.35;

                let block = if is_ms {
                    format!(
                        "### {sec_num}. Senario Ramalan Hasil (Revenue Forecast Scenarios: 30 / 90 / 180 Hari)\n\
                        | Tempoh | Konservatif (0.75×) | Asas / Baseline (1.0×) | Optimistik (1.35×) |\n\
                        |---|---|---|---|\n\
                        | **30 Hari** | {} | **{}** | {} |\n\
                        | **90 Hari** | {} | **{}** | {} |\n\
                        | **180 Hari** | {} | **{}** | {} |\n\n\
                        > **Cerapan Utama (Key Insight):** Asas aliran masuk bulanan (monthly baseline) ialah **{}**, akaun belum terima (unpaid receivables) **{}**, dan nilai sebut harga diluluskan (approved pipeline) **{}**. Senario Konservatif mengambil kira potensi kelewatan pesanan (-25%), manakala Optimistik mengandaikan penambahan 2–3 pelanggan SME baharu (+35%).\n\
                        > **Penafian (Disclaimer):** Anggaran ini dijana daripada data lejar SQLite semasa — bukan jaminan jualan.",
                        fmt_rm_f64(c30), fmt_rm_f64(f30), fmt_rm_f64(o30),
                        fmt_rm_f64(c90), fmt_rm_f64(f90), fmt_rm_f64(o90),
                        fmt_rm_f64(c180), fmt_rm_f64(f180), fmt_rm_f64(o180),
                        fmt_rm_f64(base_monthly), fmt_rm_f64(unpaid_rm), fmt_rm_f64(approved_pipe)
                    )
                } else {
                    format!(
                        "### {sec_num}. Revenue Forecast Scenarios (30 / 90 / 180 Days)\n\
                        | Horizon | Conservative (0.75×) | Baseline (1.0×) | Optimistic (1.35×) |\n\
                        |---|---|---|---|\n\
                        | **30 Days** | {} | **{}** | {} |\n\
                        | **90 Days** | {} | **{}** | {} |\n\
                        | **180 Days** | {} | **{}** | {} |\n\n\
                        > **Key Insight:** Derived deterministically from your **{}** weighted monthly inflow baseline, **{}** unpaid receivables, and **{}** approved quotation pipeline. Conservative (-25%) models slower repeat orders; Optimistic (+35%) models onboarding 2–3 recurring SME accounts.\n\
                        > **Disclaimer:** These figures are SQLite-based estimates, not guaranteed revenue.",
                        fmt_rm_f64(c30), fmt_rm_f64(f30), fmt_rm_f64(o30),
                        fmt_rm_f64(c90), fmt_rm_f64(f90), fmt_rm_f64(o90),
                        fmt_rm_f64(c180), fmt_rm_f64(f180), fmt_rm_f64(o180),
                        fmt_rm_f64(base_monthly), fmt_rm_f64(unpaid_rm), fmt_rm_f64(approved_pipe)
                    )
                };
                sections.push(block);
            }
            "top_clients" => {
                sec_num += 1;
                if clients.is_empty() {
                    let msg = if is_ms {
                        format!("### {sec_num}. Analisis Risiko Penumpuan Pelanggan (Client Concentration Risk)\nTiada rekod bil pelanggan dalam SQLite lagi.")
                    } else {
                        format!("### {sec_num}. Client Concentration Risk Analysis\nNo invoiced customer records found in SQLite yet.")
                    };
                    sections.push(msg);
                } else {
                    let mut rows = Vec::new();
                    for c in clients.iter().take(5) {
                        let name = c["name"].as_str().unwrap_or("Client");
                        let org = c["organization"].as_str().unwrap_or("-");
                        let branch = if org.trim().is_empty() { "-" } else { org };
                        let billed = c["total_billed_rm"].as_f64().unwrap_or(0.0);
                        let unpaid = c["unpaid_rm"].as_f64().unwrap_or(0.0);
                        let share = if inv_total > 0.0 {
                            ((billed / inv_total) * 1000.0).round() / 10.0
                        } else {
                            0.0
                        };
                        let risk_lbl = if share >= 70.0 {
                            if is_ms { "**TINGGI (HIGH)**" } else { "**HIGH**" }
                        } else if share >= 40.0 {
                            if is_ms { "**SEDERHANA (MEDIUM)**" } else { "**MEDIUM**" }
                        } else if is_ms {
                            "RENDAH (LOW)"
                        } else {
                            "LOW"
                        };
                        let star = if lower_prompt.contains(&name.to_lowercase()) {
                            " ★"
                        } else {
                            ""
                        };
                        rows.push(format!(
                            "| **{name}{star}** | {branch} | {} | **{share:.1}%** | {} | {risk_lbl} |",
                            fmt_rm_f64(billed),
                            fmt_rm_f64(unpaid)
                        ));
                    }

                    let risk_callout = if top_client_share >= 70.0 {
                        if is_ms {
                            format!(
                                "> **Amaran Penumpuan (Concentration Alert):** **{top_client_name}** menyumbang **{top_client_share:.1}%** daripada jumlah hasil invois (**{}**). Walaupun baki belum bayar ialah **{}**, pergantungan pada satu pelanggan mewujudkan risiko hasil tinggi jika pesanan berkurang.\n\
                                - **Tindakan 1:** Sasarkan 2–3 pelanggan SME baharu melalui pakej penyelenggaraan berkala (preventive maintenance retainers).\n\
                                - **Tindakan 2:** Minta rujukan (referral) daripada **{top_client_name}** selepas servis selesai dengan insentif diskaun servis seterusnya.\n\
                                - **Tindakan 3:** Sasarkan bahagian pelanggan terbesar turun di bawah **45%** dalam tempoh 6 bulan.",
                                fmt_rm_f64(inv_total), fmt_rm_f64(unpaid_rm)
                            )
                        } else {
                            format!(
                                "> **Concentration Alert:** **{top_client_name}** represents **{top_client_share:.1}%** of total invoiced revenue (**{}**). Even though unpaid receivables are **{}** (healthy payment discipline), single-client dependency creates severe revenue vulnerability if order frequency drops.\n\
                                - **Action 1:** Onboard 2–3 recurring SME accounts using monthly service retainers.\n\
                                - **Action 2:** Request warm referrals from **{top_client_name}** after successful deliveries with a referral credit.\n\
                                - **Action 3:** Target reducing single-client revenue concentration below **45%** within 6 months.",
                                fmt_rm_f64(inv_total), fmt_rm_f64(unpaid_rm)
                            )
                        }
                    } else if is_ms {
                        format!("> **Status Penumpuan:** Pelanggan terbesar (**{top_client_name}**) berada pada **{top_client_share:.1}%** — risiko terkawal. Teruskan mempelbagaikan saluran pelanggan.")
                    } else {
                        format!("> **Concentration Status:** Largest client (**{top_client_name}**) sits at **{top_client_share:.1}%** — balanced distribution. Continue expanding recurring accounts.")
                    };

                    let block = if is_ms {
                        format!(
                            "### {sec_num}. Analisis Risiko Penumpuan Pelanggan (Client Concentration Risk)\n\
                            | Pelanggan | Cawangan / Organisasi | Jumlah Bil | Bahagian (%) | Belum Bayar | Tahap Risiko |\n\
                            |---|---|---|---|---|---|\n\
                            {}\n\n{}",
                            rows.join("\n"),
                            risk_callout
                        )
                    } else {
                        format!(
                            "### {sec_num}. Client Concentration Risk Analysis\n\
                            | Client | Branch / Org | Total Billed | Revenue Share | Unpaid | Risk Level |\n\
                            |---|---|---|---|---|---|\n\
                            {}\n\n{}",
                            rows.join("\n"),
                            risk_callout
                        )
                    };
                    sections.push(block);
                }
            }
            "cashflow_summary" => {
                sec_num += 1;
                let opex_note = if allowable_opex == 0.0 && cogs == 0.0 {
                    if is_ms {
                        "> **Jurang Perbelanjaan (Expense Gap):** Tiada COGS atau perbelanjaan operasi dibenarkan (Allowable OpEx Sek. 33) direkodkan lagi. Rekodkan kos alat ganti, internet, petrol, dan lesen perisian dalam modul Cashflow & TCC supaya pendapatan bercukai (taxable income) tidak terlebih anggaran."
                    } else {
                        "> **Expense Gap Detected:** Zero COGS and zero Allowable OpEx (Sec. 33) are currently recorded. Log legitimate business expenses (parts, internet, transport, software licenses) in Cashflow & TCC so your Form B taxable income is not overstated."
                    }
                } else if is_ms {
                    "> **Status Lejar:** Aliran masuk dan perbelanjaan dibenarkan sedang dijejaki dalam SQLite untuk pengisian Borang B (Form B)."
                } else {
                    "> **Ledger Status:** Both revenue inflows and allowable deductions are tracked live in SQLite for LHDN Form B filing."
                };

                let block = if is_ms {
                    format!(
                        "### {sec_num}. Ringkasan Aliran Tunai & Borang B (Cashflow Summary — YA {tax_year})\n\
                        | Metrik Lejar | Nilai Semasa |\n\
                        |---|---|\n\
                        | Pendapatan Kasar (Gross Income) | **{}** |\n\
                        | Kos Barangan / Alat Ganti (COGS) | {} |\n\
                        | Perbelanjaan Dibenarkan (Allowable OpEx Sek. 33) | {} |\n\
                        | Perbelanjaan Tidak Dibenarkan (Non-Allowable Add-Back) | {} |\n\
                        | Margin Kasar (Gross Margin) | **{gross_margin:.1}%** |\n\
                        | Anggaran Pendapatan Terlaras (Est. Adjusted Income) | **{}** |\n\
                        | Liputan Resit Audit 7 Tahun (7-Year Receipt Coverage) | **{receipt_pct}%** |\n\n\
                        {opex_note}",
                        fmt_rm_f64(gross_income),
                        fmt_rm_f64(cogs),
                        fmt_rm_f64(allowable_opex),
                        fmt_rm_f64(non_allowable),
                        fmt_rm_f64(adj_income)
                    )
                } else {
                    format!(
                        "### {sec_num}. Cashflow & LHDN Form B Ledger Summary (YA {tax_year})\n\
                        | Ledger Metric | Current Value |\n\
                        |---|---|\n\
                        | Gross Business Income | **{}** |\n\
                        | Direct Parts / COGS | {} |\n\
                        | Allowable OpEx (Sec. 33) | {} |\n\
                        | Non-Allowable Add-Back | {} |\n\
                        | Gross Margin | **{gross_margin:.1}%** |\n\
                        | Est. Adjusted Income | **{}** |\n\
                        | 7-Year Audit Receipt Coverage | **{receipt_pct}%** |\n\n\
                        {opex_note}",
                        fmt_rm_f64(gross_income),
                        fmt_rm_f64(cogs),
                        fmt_rm_f64(allowable_opex),
                        fmt_rm_f64(non_allowable),
                        fmt_rm_f64(adj_income)
                    )
                };
                sections.push(block);
            }
            "unpaid_invoices" => {
                sec_num += 1;
                let block = if is_ms {
                    format!(
                        "### {sec_num}. Status Akaun Belum Terima (Unpaid Invoices & Collections)\n\
                        - **Invois Belum Dibayar (Unpaid Invoices):** **{unpaid_cnt}** (**{}**)\n\
                        - **Invois Dibayar (Paid Invoices):** **{paid_cnt}** (**{}** jumlah bil)\n\
                        > **Tindakan:** {}",
                        fmt_rm_f64(unpaid_rm),
                        fmt_rm_f64(inv_total),
                        if unpaid_cnt == 0 {
                            "Kutipan tunai bersih 100% — tiada tunggakan buat masa ini."
                        } else {
                            "Hantar peringatan bayaran bagi invois tertunggak dan tandakan `Paid` setelah diterima."
                        }
                    )
                } else {
                    format!(
                        "### {sec_num}. Receivables & Invoice Collection Status\n\
                        - **Unpaid Invoices:** **{unpaid_cnt}** (**{}**)\n\
                        - **Paid Invoices:** **{paid_cnt}** (**{}** total invoiced)\n\
                        > **Action:** {}",
                        fmt_rm_f64(unpaid_rm),
                        fmt_rm_f64(inv_total),
                        if unpaid_cnt == 0 {
                            "100% collection rate — zero overdue receivables right now."
                        } else {
                            "Follow up on outstanding invoices and mark them `Paid` upon settlement to sync Cashflow automatically."
                        }
                    )
                };
                sections.push(block);
            }
            "quotations_pipeline" => {
                sec_num += 1;
                let block = if is_ms {
                    format!(
                        "### {sec_num}. Saluran Sebut Harga & Pesanan (Quotations & Orders Pipeline)\n\
                        | Jenis Dokumen | Rekod / Nilai |\n\
                        |---|---|\n\
                        | Sebut Harga Diluluskan (Approved QT) | **{qt_approved}/{qt_total}** (**{approval_rate}%** penukaran) |\n\
                        | Nilai Saluran Diluluskan (Approved Pipeline) | **{}** |\n\
                        | Jumlah Pesanan Tempatan (Local Orders) | **{}** |\n\
                        | Pesanan Servis (Service Orders) | **{so_cnt}** |",
                        fmt_rm_f64(approved_pipe),
                        fmt_rm_f64(lo_total)
                    )
                } else {
                    format!(
                        "### {sec_num}. Quotations & Orders Pipeline\n\
                        | Filing Type | Count / Value |\n\
                        |---|---|\n\
                        | Approved Quotations (QT) | **{qt_approved}/{qt_total}** (**{approval_rate}%** conversion) |\n\
                        | Approved Pipeline Value | **{}** |\n\
                        | Local Orders (LO) Total | **{}** |\n\
                        | Service Orders (SO) Count | **{so_cnt}** |",
                        fmt_rm_f64(approved_pipe),
                        fmt_rm_f64(lo_total)
                    )
                };
                sections.push(block);
            }
            "fixed_assets_ca" => {
                sec_num += 1;
                let asset_status = if fa_cnt == 0 {
                    if is_ms {
                        format!(
                            "> **Status Aset Semasa:** **0 aset aktif** direkodkan (Kos: **{}**, Elaun Modal Terkumpul: **{}**). Ini peluang pengoptimuman cukai: peralatan kerja IT (komputer riba, alat diagnostik, pelayan) layak menuntut **20% IA + 40% AA** (hapus kira penuh dalam 2 tahun), manakala kos operasi harian (internet, alat ganti, perisian langganan) ditolak 100% serta-merta di bawah **Seksyen 33 Borang B**.",
                            fmt_rm_f64(fa_cost), fmt_rm_f64(fa_ca)
                        )
                    } else {
                        format!(
                            "> **Current Asset Portfolio:** **0 active fixed assets** recorded (Cost: **{}**, Accumulated CA: **{}**). Optimization rule: deduct recurring operating costs (parts, internet, software subscriptions, fuel) 100% immediately under **Form B Section 33**, and capitalize durable business equipment (workstations, diagnostic rigs, servers) in **Fixed Assets** to claim **Schedule 3 Capital Allowance (20% IA + 40% AA for ICT)**.",
                            fmt_rm_f64(fa_cost), fmt_rm_f64(fa_ca)
                        )
                    }
                } else if is_ms {
                    format!(
                        "> **Status Aset Semasa:** **{fa_cnt} aset aktif** | Jumlah Kos: **{}** | Elaun Modal Terkumpul (Accumulated CA): **{}** | Baki Perbelanjaan (Residual Expenditure): **{}**.",
                        fmt_rm_f64(fa_cost), fmt_rm_f64(fa_ca), fmt_rm_f64(fa_res)
                    )
                } else {
                    format!(
                        "> **Current Asset Portfolio:** **{fa_cnt} active assets** | Total Cost: **{}** | Accumulated Schedule 3 CA: **{}** | Residual Expenditure: **{}**.",
                        fmt_rm_f64(fa_cost), fmt_rm_f64(fa_ca), fmt_rm_f64(fa_res)
                    )
                };

                let block = if is_ms {
                    format!(
                        "### {sec_num}. Pengoptimuman Borang B (Sek. 33) lwn. Elaun Modal Jadual 3 (Schedule 3 Capital Allowance)\n\
                        | Kategori | Perbelanjaan Dibenarkan (Borang B Sek. 33) | Elaun Modal LHDN (Jadual 3 CA) |\n\
                        |---|---|---|\n\
                        | **ICT & Komputer** | Langganan perisian, domain, internet (100% tahun semasa) | **20% IA / 40% AA** (hapus kira 2 tahun) |\n\
                        | **Loji & Mesin (Plant & Machinery)** | Penyelenggaraan & alat ganti kecil | **20% IA / 14% AA** |\n\
                        | **Kenderaan Bermotor (Motor Vehicles)** | Petrol, tol, servis perjalanan kerja | **20% IA / 20% AA** (had kelayakan LHDN) |\n\
                        | **Perabot & Kelengkapan Pejabat** | Alat tulis & barang habis guna | **20% IA / 10% AA** |\n\n\
                        {asset_status}"
                    )
                } else {
                    format!(
                        "### {sec_num}. LHDN Form B Allowable Expenses (Sec. 33) vs. Schedule 3 Capital Allowance\n\
                        | Category | Form B Allowable Expense (Sec. 33) | LHDN Schedule 3 Capital Allowance |\n\
                        |---|---|---|\n\
                        | **ICT & Computers** | Software subscriptions, cloud, internet (100% immediate) | **20% IA / 40% AA** (2-year full write-off) |\n\
                        | **Plant & Machinery** | Repairs, calibration, replacement parts | **20% IA / 14% AA** |\n\
                        | **Motor Vehicles** | Business fuel, tolls, parking, maintenance | **20% IA / 20% AA** (qualifying cap applies) |\n\
                        | **Office Equipment & Furniture** | Stationery & low-value consumables | **20% IA / 10% AA** |\n\n\
                        {asset_status}"
                    )
                };
                sections.push(block);
            }
            "tcc_readiness" => {
                sec_num += 1;
                let checklist = tcc["checklist"].as_array().cloned().unwrap_or_default();
                let mut steps: Vec<(String, String)> = Vec::new();

                // 1. Prioritize OVERDUE / PENDING / IN_PROGRESS items directly from live SQLite TCC records
                for status_tier in ["OVERDUE", "PENDING", "IN_PROGRESS"] {
                    for it in &checklist {
                        let st = it["status"].as_str().unwrap_or("PENDING");
                        if st == status_tier {
                            let item_title = it["item"].as_str().unwrap_or("LHDN Compliance Item");
                            let due = it["due"].as_str().unwrap_or("");
                            let target = if due.is_empty() {
                                format!("`{st}`")
                            } else {
                                format!("`{st}` • Due {due}")
                            };
                            steps.push((item_title.to_string(), target));
                        }
                    }
                }

                // 2. Append live data-driven remediation actions based on real SQLite gaps
                if receipt_pct < 100 {
                    steps.push((
                        if is_ms {
                            format!("Lampirkan resit digital 7 tahun bagi semua entri tunai (liputan semasa: **{receipt_pct}%**)")
                        } else {
                            format!("Attach 7-year audit receipts for all cashflow entries (current coverage: **{receipt_pct}%**)")
                        },
                        if is_ms { "Keutamaan Tinggi (Audit LHDN)".to_string() } else { "High Priority (LHDN Audit)".to_string() },
                    ));
                }
                if allowable_opex == 0.0 {
                    steps.push((
                        if is_ms {
                            "Rekod semua perbelanjaan operasi dibenarkan Sek. 33 (internet, petrol, alat ganti, perisian) dalam Cashflow & TCC".to_string()
                        } else {
                            "Log all legitimate Section 33 business expenses (internet, fuel, parts, software) in Cashflow & TCC".to_string()
                        },
                        if is_ms { "Berterusan (Kurangkan Cukai)".to_string() } else { "Ongoing (Tax Reduction)".to_string() },
                    ));
                }
                if fa_cnt == 0 {
                    steps.push((
                        if is_ms {
                            "Daftar peralatan IT / kelengkapan perniagaan pertama di modul Fixed Assets untuk tuntut Jadual 3 CA (20% IA / 40% AA)".to_string()
                        } else {
                            "Register qualifying ICT / office equipment in Fixed Assets to unlock Schedule 3 CA (20% IA / 40% AA)".to_string()
                        },
                        if is_ms { "Sebaik Pembelian Aset".to_string() } else { "Upon Asset Acquisition".to_string() },
                    ));
                }
                if top_client_share >= 70.0 {
                    steps.push((
                        if is_ms {
                            format!("Pelbagaikan asas pelanggan (2–3 akaun SME baharu) untuk turunkan risiko penumpuan {top_client_share:.0}%")
                        } else {
                            format!("Diversify client base (onboard 2–3 new SME accounts) to reduce {top_client_share:.0}% concentration risk")
                        },
                        if is_ms { "Sasaran 90 Hari".to_string() } else { "90-Day Target".to_string() },
                    ));
                }
                if unpaid_cnt > 0 {
                    steps.push((
                        if is_ms {
                            format!("Susuli {unpaid_cnt} invois belum dibayar ({}) dan kemas kini status kepada `Paid`", fmt_rm_f64(unpaid_rm))
                        } else {
                            format!("Collect {unpaid_cnt} unpaid invoice(s) ({}) and mark `Paid` to sync Cashflow", fmt_rm_f64(unpaid_rm))
                        },
                        if is_ms { "Segera".to_string() } else { "Immediate".to_string() },
                    ));
                }
                steps.push((
                    if is_ms {
                        "Jalankan semakan pematuhan LHDN & padanan penyata bank setiap suku tahun (quarterly reconciliation)".to_string()
                    } else {
                        "Run quarterly LHDN compliance & bank-statement reconciliation inside Cashflow & TCC".to_string()
                    },
                    if is_ms { "Setiap Suku Tahun".to_string() } else { "Quarterly".to_string() },
                ));
                steps.push((
                    if is_ms {
                        "Sahkan profil MyTax / e-Invois (TIN & kod MSIC) serta eksport ringkasan Borang B sebelum tarikh akhir 30 Jun".to_string()
                    } else {
                        "Verify MyTax / MyInvois TIN & MSIC profile and export Form B summary prior to June 30 deadline".to_string()
                    },
                    format!("YA {tax_year} Filing"),
                ));

                // Include already COMPLIANT items at the bottom if fewer than 10 steps
                for it in &checklist {
                    if steps.len() >= 10 {
                        break;
                    }
                    if it["status"].as_str() == Some("COMPLIANT") {
                        let item_title = it["item"].as_str().unwrap_or("");
                        steps.push((
                            if is_ms {
                                format!("Kekalkan pematuhan: {item_title}")
                            } else {
                                format!("Maintain compliance: {item_title}")
                            },
                            "`COMPLIANT`".to_string(),
                        ));
                    }
                }
                steps.truncate(10);

                let table_rows: Vec<String> = steps
                    .iter()
                    .enumerate()
                    .map(|(idx, (action, target))| format!("| **{}** | {} | {} |", idx + 1, action, target))
                    .collect();

                let block = if is_ms {
                    format!(
                        "### {sec_num}. Senarai Semak Tindakan Keutamaan ke 100% Kesediaan TCC (Semasa: **{tcc_score}%**)\n\
                        | Langkah | Tindakan Keutamaan (Priority Action) | Status / Sasaran |\n\
                        |---|---|---|\n\
                        {}",
                        table_rows.join("\n")
                    )
                } else {
                    format!(
                        "### {sec_num}. Prioritized Action Checklist to Reach 100% LHDN TCC Readiness (Current: **{tcc_score}%**)\n\
                        | Step | Priority Action | Status / Target |\n\
                        |---|---|---|\n\
                        {}",
                        table_rows.join("\n")
                    )
                };
                sections.push(block);
            }
            _ => {}
        }
    }

    let hw_tag = if delib.npu_hardware_active {
        "XDNA 1 NPU (VitisAI EP)"
    } else {
        "ONNX INT8 CPU (0% GPU)"
    };
    let footer = format!(
        "[{hw_tag} • {} passes • {} sections • {:.1} ms]",
        delib.npu_passes, sec_num, delib.latency_ms
    );

    format!("{thought}\n\n{}\n\n{footer}", sections.join("\n\n"))
}

/// Deterministic, zero-hallucination response formatter driven by ONNX semantic intent classification.
pub fn format_npu_intent_reply(
    intent: &str,
    user_prompt: &str,
    language: &str,
    ctx: &Value,
    confidence: f64,
    latency_ms: f64,
    npu_hw: bool,
) -> String {
    let is_ms = language == "ms";
    let mode_tag = if npu_hw {
        "XDNA 1 NPU (VitisAI EP)"
    } else {
        "ONNX INT8 CPU (0% GPU)"
    };
    let lower_prompt = user_prompt.to_lowercase();

    let f = &ctx["filings_summary"];
    let cf = &ctx["cashflow_ytd"];
    let fc = &ctx["rule_based_forecast"];
    let fa = &ctx["fixed_assets_summary"];
    let tcc = &ctx["tcc_readiness"];
    let lc = &ctx["local_context"];

    let body = match intent {
        "greeting_smalltalk" => {
            if is_ms {
                format!(
                    "Hai! Saya sihat dan sedia membantu menggunakan enjin ringan {mode_tag}. Tanya saya tentang aliran tunai (cashflow), ramalan hasil (revenue forecast), invois belum dibayar (unpaid invoice), aset tetap (fixed assets), atau status TCC LHDN anda."
                )
            } else {
                format!(
                    "Hi! I'm doing great and running cleanly on {mode_tag} with 0% GPU usage. Ask me about your revenue forecast, cashflow, unpaid invoices, top clients, fixed assets, or Malaysia LHDN TCC readiness!"
                )
            }
        }
        "weather_time" => {
            let dt = lc["current_datetime"].as_str().unwrap_or("-");
            let dow = lc["day_of_week"].as_str().unwrap_or("");
            if is_ms {
                format!(
                    "Sekarang ialah {dow}, {dt} (MYT). Mod tempatan {mode_tag} berjalan secara luar talian (offline-first) tanpa sensor cuaca langsung (live weather) — tukar ke Cloud AI API untuk semakan cuaca internet masa nyata (real-time)."
                )
            } else {
                format!(
                    "It is currently {dow}, {dt} (MYT). Local {mode_tag} runs offline-first without live weather feeds — switch to Cloud AI API whenever you want live Google Search weather."
                )
            }
        }
        "revenue_forecast" => {
            let f30 = fmt_rm(&fc["forecast_30d_revenue_rm"]);
            let f90 = fmt_rm(&fc["forecast_90d_revenue_rm"]);
            let f180 = fmt_rm(&fc["forecast_180d_revenue_rm"]);
            let base = fmt_rm(&fc["baseline_monthly_inflow_rm"]);
            if is_ms {
                format!(
                    "### Ramalan Hasil (Revenue Forecast)\n- **Asas aliran masuk bulanan (monthly baseline):** **{base}**\n- **Anggaran 30 hari:** **{f30}**\n- **Anggaran 90 hari:** **{f90}**\n- **Anggaran 180 hari:** **{f180}**\n\n*Nota: Anggaran ini berdasarkan purata bergerak & akaun belum terima (accounts receivable), bukan jaminan jualan.*"
                )
            } else {
                format!(
                    "### Revenue Forecast\n- **Monthly inflow baseline:** **{base}**\n- **30-day estimate:** **{f30}**\n- **90-day estimate:** **{f90}**\n- **180-day estimate:** **{f180}**\n\n*Note: Estimates combine weighted moving average, unpaid receivables, and approved quotations — not guaranteed revenue.*"
                )
            }
        }
        "cashflow_summary" => {
            let yr = cf["tax_year"].as_i64().unwrap_or(2026);
            let inc = fmt_rm(&cf["gross_income_rm"]);
            let cogs = fmt_rm(&cf["cogs_rm"]);
            let opex = fmt_rm(&cf["allowable_expenses_rm"]);
            let adj = fmt_rm(&cf["adjusted_income_rm"]);
            let rcpt = cf["receipt_coverage_pct"].as_i64().unwrap_or(0);
            if is_ms {
                format!(
                    "### Ringkasan Aliran Tunai (Cashflow Summary) — YA {yr}\n- **Pendapatan kasar (gross income):** **{inc}**\n- **Kos barangan (COGS):** **{cogs}**\n- **Perbelanjaan dibenarkan (allowable expenses):** **{opex}**\n- **Pendapatan terlaras (adjusted income):** **{adj}**\n- **Liputan resit audit 7 tahun (receipt coverage):** **{rcpt}%**"
                )
            } else {
                format!(
                    "### Cashflow Summary — YA {yr}\n- **Gross Income:** **{inc}**\n- **Direct Parts / COGS:** **{cogs}**\n- **Allowable OpEx (Sec. 33):** **{opex}**\n- **Est. Adjusted Income:** **{adj}**\n- **7-Year Receipt Coverage:** **{rcpt}%**"
                )
            }
        }
        "unpaid_invoices" => {
            let cnt = f["invoices_unpaid_count"].as_i64().unwrap_or(0);
            let amt = fmt_rm(&f["receivables_unpaid_rm"]);
            let paid = f["invoices_paid_count"].as_i64().unwrap_or(0);
            if is_ms {
                format!(
                    "### Status Invois (Invoices)\n- **Invois belum dibayar (unpaid invoices):** **{cnt}** (**{amt}**)\n- **Invois telah dibayar (paid invoices):** **{paid}**\n\n*Cadangan: Susuli pelanggan bagi invois belum dibayar supaya aliran tunai (cashflow) dikemas kini secara automatik.*"
                )
            } else {
                format!(
                    "### Invoice Receivables Status\n- **Unpaid Invoices:** **{cnt}** (**{amt}**)\n- **Paid Invoices:** **{paid}**\n\n*Tip: Follow up unpaid invoices and mark them Paid once settled to auto-record Cashflow & Form B income.*"
                )
            }
        }
        "top_clients" => {
            let clients = ctx["top_clients"].as_array().cloned().unwrap_or_default();
            if clients.is_empty() {
                if is_ms {
                    "Tiada rekod pelanggan (customer records) dalam pangkalan data lagi.".to_string()
                } else {
                    "No customer billing records found in SQLite yet.".to_string()
                }
            } else {
                let mut lines = Vec::new();
                for c in clients.iter().take(5) {
                    let name = c["name"].as_str().unwrap_or("Client");
                    let billed = fmt_rm(&c["total_billed_rm"]);
                    let unpaid = fmt_rm(&c["unpaid_rm"]);
                    let marker = if lower_prompt.contains(&name.to_lowercase()) {
                        " ★"
                    } else {
                        ""
                    };
                    lines.push(format!("- **{name}{marker}:** Billed **{billed}** | Unpaid **{unpaid}**"));
                }
                if is_ms {
                    format!("### Pelanggan Utama (Top Clients)\n{}", lines.join("\n"))
                } else {
                    format!("### Top Clients (Revenue & Receivables)\n{}", lines.join("\n"))
                }
            }
        }
        "quotations_pipeline" => {
            let qt_tot = f["quotations_total"].as_i64().unwrap_or(0);
            let qt_app = f["quotations_approved"].as_i64().unwrap_or(0);
            let rate = f["approval_rate_pct"].as_i64().unwrap_or(0);
            let pipe = fmt_rm(&f["approved_pipeline_rm"]);
            let lo = fmt_rm(&f["local_orders_total_rm"]);
            let so = f["service_orders_count"].as_i64().unwrap_or(0);
            if is_ms {
                format!(
                    "### Ringkasan Sebut Harga (Quotations Pipeline)\n- **Sebut harga diluluskan (approved QT):** **{qt_app}/{qt_tot}** (**{rate}%**)\n- **Nilai saluran (pipeline value):** **{pipe}**\n- **Jumlah Pesanan Tempatan (Local Orders):** **{lo}**\n- **Bilangan Pesanan Servis (Service Orders):** **{so}**"
                )
            } else {
                format!(
                    "### Quotations & Orders Pipeline\n- **Approved Quotations:** **{qt_app}/{qt_tot}** (**{rate}%** conversion)\n- **Approved Pipeline Value:** **{pipe}**\n- **Total Local Orders (LO):** **{lo}**\n- **Service Orders (SO):** **{so}**"
                )
            }
        }
        "fixed_assets_ca" => {
            let cnt = fa["active_count"].as_i64().unwrap_or(0);
            let cost = fmt_rm(&fa["total_cost_rm"]);
            let ca = fmt_rm(&fa["accumulated_schedule3_ca_rm"]);
            let res = fmt_rm(&fa["residual_expenditure_rm"]);
            if is_ms {
                format!(
                    "### Aset Tetap (Fixed Assets) & Elaun Modal Jadual 3 (Schedule 3 CA)\n- **Aset aktif:** **{cnt}**\n- **Jumlah kos pembelian (total cost):** **{cost}**\n- **Elaun modal terkumpul (accumulated CA):** **{ca}**\n- **Baki perbelanjaan (residual expenditure):** **{res}**\n- **Kadar LHDN ICT/Komputer:** **20% IA / 40% AA**"
                )
            } else {
                format!(
                    "### Fixed Assets & LHDN Schedule 3 Capital Allowance\n- **Active Assets:** **{cnt}**\n- **Total Purchase Cost:** **{cost}**\n- **Accumulated Capital Allowance (IA/AA):** **{ca}**\n- **Residual Expenditure:** **{res}**\n- **LHDN ICT / Computers Rate:** **20% IA / 40% AA** (2-year write-off)"
                )
            }
        }
        "tcc_readiness" => {
            let score = tcc["score_pct"].as_i64().unwrap_or(0);
            let items = tcc["checklist"].as_array().cloned().unwrap_or_default();
            let lines: Vec<String> = items
                .iter()
                .map(|it| {
                    format!(
                        "- **`{}`** {}",
                        it["status"].as_str().unwrap_or("PENDING"),
                        it["item"].as_str().unwrap_or("")
                    )
                })
                .collect();
            if is_ms {
                format!(
                    "### Kesediaan Sijil Pematuhan Cukai (Tax Compliance Certificate / TCC): **{score}%**\n{}",
                    lines.join("\n")
                )
            } else {
                format!(
                    "### Malaysia LHDN TCC Readiness Score: **{score}%**\n{}",
                    lines.join("\n")
                )
            }
        }
        _ => {
            let inv = fmt_rm(&f["invoices_total_rm"]);
            let unpaid = fmt_rm(&f["receivables_unpaid_rm"]);
            let f90 = fmt_rm(&fc["forecast_90d_revenue_rm"]);
            let score = tcc["score_pct"].as_i64().unwrap_or(0);
            if is_ms {
                format!(
                    "### Ringkasan Perniagaan (Overview)\n- **Jumlah bil invois (total billed):** **{inv}**\n- **Belum dibayar (unpaid):** **{unpaid}**\n- **Ramalan 90 hari (90-day forecast):** **{f90}**\n- **Skor TCC LHDN:** **{score}%**"
                )
            } else {
                format!(
                    "### Business Quick Overview\n- **Total Invoiced:** **{inv}**\n- **Unpaid Receivables:** **{unpaid}**\n- **90-Day Forecast:** **{f90}**\n- **TCC Readiness:** **{score}%**"
                )
            }
        }
    };

    let conf_pct = (confidence * 100.0).round() as i64;
    format!(
        "{body}\n\n[Intent: {intent} • {conf_pct}% • {latency_ms:.1} ms • {mode_tag}]"
    )
}

/// Calls only the AMD XDNA 1 NPU `/deliberate` endpoint for fast hardware semantic filtering
/// and clause decomposition (used by hybrid `NPU 1st → iGPU/Cloud 2nd` pipelines).
pub async fn deliberate_npu_only(
    ssm_root: &Path,
    user_prompt: &str,
) -> Result<DeliberationResponse, String> {
    let status = ensure_npu_server_running(ssm_root).await?;
    let client = Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    let delib_resp = client
        .post(format!("{NPU_BASE_URL}/deliberate"))
        .json(&json!({ "text": user_prompt }))
        .send()
        .await
        .map_err(|e| format!("NPU deliberation filter failed: {e}"))?;

    if !delib_resp.status().is_success() {
        return Err(format!("NPU deliberate HTTP {}", delib_resp.status()));
    }

    let mut delib: DeliberationResponse = delib_resp
        .json()
        .await
        .map_err(|e| format!("Invalid NPU deliberation JSON: {e}"))?;
    delib.npu_hardware_active = delib.npu_hardware_active || status.npu_hardware_active;
    Ok(delib)
}

/// Runs real autoregressive token generation using SmolLM2-135M-Instruct with its
/// 28.3M-parameter lm_head ([1,576] -> [1,49152]) executing on AMD XDNA 1 NPU 0.
pub async fn generate_via_smollm2_npu(
    ssm_root: &Path,
    system_prompt: &str,
    user_prompt: &str,
    max_new_tokens: usize,
) -> Result<SmolLm2Response, String> {
    ensure_npu_server_running(ssm_root).await?;
    let client = Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(format!("{NPU_BASE_URL}/generate_smollm2"))
        .json(&json!({
            "system_prompt": system_prompt,
            "user_prompt": user_prompt,
            "max_new_tokens": max_new_tokens,
            "temperature": 0.2
        }))
        .send()
        .await
        .map_err(|e| format!("SmolLM2 NPU request failed: {e}"))?;

    if !resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("SmolLM2 NPU HTTP error: {body}"));
    }

    resp.json::<SmolLm2Response>()
        .await
        .map_err(|e| format!("Invalid SmolLM2 NPU JSON: {e}"))
}

pub async fn answer_via_npu_engine(
    ssm_root: &Path,
    ctx: Value,
    user_prompt: &str,
    language: &str,
) -> Result<(String, String), String> {
    let status = ensure_npu_server_running(ssm_root).await?;
    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    // Primary path: Multi-pass adaptive deliberation on AMD XDNA 1 NPU
    let delib_resp = client
        .post(format!("{NPU_BASE_URL}/deliberate"))
        .json(&json!({ "text": user_prompt }))
        .send()
        .await
        .map_err(|e| format!("NPU deliberation failed: {e}"))?;

    if delib_resp.status().is_success() {
        let delib: DeliberationResponse = delib_resp
            .json()
            .await
            .map_err(|e| format!("Invalid NPU deliberation JSON: {e}"))?;
        let is_deep = delib.mode == "deep";
        let npu_hw = delib.npu_hardware_active || status.npu_hardware_active;
        let reply = synthesize_deliberative_npu_reply(&delib, user_prompt, language, &ctx);
        let badge = if npu_hw {
            if is_deep {
                format!("VitisAI XDNA 1 NPU • Deep ({} passes)", delib.npu_passes)
            } else {
                "VitisAI XDNA 1 NPU • multilingual-e5-small".to_string()
            }
        } else if is_deep {
            format!("ONNX INT8 CPU • Deep ({} passes, 0% GPU)", delib.npu_passes)
        } else {
            "ONNX INT8 CPU • multilingual-e5-small (0% GPU)".to_string()
        };
        return Ok((reply, badge));
    }

    // Legacy fallback if an older npu_server.py without /deliberate is running
    if delib_resp.status().as_u16() != 404 {
        return Err(format!("NPU deliberate HTTP {}", delib_resp.status()));
    }

    let resp = client
        .post(format!("{NPU_BASE_URL}/classify_intent"))
        .json(&json!({ "text": user_prompt }))
        .send()
        .await
        .map_err(|e| format!("NPU intent classification failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("NPU classify HTTP {}", resp.status()));
    }

    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let intent = val["intent"].as_str().unwrap_or("general_overview");
    let conf = val["confidence"].as_f64().unwrap_or(0.0);
    let latency_ms = val["latency_ms"].as_f64().unwrap_or(0.0);
    let npu_hw = val["npu_hardware_active"].as_bool().unwrap_or(false);

    let reply = format_npu_intent_reply(
        intent,
        user_prompt,
        language,
        &ctx,
        conf,
        latency_ms,
        npu_hw,
    );

    let badge = if status.npu_hardware_active {
        "VitisAI XDNA 1 NPU • multilingual-e5-small".to_string()
    } else {
        "ONNX INT8 CPU • multilingual-e5-small (0% GPU)".to_string()
    };

    Ok((reply, badge))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chatbot::build_rule_based_context;
    use crate::db::init_database;
    use rusqlite::{params, Connection};
    use std::fs;
    use std::path::PathBuf;

    fn make_isolated_npu_test_db(label: &str) -> (PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!(
            "ferrodesk_npu_test_{}_{}",
            label,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp npu test dir");
        let conn = init_database(&dir).expect("init isolated npu test DB");
        conn.execute(
            "UPDATE company_profile
             SET company_name = 'Your Company',
                 ssm_reg_no = '202601000001',
                 setup_completed = 1
             WHERE id = 1",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO contacts (contact_type, name, phone, email)
             VALUES ('CUSTOMER', 'Sample Client', '012-0000000', 'user@example.com')",
            [],
        )
        .unwrap();
        let cid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO documents (doc_type, doc_no, contact_id, issue_date, subtotal_sen, discount_sen, total_sen, status)
             VALUES ('INV', 'INV-COMP-0001', ?1, '2026-12-05', 45000, 0, 45000, 'Paid')",
            params![cid],
        )
        .unwrap();
        (dir, conn)
    }

    #[test]
    fn test_format_npu_intent_replies_en_and_ms() {
        let (tmp_root, conn) = make_isolated_npu_test_db("intent_replies");
        let ctx = build_rule_based_context(&conn, "NPU_XDNA1").unwrap();

        let en = format_npu_intent_reply("revenue_forecast", "forecast 90 days", "en", &ctx, 0.91, 8.2, false);
        assert!(en.contains("**90-day estimate:** **RM"));
        assert!(en.contains("0% GPU"));

        let ms = format_npu_intent_reply("tcc_readiness", "semak tcc", "ms", &ctx, 0.87, 7.5, true);
        assert!(ms.contains("Tax Compliance Certificate / TCC"));
        assert!(ms.contains("XDNA 1 NPU (VitisAI EP)"));

        let cli = format_npu_intent_reply("top_clients", "status Sample Client", "en", &ctx, 0.82, 6.4, false);
        assert!(cli.contains("Sample Client ★"));

        drop(conn);
        let _ = fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn test_deliberative_npu_quick_and_deep_synthesis() {
        let (tmp_root, conn) = make_isolated_npu_test_db("deliberative");
        let ctx = build_rule_based_context(&conn, "NPU_XDNA1").unwrap();

        // 1. Quick mode stays concise with collapsible thought box
        let quick = DeliberationResponse {
            mode: "quick".to_string(),
            primary_intent: "greeting_smalltalk".to_string(),
            activated_intents: vec![ActivatedIntent {
                intent: "greeting_smalltalk".to_string(),
                confidence: 0.98,
                raw_score: 0.92,
                matched_clause: "Hi how are you?".to_string(),
            }],
            clause_trace: vec![ClauseTrace {
                clause: "Hi how are you?".to_string(),
                intent: "greeting_smalltalk".to_string(),
                confidence: 0.98,
            }],
            npu_passes: 1,
            provider: "VitisAIExecutionProvider".to_string(),
            npu_hardware_active: true,
            latency_ms: 14.2,
        };
        let quick_out = synthesize_deliberative_npu_reply(&quick, "Hi how are you?", "en", &ctx);
        assert!(quick_out.contains("<npu_thought>"));
        assert!(quick_out.contains("Quick Pass"));
        assert!(quick_out.contains("0% GPU usage"));

        // 2. Deep Multi-Pass mode synthesizes full executive Markdown tables & checklist
        let deep = DeliberationResponse {
            mode: "deep".to_string(),
            primary_intent: "executive_plan".to_string(),
            activated_intents: vec![
                ActivatedIntent {
                    intent: "revenue_forecast".to_string(),
                    confidence: 0.94,
                    raw_score: 0.88,
                    matched_clause: "compare Conservative, Baseline, and Optimistic 30/90/180-day revenue scenarios".to_string(),
                },
                ActivatedIntent {
                    intent: "top_clients".to_string(),
                    confidence: 0.91,
                    raw_score: 0.86,
                    matched_clause: "analyze client concentration risk for Sample Client".to_string(),
                },
                ActivatedIntent {
                    intent: "fixed_assets_ca".to_string(),
                    confidence: 0.89,
                    raw_score: 0.85,
                    matched_clause: "optimize Malaysia LHDN Form B allowable expenses vs Schedule 3 Capital Allowance".to_string(),
                },
                ActivatedIntent {
                    intent: "tcc_readiness".to_string(),
                    confidence: 0.95,
                    raw_score: 0.90,
                    matched_clause: "prioritized 10-step action checklist to reach 100% TCC readiness".to_string(),
                },
            ],
            clause_trace: vec![
                ClauseTrace {
                    clause: "compare Conservative, Baseline, and Optimistic 30/90/180-day revenue scenarios".to_string(),
                    intent: "revenue_forecast".to_string(),
                    confidence: 0.94,
                },
                ClauseTrace {
                    clause: "analyze client concentration risk for Sample Client".to_string(),
                    intent: "top_clients".to_string(),
                    confidence: 0.91,
                },
            ],
            npu_passes: 5,
            provider: "VitisAIExecutionProvider".to_string(),
            npu_hardware_active: true,
            latency_ms: 48.6,
        };
        let prompt = "Build a 6-month executive plan for Sample Client with Form B vs Schedule 3 CA and TCC checklist";
        let deep_en = synthesize_deliberative_npu_reply(&deep, prompt, "en", &ctx);
        assert!(deep_en.contains("Deep Multi-Pass • 5 XDNA 1 passes • 4 dimensions"));
        assert!(deep_en.contains("Conservative (0.75×)"));
        assert!(deep_en.contains("Sample Client ★"));
        assert!(deep_en.contains("20% IA / 40% AA"));
        assert!(deep_en.contains("Prioritized Action Checklist"));
        assert!(deep_en.contains("[XDNA 1 NPU (VitisAI EP) • 5 passes • 4 sections"));

        let deep_ms = synthesize_deliberative_npu_reply(&deep, prompt, "ms", &ctx);
        assert!(deep_ms.contains("Proses Pemikiran NPU"));
        assert!(deep_ms.contains("Konservatif (0.75×)"));
        assert!(deep_ms.contains("Elaun Modal LHDN (Jadual 3 CA)"));
        assert!(deep_ms.contains("Senarai Semak Tindakan Keutamaan"));

        drop(conn);
        let _ = fs::remove_dir_all(&tmp_root);
    }
}
