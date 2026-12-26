use chrono::{Datelike, Local, NaiveDate};
use reqwest::Client;
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::Duration;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const EMBEDDED_GUARDRAILS: &str = include_str!("../../config/AGENT_GUARDRAILS.md");
const MAX_ACTIVE_MESSAGES: usize = 16; // > 8 turns triggers rolling compression
const COMPRESS_CHUNK: usize = 8;

#[derive(Serialize, Clone, Debug)]
pub struct ChatMessageRecord {
    pub id: i64,
    pub session_id: String,
    pub role: String,
    pub language: String,
    pub content: String,
    pub engine_used: Option<String>,
    pub created_at: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct ChatReplyResult {
    pub user_message: ChatMessageRecord,
    pub assistant_message: ChatMessageRecord,
    pub model_used: String,
    pub compressed_archive_path: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct ChatArchiveInfo {
    pub filename: String,
    pub relative_path: String,
    pub size_bytes: u64,
}

pub fn load_guardrails(ssm_root: &Path) -> String {
    let p = ssm_root
        .join("Automation")
        .join("config")
        .join("AGENT_GUARDRAILS.md");
    fs::read_to_string(p).unwrap_or_else(|_| EMBEDDED_GUARDRAILS.to_string())
}

fn round_rm(sen: i64) -> f64 {
    ((sen as f64) / 100.0 * 100.0).round() / 100.0
}

/// Builds a compact, token-efficient JSON summary directly from SQLite using rule-based math.
/// Strictly excludes API tokens, bank account numbers, phone numbers, emails, NRIC/TIN.
/// Keeps Client Names (e.g., Sample Client) as requested by the business owner.
pub fn build_rule_based_context(conn: &Connection, active_engine: &str) -> Result<Value, String> {
    let now = Local::now();
    let cur_year = now.year() as i64;
    let as_of = now.format("%Y-%m-%d").to_string();
    let is_cloud = active_engine.trim().eq_ignore_ascii_case("CLOUD_GEMINI");

    let (company_name, ssm_reg_no): (String, String) = conn
        .query_row(
            "SELECT COALESCE(NULLIF(TRIM(company_name), ''), 'Your Company'), ssm_reg_no FROM company_profile WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_else(|_| ("Your Company".to_string(), "".to_string()));

    // Filings summary
    let qt_total: i64 = conn
        .query_row("SELECT COUNT(*) FROM documents WHERE doc_type = 'QT'", [], |r| r.get(0))
        .unwrap_or(0);
    let qt_approved: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM documents WHERE doc_type = 'QT' AND status = 'Approved'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let qt_approved_val: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_sen), 0) FROM documents WHERE doc_type = 'QT' AND status = 'Approved'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let inv_total_val: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_sen), 0) FROM documents WHERE doc_type = 'INV'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let inv_paid_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM documents WHERE doc_type = 'INV' AND status = 'Paid'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let inv_unpaid_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM documents WHERE doc_type = 'INV' AND status IN ('Unpaid','Overdue','Sent')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let inv_unpaid_val: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_sen), 0) FROM documents WHERE doc_type = 'INV' AND status IN ('Unpaid','Overdue','Sent')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let lo_total_val: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_sen), 0) FROM documents WHERE doc_type = 'LO'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let so_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM documents WHERE doc_type IN ('SO_ITEMIZED','SO_PACKAGE')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    // Cashflow YTD
    let gross_income: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_sen), 0) FROM cashflow_entries WHERE tax_year = ?1 AND flow_type = 'INFLOW'",
            params![cur_year],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let cogs: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_sen), 0) FROM cashflow_entries WHERE tax_year = ?1 AND tax_category_code = 'EXP_COGS'",
            params![cur_year],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let allowable_opex: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(c.amount_sen), 0) FROM cashflow_entries c
             JOIN tax_categories t ON t.code = c.tax_category_code
             WHERE c.tax_year = ?1 AND c.flow_type = 'OUTFLOW' AND t.is_tax_allowable = 1 AND c.tax_category_code <> 'EXP_COGS'",
            params![cur_year],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let non_allowable: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(c.amount_sen), 0) FROM cashflow_entries c
             JOIN tax_categories t ON t.code = c.tax_category_code
             WHERE c.tax_year = ?1 AND c.flow_type = 'OUTFLOW' AND t.is_tax_allowable = 0",
            params![cur_year],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let cf_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM cashflow_entries WHERE tax_year = ?1",
            params![cur_year],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let receipt_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM cashflow_entries WHERE tax_year = ?1 AND receipt_path IS NOT NULL AND receipt_path <> ''",
            params![cur_year],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let net_profit = gross_income - cogs - allowable_opex;
    let gross_margin_pct = if gross_income > 0 {
        (((gross_income - cogs) as f64 / gross_income as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    let receipt_pct = if cf_count > 0 {
        (receipt_count * 100) / cf_count
    } else {
        0
    };

    // 6-month trend + weighted moving average forecast
    let mut monthly_trend = Vec::with_capacity(6);
    let mut rev_series = Vec::with_capacity(6);
    let mut exp_series = Vec::with_capacity(6);
    for back in (0..6).rev() {
        let mut y = now.year();
        let mut m = now.month() as i32 - back;
        while m <= 0 {
            m += 12;
            y -= 1;
        }
        let ym = format!("{y:04}-{m:02}");
        let label = NaiveDate::from_ymd_opt(y, m as u32, 1)
            .map(|d| d.format("%b %Y").to_string())
            .unwrap_or_else(|| ym.clone());
        let like_pat = format!("{ym}%");
        let inflow: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(amount_sen), 0) FROM cashflow_entries WHERE flow_type = 'INFLOW' AND entry_date LIKE ?1",
                params![like_pat],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let outflow: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(amount_sen), 0) FROM cashflow_entries WHERE flow_type = 'OUTFLOW' AND entry_date LIKE ?1",
                params![like_pat],
                |r| r.get(0),
            )
            .unwrap_or(0);
        rev_series.push(inflow);
        exp_series.push(outflow);
        monthly_trend.push(json!({
            "month": label,
            "inflow_rm": round_rm(inflow),
            "outflow_rm": round_rm(outflow),
            "net_rm": round_rm(inflow - outflow),
        }));
    }

    // Weighted average of non-zero recent months (fallback to billed invoices if cashflow empty)
    let weights = [1.0_f64, 1.0, 1.5, 2.0, 2.5, 3.0];
    let mut w_rev = 0.0;
    let mut w_exp = 0.0;
    let mut w_sum = 0.0;
    for i in 0..6 {
        if rev_series[i] > 0 || exp_series[i] > 0 {
            w_rev += rev_series[i] as f64 * weights[i];
            w_exp += exp_series[i] as f64 * weights[i];
            w_sum += weights[i];
        }
    }
    let monthly_avg_rev_sen = if w_sum > 0.0 {
        (w_rev / w_sum).round() as i64
    } else {
        inv_total_val
    };
    let monthly_avg_exp_sen = if w_sum > 0.0 {
        (w_exp / w_sum).round() as i64
    } else {
        0
    };

    let f30_rev = inv_unpaid_val + monthly_avg_rev_sen;
    let f90_rev = inv_unpaid_val + (monthly_avg_rev_sen * 3) + (qt_approved_val / 2);
    let f180_rev = inv_unpaid_val + (monthly_avg_rev_sen * 6) + qt_approved_val;

    // Top clients (keeps Name & Organization, NEVER phone/email/TIN/IC)
    let mut client_map: HashMap<i64, (String, String, i64, i64, i64)> = HashMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.name, COALESCE(c.organization_branch, ''), d.doc_type, d.status, d.total_sen
                 FROM contacts c
                 LEFT JOIN documents d ON d.contact_id = c.id
                 WHERE c.contact_type IN ('CUSTOMER', 'BOTH')",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows.filter_map(Result::ok) {
            let (cid, name, org, dtype, st, tot) = row;
            let entry = client_map.entry(cid).or_insert((name, org, 0, 0, 0));
            if dtype.as_deref() == Some("INV") {
                let amt = tot.unwrap_or(0);
                entry.2 += amt;
                entry.4 += 1;
                if matches!(st.as_deref(), Some("Unpaid") | Some("Overdue") | Some("Sent")) {
                    entry.3 += amt;
                }
            }
        }
    }
    let mut top_clients: Vec<Value> = client_map
        .into_values()
        .map(|(name, org, billed, unpaid, cnt)| {
            json!({
                "name": name,
                "organization": org,
                "total_billed_rm": round_rm(billed),
                "unpaid_rm": round_rm(unpaid),
                "invoice_count": cnt,
            })
        })
        .collect();
    top_clients.sort_by(|a, b| {
        b["total_billed_rm"]
            .as_f64()
            .unwrap_or(0.0)
            .partial_cmp(&a["total_billed_rm"].as_f64().unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    top_clients.truncate(8);

    // Fixed assets summary
    let fa_active_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM fixed_assets WHERE status = 'ACTIVE'", [], |r| r.get(0))
        .unwrap_or(0);
    let fa_total_cost: i64 = conn
        .query_row("SELECT COALESCE(SUM(purchase_cost_sen), 0) FROM fixed_assets", [], |r| r.get(0))
        .unwrap_or(0);
    let fa_acc_ca: i64 = conn
        .query_row("SELECT COALESCE(SUM(accumulated_ca_sen), 0) FROM fixed_assets", [], |r| r.get(0))
        .unwrap_or(0);
    let fa_residual: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(residual_exp_sen), 0) FROM fixed_assets WHERE status = 'ACTIVE'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let fa_bal_adj: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(COALESCE(balancing_adj_sen, 0)), 0) FROM fixed_assets",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    // TCC checklist summary
    let mut tcc_items = Vec::new();
    let mut tcc_score_sum = 0_i64;
    let mut tcc_total = 0_i64;
    {
        let mut stmt = conn
            .prepare(
                "SELECT title, status, COALESCE(due_date, '') FROM tcc_compliance_records WHERE tax_year = ?1 ORDER BY id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![cur_year], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows.filter_map(Result::ok) {
            let (title, st, due) = row;
            tcc_total += 1;
            tcc_score_sum += match st.as_str() {
                "COMPLIANT" => 100,
                "IN_PROGRESS" => 50,
                _ => 0,
            };
            tcc_items.push(json!({ "item": title, "status": st, "due": due }));
        }
    }
    let tcc_score_pct = if tcc_total > 0 {
        tcc_score_sum / tcc_total
    } else {
        0
    };

    let current_datetime = now.format("%Y-%m-%d %H:%M:%S").to_string();
    let day_of_week = now.format("%A").to_string();

    Ok(json!({
        "company_name": company_name,
        "ssm_reg_no": ssm_reg_no,
        "as_of_date": as_of,
        "currency": "MYR",
        "local_context": {
            "current_datetime": current_datetime,
            "day_of_week": day_of_week,
            "timezone": "Asia/Kuala_Lumpur (MYT, UTC+8)",
            "business_locations": ["Malaysia"],
            "small_talk_enabled": true,
            "cloud_web_access": is_cloud,
            "live_weather_available": is_cloud,
            "web_grounding_mode": if is_cloud {
                "Google Search Grounding (Cloud API)"
            } else {
                "Offline Local SQLite Only"
            }
        },
        "filings_summary": {
            "quotations_total": qt_total,
            "quotations_approved": qt_approved,
            "approval_rate_pct": if qt_total > 0 { (qt_approved * 100) / qt_total } else { 0 },
            "approved_pipeline_rm": round_rm(qt_approved_val),
            "invoices_total_rm": round_rm(inv_total_val),
            "invoices_paid_count": inv_paid_count,
            "invoices_unpaid_count": inv_unpaid_count,
            "receivables_unpaid_rm": round_rm(inv_unpaid_val),
            "local_orders_total_rm": round_rm(lo_total_val),
            "service_orders_count": so_count,
        },
        "cashflow_ytd": {
            "tax_year": cur_year,
            "gross_income_rm": round_rm(gross_income),
            "cogs_rm": round_rm(cogs),
            "allowable_expenses_rm": round_rm(allowable_opex),
            "non_allowable_addback_rm": round_rm(non_allowable),
            "gross_margin_pct": gross_margin_pct,
            "adjusted_income_rm": round_rm(net_profit),
            "entries_count": cf_count,
            "receipt_coverage_pct": receipt_pct,
        },
        "monthly_trend": monthly_trend,
        "rule_based_forecast": {
            "method": "weighted_moving_average + unpaid_receivables + approved_pipeline",
            "baseline_monthly_inflow_rm": round_rm(monthly_avg_rev_sen),
            "baseline_monthly_outflow_rm": round_rm(monthly_avg_exp_sen),
            "forecast_30d_revenue_rm": round_rm(f30_rev),
            "forecast_90d_revenue_rm": round_rm(f90_rev),
            "forecast_180d_revenue_rm": round_rm(f180_rev),
        },
        "top_clients": top_clients,
        "fixed_assets_summary": {
            "active_count": fa_active_count,
            "total_cost_rm": round_rm(fa_total_cost),
            "accumulated_schedule3_ca_rm": round_rm(fa_acc_ca),
            "residual_expenditure_rm": round_rm(fa_residual),
            "net_balancing_adj_rm": round_rm(fa_bal_adj),
        },
        "lhdn_schedule3_rates": {
            "ict_computers": "20% IA / 40% AA (2-year write-off)",
            "plant_machinery": "20% IA / 14% AA",
            "motor_vehicles": "20% IA / 20% AA",
            "office_furniture": "20% IA / 10% AA",
        },
        "tcc_readiness": {
            "score_pct": tcc_score_pct,
            "checklist": tcc_items,
        }
    }))
}

/// Defense-in-depth redactor preventing any accidental secret leak in LLM output.
pub fn redact_sensitive_text(text: &str, api_token: Option<&str>, bank_account_no: Option<&str>) -> String {
    let mut out = text.to_string();
    if let Some(tok) = api_token {
        let t = tok.trim();
        if t.len() >= 8 {
            out = out.replace(t, "[REDACTED_TOKEN]");
        }
    }
    if let Some(acct) = bank_account_no {
        let a = acct.trim();
        if a.len() >= 6 {
            out = out.replace(a, "[REDACTED_ACCOUNT]");
        }
    }
    out
}

pub fn load_chat_history(conn: &Connection, session_id: &str) -> Result<Vec<ChatMessageRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, session_id, role, language, content, engine_used, created_at
             FROM chat_messages
             WHERE session_id = ?1
             ORDER BY id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![session_id], |r| {
            Ok(ChatMessageRecord {
                id: r.get(0)?,
                session_id: r.get(1)?,
                role: r.get(2)?,
                language: r.get(3)?,
                content: r.get(4)?,
                engine_used: r.get(5)?,
                created_at: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

fn write_chat_zip(
    ssm_root: &Path,
    session_id: &str,
    messages: &[ChatMessageRecord],
    tag: &str,
) -> Result<String, String> {
    let dir = ssm_root.join("Database").join("chat_logs");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create chat_logs dir: {e}"))?;

    let ts = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let filename = format!("chat_{tag}_{ts}.zip");
    let zip_path = dir.join(&filename);
    let rel_path = format!("Database/chat_logs/{filename}");

    let json_payload = serde_json::to_string_pretty(&json!({
        "session_id": session_id,
        "archived_at": Local::now().to_rfc3339(),
        "message_count": messages.len(),
        "messages": messages,
    }))
    .map_err(|e| e.to_string())?;

    let mut md = format!("# FerroDesk AI Chat Archive ({session_id})\n\n");
    md.push_str(&format!("Archived: {}\nMessages: {}\n\n---\n\n", Local::now().format("%Y-%m-%d %H:%M:%S"), messages.len()));
    for m in messages {
        let label = match m.role.as_str() {
            "user" => "User",
            "assistant" => "Assistant",
            _ => "Compressed Summary",
        };
        md.push_str(&format!(
            "### {label} ({} | {})\n{}\n\n",
            m.language, m.created_at, m.content
        ));
    }

    let file = File::create(&zip_path).map_err(|e| format!("Failed to create chat ZIP: {e}"))?;
    let mut zw = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zw.start_file("conversation.json", opts)
        .map_err(|e| e.to_string())?;
    zw.write_all(json_payload.as_bytes())
        .map_err(|e| e.to_string())?;

    zw.start_file("transcript.md", opts)
        .map_err(|e| e.to_string())?;
    zw.write_all(md.as_bytes()).map_err(|e| e.to_string())?;

    zw.finish().map_err(|e| e.to_string())?;
    Ok(rel_path)
}

/// Compresses oldest 8 messages into a rolling summary row + ZIP archive when > 16 messages exist.
pub fn maybe_compress_old_messages(
    ssm_root: &Path,
    conn: &Connection,
    session_id: &str,
) -> Result<Option<String>, String> {
    let all = load_chat_history(conn, session_id)?;
    let regular: Vec<&ChatMessageRecord> = all.iter().filter(|m| m.role != "summary").collect();
    if regular.len() <= MAX_ACTIVE_MESSAGES {
        return Ok(None);
    }

    let chunk: Vec<ChatMessageRecord> = regular.iter().take(COMPRESS_CHUNK).map(|m| (*m).clone()).collect();
    let rel_zip = write_chat_zip(ssm_root, session_id, &chunk, "auto")?;

    let mut summary_lines = Vec::new();
    for m in &chunk {
        let clean = strip_npu_thought_block(&m.content);
        let short: String = clean.chars().take(120).collect();
        summary_lines.push(format!("{}: {}", m.role, short));
    }
    let summary_text = format!(
        "Archived {} older messages to {}. Topics: {}",
        chunk.len(),
        rel_zip,
        summary_lines.join(" | ")
    );

    conn.execute(
        "INSERT INTO chat_messages (session_id, role, language, content, engine_used)
         VALUES (?1, 'summary', 'en', ?2, 'COMPRESSOR')",
        params![session_id, summary_text],
    )
    .map_err(|e| e.to_string())?;

    for m in &chunk {
        let _ = conn.execute("DELETE FROM chat_messages WHERE id = ?1", params![m.id]);
    }

    Ok(Some(rel_zip))
}

pub fn archive_chat_session(
    ssm_root: &Path,
    conn: &Connection,
    session_id: &str,
) -> Result<String, String> {
    let messages = load_chat_history(conn, session_id)?;
    if messages.is_empty() {
        return Err("No chat messages to archive yet.".to_string());
    }
    let rel_zip = write_chat_zip(ssm_root, session_id, &messages, "manual")?;
    conn.execute(
        "DELETE FROM chat_messages WHERE session_id = ?1",
        params![session_id],
    )
    .map_err(|e| format!("Failed to reset chat session: {e}"))?;
    Ok(rel_zip)
}

pub fn clear_chat_session(conn: &Connection, session_id: &str) -> Result<usize, String> {
    conn.execute(
        "DELETE FROM chat_messages WHERE session_id = ?1",
        params![session_id],
    )
    .map_err(|e| format!("Failed to clear chat session: {e}"))
}

pub fn list_chat_archives(ssm_root: &Path) -> Vec<ChatArchiveInfo> {
    let dir = ssm_root.join("Database").join("chat_logs");
    let mut items = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries.filter_map(Result::ok) {
            let p = e.path();
            if p.is_file()
                && p.extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case("zip"))
                    .unwrap_or(false)
            {
                if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                    let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                    items.push(ChatArchiveInfo {
                        filename: fname.to_string(),
                        relative_path: format!("Database/chat_logs/{fname}"),
                        size_bytes: size,
                    });
                }
            }
        }
    }
    items.sort_by(|a, b| b.filename.cmp(&a.filename));
    items
}

/// Formats the deterministic SQLite metrics into a zero-braces plain-English brief
/// so smaller local LLMs (3B-8B) never mimic raw JSON syntax and save prompt tokens.
pub fn format_context_as_plain_brief(ctx: &Value) -> String {
    let f = &ctx["filings_summary"];
    let cf = &ctx["cashflow_ytd"];
    let fc = &ctx["rule_based_forecast"];
    let fa = &ctx["fixed_assets_summary"];
    let rates = &ctx["lhdn_schedule3_rates"];
    let tcc = &ctx["tcc_readiness"];
    let lc = &ctx["local_context"];

    let rm = |v: &Value| format!("RM {:.2}", v.as_f64().unwrap_or(0.0));

    let mut out = String::new();
    out.push_str(&format!(
        "Company: {} (SSM: {})\n",
        ctx["company_name"].as_str().unwrap_or("Your Company"),
        ctx["ssm_reg_no"].as_str().unwrap_or("-")
    ));
    out.push_str(&format!(
        "Local Time: {} {} ({})\n",
        lc["day_of_week"].as_str().unwrap_or(""),
        lc["current_datetime"].as_str().unwrap_or(""),
        lc["timezone"].as_str().unwrap_or("MYT")
    ));
    out.push_str(&format!(
        "Small Talk: Enabled | Cloud Web Search Grounding: {} ({})\n\n",
        if lc["cloud_web_access"].as_bool().unwrap_or(false) { "YES" } else { "NO (Offline Local Only)" },
        lc["web_grounding_mode"].as_str().unwrap_or("Offline")
    ));

    out.push_str("Filings Summary:\n");
    out.push_str(&format!(
        "- Quotations: {} total, {} approved ({}% conversion), approved pipeline {}\n",
        f["quotations_total"].as_i64().unwrap_or(0),
        f["quotations_approved"].as_i64().unwrap_or(0),
        f["approval_rate_pct"].as_i64().unwrap_or(0),
        rm(&f["approved_pipeline_rm"])
    ));
    out.push_str(&format!(
        "- Invoices: total billed {}, {} paid, {} unpaid (unpaid receivables {})\n",
        rm(&f["invoices_total_rm"]),
        f["invoices_paid_count"].as_i64().unwrap_or(0),
        f["invoices_unpaid_count"].as_i64().unwrap_or(0),
        rm(&f["receivables_unpaid_rm"])
    ));
    out.push_str(&format!(
        "- Local Orders total: {} | Service Orders count: {}\n\n",
        rm(&f["local_orders_total_rm"]),
        f["service_orders_count"].as_i64().unwrap_or(0)
    ));

    out.push_str(&format!(
        "Cashflow YTD (YA {}):\n- Gross Income: {} | COGS: {} | Allowable OpEx (Sec. 33): {} | Non-Allowable Add-Back: {}\n- Gross Margin: {:.1}% | Est. Adjusted Income: {} | Ledger Entries: {} | 7-Yr Receipt Coverage: {}%\n\n",
        cf["tax_year"].as_i64().unwrap_or(2026),
        rm(&cf["gross_income_rm"]),
        rm(&cf["cogs_rm"]),
        rm(&cf["allowable_expenses_rm"]),
        rm(&cf["non_allowable_addback_rm"]),
        cf["gross_margin_pct"].as_f64().unwrap_or(0.0),
        rm(&cf["adjusted_income_rm"]),
        cf["entries_count"].as_i64().unwrap_or(0),
        cf["receipt_coverage_pct"].as_i64().unwrap_or(0)
    ));

    out.push_str("Rule-Based Revenue Forecast (weighted moving average + unpaid receivables + approved pipeline):\n");
    out.push_str(&format!(
        "- Monthly Baseline Inflow: {} | Outflow: {}\n- 30-Day Forecast: {} | 90-Day Forecast: {} | 180-Day Forecast: {}\n\n",
        rm(&fc["baseline_monthly_inflow_rm"]),
        rm(&fc["baseline_monthly_outflow_rm"]),
        rm(&fc["forecast_30d_revenue_rm"]),
        rm(&fc["forecast_90d_revenue_rm"]),
        rm(&fc["forecast_180d_revenue_rm"])
    ));

    out.push_str("Top Clients:\n");
    if let Some(arr) = ctx["top_clients"].as_array() {
        if arr.is_empty() {
            out.push_str("- None recorded yet\n");
        } else {
            for c in arr {
                out.push_str(&format!(
                    "- {} ({}): Total Billed {}, Unpaid {}, Invoices: {}\n",
                    c["name"].as_str().unwrap_or("Client"),
                    c["organization"].as_str().unwrap_or("-"),
                    rm(&c["total_billed_rm"]),
                    rm(&c["unpaid_rm"]),
                    c["invoice_count"].as_i64().unwrap_or(0)
                ));
            }
        }
    }

    out.push_str(&format!(
        "\nFixed Assets & Malaysia LHDN Schedule 3 Capital Allowance:\n- Active Assets: {} | Total Cost: {} | Accumulated CA: {} | Residual Expenditure: {}\n- Official Malaysia LHDN Schedule 3 Rates: ICT & Computers = {}; Plant & Machinery = {}; Motor Vehicles = {}; Office Equipment/Furniture = {}\n\n",
        fa["active_count"].as_i64().unwrap_or(0),
        rm(&fa["total_cost_rm"]),
        rm(&fa["accumulated_schedule3_ca_rm"]),
        rm(&fa["residual_expenditure_rm"]),
        rates["ict_computers"].as_str().unwrap_or("20% IA / 40% AA"),
        rates["plant_machinery"].as_str().unwrap_or("20% IA / 14% AA"),
        rates["motor_vehicles"].as_str().unwrap_or("20% IA / 20% AA"),
        rates["office_furniture"].as_str().unwrap_or("20% IA / 10% AA")
    ));

    out.push_str(&format!(
        "Malaysia LHDN TCC Readiness Score: {}%\n",
        tcc["score_pct"].as_i64().unwrap_or(0)
    ));
    if let Some(arr) = tcc["checklist"].as_array() {
        for it in arr {
            let due = it["due"].as_str().unwrap_or("");
            let due_part = if due.is_empty() { String::new() } else { format!(" (Due {due})") };
            out.push_str(&format!(
                "- [{}] {}{}\n",
                it["status"].as_str().unwrap_or("PENDING"),
                it["item"].as_str().unwrap_or(""),
                due_part
            ));
        }
    }

    out
}

fn title_case_key(key: &str) -> String {
    key.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn json_value_to_markdown(val: &Value, depth: usize, out: &mut String) {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let label = title_case_key(k);
                match v {
                    Value::Object(_) | Value::Array(_) => {
                        if depth == 0 {
                            out.push_str(&format!("### {label}\n"));
                        } else {
                            out.push_str(&format!("\n**{label}**\n"));
                        }
                        json_value_to_markdown(v, depth + 1, out);
                        out.push('\n');
                    }
                    _ => {
                        let rendered = match v {
                            Value::String(s) => s.clone(),
                            Value::Number(n) => n.to_string(),
                            Value::Bool(b) => b.to_string(),
                            Value::Null => "-".to_string(),
                            _ => String::new(),
                        };
                        out.push_str(&format!("- **{label}:** {rendered}\n"));
                    }
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                match item {
                    Value::String(s) => out.push_str(&format!("- {s}\n")),
                    Value::Number(n) => out.push_str(&format!("- {n}\n")),
                    Value::Object(_) => json_value_to_markdown(item, depth + 1, out),
                    _ => {}
                }
            }
        }
        Value::String(s) => {
            out.push_str(s);
            out.push('\n');
        }
        _ => {}
    }
}

/// Defense-in-depth formatter: if a local LLM ever slips out raw JSON (`{ ... }` or ```json),
/// automatically unwrap it into clean human-readable Markdown headings & bullet points.
pub fn unwrap_accidental_json_to_markdown(raw: &str) -> String {
    let trimmed = raw.trim();
    let candidate = if trimmed.starts_with("```") {
        trimmed
            .trim_start_matches("```json")
            .trim_start_matches("```JSON")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim()
    } else {
        trimmed
    };

    if !candidate.starts_with('{') {
        return raw.to_string();
    }

    if let Ok(parsed) = serde_json::from_str::<Value>(candidate) {
        let mut md = String::new();
        json_value_to_markdown(&parsed, 0, &mut md);
        let cleaned = md.trim().to_string();
        if !cleaned.is_empty() {
            return cleaned;
        }
    }

    raw.to_string()
}

/// Builds a token-trimmed plain-English SQLite context containing ONLY the sections activated by
/// the AMD XDNA 1 NPU semantic filter. Falls back to the full brief for broad/executive queries.
pub fn format_filtered_context_brief(ctx: &Value, activated_intents: &[String]) -> String {
    if activated_intents.is_empty()
        || activated_intents
            .iter()
            .any(|i| i == "general_overview" || i == "executive_plan")
    {
        return format_context_as_plain_brief(ctx);
    }

    let f = &ctx["filings_summary"];
    let cf = &ctx["cashflow_ytd"];
    let fc = &ctx["rule_based_forecast"];
    let fa = &ctx["fixed_assets_summary"];
    let rates = &ctx["lhdn_schedule3_rates"];
    let tcc = &ctx["tcc_readiness"];
    let lc = &ctx["local_context"];
    let rm = |v: &Value| format!("RM {:.2}", v.as_f64().unwrap_or(0.0));

    let mut out = String::new();
    out.push_str(&format!(
        "Company: {} (SSM: {})\n",
        ctx["company_name"].as_str().unwrap_or("Your Company"),
        ctx["ssm_reg_no"].as_str().unwrap_or("-")
    ));
    out.push_str(&format!(
        "Local Time: {} {} ({})\n",
        lc["day_of_week"].as_str().unwrap_or(""),
        lc["current_datetime"].as_str().unwrap_or(""),
        lc["timezone"].as_str().unwrap_or("MYT")
    ));
    out.push_str(&format!(
        "Small Talk: Enabled | Cloud Web Search Grounding: {} ({})\n",
        if lc["cloud_web_access"].as_bool().unwrap_or(false) { "YES" } else { "NO (Offline Local Only)" },
        lc["web_grounding_mode"].as_str().unwrap_or("Offline")
    ));

    let has = |name: &str| activated_intents.iter().any(|i| i == name);

    if has("quotations_pipeline") || has("unpaid_invoices") {
        out.push_str("\nFilings Summary:\n");
        if has("quotations_pipeline") {
            out.push_str(&format!(
                "- Quotations: {} total, {} approved ({}% conversion), approved pipeline {}\n- Local Orders total: {} | Service Orders count: {}\n",
                f["quotations_total"].as_i64().unwrap_or(0),
                f["quotations_approved"].as_i64().unwrap_or(0),
                f["approval_rate_pct"].as_i64().unwrap_or(0),
                rm(&f["approved_pipeline_rm"]),
                rm(&f["local_orders_total_rm"]),
                f["service_orders_count"].as_i64().unwrap_or(0)
            ));
        }
        if has("unpaid_invoices") {
            out.push_str(&format!(
                "- Invoices: total billed {}, {} paid, {} unpaid (unpaid receivables {})\n",
                rm(&f["invoices_total_rm"]),
                f["invoices_paid_count"].as_i64().unwrap_or(0),
                f["invoices_unpaid_count"].as_i64().unwrap_or(0),
                rm(&f["receivables_unpaid_rm"])
            ));
        }
    }

    if has("cashflow_summary") {
        out.push_str(&format!(
            "\nCashflow YTD (YA {}):\n- Gross Income: {} | COGS: {} | Allowable OpEx (Sec. 33): {} | Non-Allowable Add-Back: {}\n- Gross Margin: {:.1}% | Est. Adjusted Income: {} | Ledger Entries: {} | 7-Yr Receipt Coverage: {}%\n",
            cf["tax_year"].as_i64().unwrap_or(2026),
            rm(&cf["gross_income_rm"]),
            rm(&cf["cogs_rm"]),
            rm(&cf["allowable_expenses_rm"]),
            rm(&cf["non_allowable_addback_rm"]),
            cf["gross_margin_pct"].as_f64().unwrap_or(0.0),
            rm(&cf["adjusted_income_rm"]),
            cf["entries_count"].as_i64().unwrap_or(0),
            cf["receipt_coverage_pct"].as_i64().unwrap_or(0)
        ));
    }

    if has("revenue_forecast") {
        out.push_str("\nRule-Based Revenue Forecast:\n");
        out.push_str(&format!(
            "- Monthly Baseline Inflow: {} | Outflow: {}\n- 30-Day: {} | 90-Day: {} | 180-Day: {}\n",
            rm(&fc["baseline_monthly_inflow_rm"]),
            rm(&fc["baseline_monthly_outflow_rm"]),
            rm(&fc["forecast_30d_revenue_rm"]),
            rm(&fc["forecast_90d_revenue_rm"]),
            rm(&fc["forecast_180d_revenue_rm"])
        ));
    }

    if has("top_clients") {
        out.push_str("\nTop Clients:\n");
        if let Some(arr) = ctx["top_clients"].as_array() {
            if arr.is_empty() {
                out.push_str("- None recorded yet\n");
            } else {
                for c in arr {
                    out.push_str(&format!(
                        "- {} ({}): Total Billed {}, Unpaid {}, Invoices: {}\n",
                        c["name"].as_str().unwrap_or("Client"),
                        c["organization"].as_str().unwrap_or("-"),
                        rm(&c["total_billed_rm"]),
                        rm(&c["unpaid_rm"]),
                        c["invoice_count"].as_i64().unwrap_or(0)
                    ));
                }
            }
        }
    }

    if has("fixed_assets_ca") {
        out.push_str(&format!(
            "\nFixed Assets & Malaysia LHDN Schedule 3 Capital Allowance:\n- Active Assets: {} | Total Cost: {} | Accumulated CA: {} | Residual Expenditure: {}\n- Official Schedule 3 Rates: ICT & Computers = {}; Plant & Machinery = {}; Motor Vehicles = {}; Office Equipment/Furniture = {}\n",
            fa["active_count"].as_i64().unwrap_or(0),
            rm(&fa["total_cost_rm"]),
            rm(&fa["accumulated_schedule3_ca_rm"]),
            rm(&fa["residual_expenditure_rm"]),
            rates["ict_computers"].as_str().unwrap_or("20% IA / 40% AA"),
            rates["plant_machinery"].as_str().unwrap_or("20% IA / 14% AA"),
            rates["motor_vehicles"].as_str().unwrap_or("20% IA / 20% AA"),
            rates["office_furniture"].as_str().unwrap_or("20% IA / 10% AA")
        ));
    }

    if has("tcc_readiness") {
        out.push_str(&format!(
            "\nMalaysia LHDN TCC Readiness Score: {}%\n",
            tcc["score_pct"].as_i64().unwrap_or(0)
        ));
        if let Some(arr) = tcc["checklist"].as_array() {
            for it in arr {
                let due = it["due"].as_str().unwrap_or("");
                let due_part = if due.is_empty() { String::new() } else { format!(" (Due {due})") };
                out.push_str(&format!(
                    "- [{}] {}{}\n",
                    it["status"].as_str().unwrap_or("PENDING"),
                    it["item"].as_str().unwrap_or(""),
                    due_part
                ));
            }
        }
    }

    out
}

/// Ultra-compact (~110-word) plain-text SQLite Fact Sheet tailored for small NPU models
/// like SmolLM2-135M so every live financial metric fits intact inside the system prompt.
pub fn format_compact_sqlite_fact_sheet(ctx: &Value) -> String {
    let f = &ctx["filings_summary"];
    let cf = &ctx["cashflow_ytd"];
    let fc = &ctx["rule_based_forecast"];
    let fa = &ctx["fixed_assets_summary"];
    let rates = &ctx["lhdn_schedule3_rates"];
    let tcc = &ctx["tcc_readiness"];
    let rm = |v: &Value| format!("RM {:.2}", v.as_f64().unwrap_or(0.0));

    let inv_total = f["invoices_total_rm"].as_f64().unwrap_or(0.0);
    let mut top_client_parts = Vec::new();
    if let Some(arr) = ctx["top_clients"].as_array() {
        for c in arr.iter().take(3) {
            let name = c["name"].as_str().unwrap_or("Client");
            let org = c["organization"].as_str().unwrap_or("");
            let billed = c["total_billed_rm"].as_f64().unwrap_or(0.0);
            let unpaid = c["unpaid_rm"].as_f64().unwrap_or(0.0);
            let share = if inv_total > 0.0 {
                (billed / inv_total) * 100.0
            } else {
                0.0
            };
            if org.trim().is_empty() {
                top_client_parts.push(format!("{name} RM {billed:.2} ({share:.0}%) unpaid RM {unpaid:.2}"));
            } else {
                top_client_parts.push(format!("{name} ({org}) RM {billed:.2} ({share:.0}%) unpaid RM {unpaid:.2}"));
            }
        }
    }
    let clients_str = if top_client_parts.is_empty() {
        "None".to_string()
    } else {
        top_client_parts.join("; ")
    };

    let mut pending_tcc = Vec::new();
    if let Some(arr) = tcc["checklist"].as_array() {
        for it in arr {
            let st = it["status"].as_str().unwrap_or("");
            if st != "COMPLIANT" {
                let title = it["item"].as_str().unwrap_or("");
                pending_tcc.push(format!("[{st}] {title}"));
            }
        }
    }
    let tcc_pending_str = if pending_tcc.is_empty() {
        "All compliant".to_string()
    } else {
        pending_tcc.join("; ")
    };

    format!(
        "Company: {} | SSM: {} | Date: {}\n\
        Invoiced Total: {} | Paid: {} | Unpaid: {} ({}) | Approved QT Pipeline: {}\n\
        Forecast: 30d {} | 90d {} | 180d {} (Monthly Baseline {})\n\
        Cashflow YTD (YA {}): Gross {}, COGS {}, Allowable OpEx {}, Adjusted Income {}, Receipt Coverage {}%\n\
        Top Clients: {}\n\
        Fixed Assets: {} active, Cost {}, Acc CA {} | LHDN Schedule 3 ICT = {}\n\
        TCC Readiness: {}% | Open: {}",
        ctx["company_name"].as_str().unwrap_or("Your Company"),
        ctx["ssm_reg_no"].as_str().unwrap_or("-"),
        ctx["as_of_date"].as_str().unwrap_or("-"),
        rm(&f["invoices_total_rm"]),
        f["invoices_paid_count"].as_i64().unwrap_or(0),
        f["invoices_unpaid_count"].as_i64().unwrap_or(0),
        rm(&f["receivables_unpaid_rm"]),
        rm(&f["approved_pipeline_rm"]),
        rm(&fc["forecast_30d_revenue_rm"]),
        rm(&fc["forecast_90d_revenue_rm"]),
        rm(&fc["forecast_180d_revenue_rm"]),
        rm(&fc["baseline_monthly_inflow_rm"]),
        cf["tax_year"].as_i64().unwrap_or(2026),
        rm(&cf["gross_income_rm"]),
        rm(&cf["cogs_rm"]),
        rm(&cf["allowable_expenses_rm"]),
        rm(&cf["adjusted_income_rm"]),
        cf["receipt_coverage_pct"].as_i64().unwrap_or(0),
        clients_str,
        fa["active_count"].as_i64().unwrap_or(0),
        rm(&fa["total_cost_rm"]),
        rm(&fa["accumulated_schedule3_ca_rm"]),
        rates["ict_computers"].as_str().unwrap_or("20% IA / 40% AA"),
        tcc["score_pct"].as_i64().unwrap_or(0),
        tcc_pending_str
    )
}

pub fn build_filtered_system_prompt(
    ssm_root: &Path,
    language: &str,
    context: &Value,
    rolling_summary: &str,
    activated_intents: &[String],
    extra_directive: Option<&str>,
) -> String {
    let guardrails = load_guardrails(ssm_root);
    let lang_directive = if language == "ms" {
        "ACTIVE RESPONSE LANGUAGE: Bahasa Melayu (ms). You MUST reply in clear, professional Bahasa Melayu and include the English technical/financial word in brackets ( ), e.g. 'aliran tunai (cashflow)', 'ramalan hasil (revenue forecast)', 'akaun belum terima (accounts receivable)'."
    } else {
        "ACTIVE RESPONSE LANGUAGE: English (en). Reply in concise, natural business English."
    };

    let brief = format_filtered_context_brief(context, activated_intents);
    let mut prompt = format!(
        "{guardrails}\n\n---\n{lang_directive}\n\nNPU-FILTERED BUSINESS BRIEF (from live SQLite — trust directly, do NOT recalculate):\n{brief}\n"
    );
    if !rolling_summary.is_empty() {
        prompt.push_str(&format!("\nEARLIER CONVERSATION SUMMARY:\n{rolling_summary}\n"));
    }
    if let Some(extra) = extra_directive {
        if !extra.trim().is_empty() {
            prompt.push_str(&format!("\nHYBRID PIPELINE ROLE:\n{}\n", extra.trim()));
        }
    }
    prompt.push_str(
        "\nFINAL OUTPUT RULE: Respond ONLY in natural human language with clean Markdown headings (###) and bullet points (- ). NEVER output raw JSON or curly-brace objects.\n",
    );
    prompt
}

fn build_system_prompt(ssm_root: &Path, language: &str, context: &Value, rolling_summary: &str) -> String {
    let guardrails = load_guardrails(ssm_root);
    let lang_directive = if language == "ms" {
        "ACTIVE RESPONSE LANGUAGE: Bahasa Melayu (ms). You MUST reply in clear, professional Bahasa Melayu and include the English technical/financial word in brackets ( ), e.g. 'aliran tunai (cashflow)', 'ramalan hasil (revenue forecast)', 'akaun belum terima (accounts receivable)'."
    } else {
        "ACTIVE RESPONSE LANGUAGE: English (en). Reply in concise, natural business English."
    };

    let plain_brief = format_context_as_plain_brief(context);
    let mut prompt = format!(
        "{guardrails}\n\n---\n{lang_directive}\n\nPRE-COMPUTED BUSINESS BRIEF (from live SQLite — trust directly, do NOT recalculate):\n{plain_brief}\n"
    );
    if !rolling_summary.is_empty() {
        prompt.push_str(&format!("\nEARLIER CONVERSATION SUMMARY:\n{rolling_summary}\n"));
    }
    prompt.push_str(
        "\nFINAL OUTPUT RULE: Respond ONLY in natural human language with clean Markdown headings (###) and bullet points (- ). NEVER output raw JSON or curly-brace objects.\n",
    );
    prompt
}

pub fn normalize_lemonade_model_id(model_id: &str) -> &str {
    match model_id.trim() {
        "qwen2.5-3b-instruct" => "Qwen3-4B-Instruct-2507-GGUF",
        "qwen2.5-7b-instruct" => "Qwen3-8B-GGUF",
        "llama-3.2-3b-instruct" => "Llama-3.2-3B-Instruct-GGUF",
        "phi-4-mini-instruct" => "Phi-4-mini-instruct-GGUF",
        "gemma-3-4b-it" => "Gemma-3-4b-it-GGUF",
        "deepseek-r1-qwen-7b" => "DeepSeek-Qwen3-8B-GGUF",
        other => other,
    }
}

pub fn strip_npu_thought_block(text: &str) -> String {
    let mut cleaned = text.to_string();
    while let Some(start) = cleaned.find("<npu_thought>") {
        if let Some(rel_end) = cleaned[start..].find("</npu_thought>") {
            let end = start + rel_end + "</npu_thought>".len();
            cleaned.replace_range(start..end, "");
        } else {
            break;
        }
    }
    cleaned.trim().to_string()
}

fn estimate_tokens(text: &str) -> usize {
    (text.chars().count() / 3) + 6
}

pub fn trim_history_for_token_budget(
    system_prompt: &str,
    history: &[ChatMessageRecord],
    user_prompt: &str,
    max_prompt_tokens: usize,
    per_msg_char_cap: usize,
) -> Vec<(String, String)> {
    let mut used = estimate_tokens(system_prompt) + estimate_tokens(user_prompt) + 64;
    if used >= max_prompt_tokens {
        return Vec::new();
    }

    let mut kept = Vec::new();
    for m in history
        .iter()
        .rev()
        .filter(|m| m.role == "user" || m.role == "assistant")
    {
        let mut cleaned = strip_npu_thought_block(&m.content);
        if cleaned.chars().count() > per_msg_char_cap {
            let head: String = cleaned.chars().take(per_msg_char_cap).collect();
            cleaned = format!("{head}... [earlier report condensed]");
        }
        let msg_tokens = estimate_tokens(&cleaned);
        if used + msg_tokens > max_prompt_tokens {
            break;
        }
        used += msg_tokens;
        kept.push((m.role.clone(), cleaned));
    }

    kept.reverse();
    kept
}

pub async fn call_llm(
    engine: &str,
    local_endpoint: &str,
    local_agent_id: &str,
    cloud_provider: &str,
    cloud_model: &str,
    api_token: Option<&str>,
    system_prompt: &str,
    history: &[ChatMessageRecord],
    user_prompt: &str,
) -> Result<(String, String), String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    if engine == "CLOUD_GEMINI" {
        let token = api_token
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Cloud AI API token is not set. Open Settings -> AI Engine & Token to save your key.".to_string())?;

        if cloud_provider == "gemini" {
            let model = if cloud_model.trim().is_empty() {
                "gemini-2.5-flash"
            } else {
                cloud_model.trim()
            };
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            );

            let mut contents = Vec::new();
            for m in history.iter().filter(|m| m.role == "user" || m.role == "assistant") {
                let role = if m.role == "assistant" { "model" } else { "user" };
                let text = if m.role == "assistant" {
                    strip_npu_thought_block(&m.content)
                } else {
                    m.content.clone()
                };
                contents.push(json!({
                    "role": role,
                    "parts": [{ "text": text }]
                }));
            }
            contents.push(json!({
                "role": "user",
                "parts": [{ "text": user_prompt }]
            }));

            let body_grounded = json!({
                "systemInstruction": {
                    "parts": [{ "text": system_prompt }]
                },
                "contents": contents,
                "tools": [{ "google_search": {} }],
                "generationConfig": {
                    "temperature": 0.35,
                    "maxOutputTokens": 1400
                }
            });

            let resp = client
                .post(&url)
                .header("x-goog-api-key", token)
                .header("content-type", "application/json")
                .json(&body_grounded)
                .send()
                .await
                .map_err(|e| format!("Gemini API request failed: {e}"))?;

            let mut status = resp.status();
            let mut text_body = resp.text().await.unwrap_or_default();

            // Graceful fallback if selected Gemini model rejects google_search tool
            if status.as_u16() == 400
                && (text_body.to_lowercase().contains("google_search")
                    || text_body.to_lowercase().contains("tool"))
            {
                let body_plain = json!({
                    "systemInstruction": {
                        "parts": [{ "text": system_prompt }]
                    },
                    "contents": contents,
                    "generationConfig": {
                        "temperature": 0.35,
                        "maxOutputTokens": 1400
                    }
                });
                let retry_resp = client
                    .post(&url)
                    .header("x-goog-api-key", token)
                    .header("content-type", "application/json")
                    .json(&body_plain)
                    .send()
                    .await
                    .map_err(|e| format!("Gemini API request failed: {e}"))?;
                status = retry_resp.status();
                text_body = retry_resp.text().await.unwrap_or_default();
            }

            if !status.is_success() {
                let err_msg = serde_json::from_str::<Value>(&text_body)
                    .ok()
                    .and_then(|v| v["error"]["message"].as_str().map(|s| s.to_string()))
                    .unwrap_or_else(|| format!("HTTP {status}"));
                return Err(format!("Gemini API error: {err_msg}"));
            }

            let val: Value = serde_json::from_str(&text_body)
                .map_err(|e| format!("Invalid Gemini response JSON: {e}"))?;
            let reply = val["candidates"][0]["content"]["parts"]
                .as_array()
                .map(|parts| {
                    parts
                        .iter()
                        .filter_map(|p| p["text"].as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default()
                .trim()
                .to_string();
            if reply.is_empty() {
                return Err("Gemini returned no text response.".to_string());
            }
            return Ok((unwrap_accidental_json_to_markdown(&reply), model.to_string()));
        }

        // OpenAI / OpenRouter compatible Cloud API
        let url = if cloud_provider == "openai" {
            "https://api.openai.com/v1/chat/completions"
        } else {
            "https://openrouter.ai/api/v1/chat/completions"
        };
        let mut msgs = vec![json!({ "role": "system", "content": system_prompt })];
        for m in history.iter().filter(|m| m.role == "user" || m.role == "assistant") {
            let content = if m.role == "assistant" {
                strip_npu_thought_block(&m.content)
            } else {
                m.content.clone()
            };
            msgs.push(json!({ "role": m.role, "content": content }));
        }
        msgs.push(json!({ "role": "user", "content": user_prompt }));

        let resp = client
            .post(url)
            .bearer_auth(token)
            .json(&json!({
                "model": cloud_model,
                "messages": msgs,
                "temperature": 0.35,
                "max_tokens": 1400
            }))
            .send()
            .await
            .map_err(|e| format!("Cloud AI request failed: {e}"))?;

        let status = resp.status();
        let text_body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            let err_msg = serde_json::from_str::<Value>(&text_body)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(|s| s.to_string()))
                .unwrap_or_else(|| format!("HTTP {status}"));
            return Err(format!("Cloud AI error: {err_msg}"));
        }

        let val: Value = serde_json::from_str(&text_body).map_err(|e| e.to_string())?;
        let reply = val["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| "Cloud AI returned no text.".to_string())?
            .trim()
            .to_string();
        return Ok((unwrap_accidental_json_to_markdown(&reply), cloud_model.to_string()));
    }

    // Local OpenAI-compatible inference server (CUDA llama-server / Ollama / AMD Lemonade Server)
    let lemonade_model = normalize_lemonade_model_id(local_agent_id);
    let url = format!("{}/chat/completions", local_endpoint.trim_end_matches('/'));
    let is_cuda_mode = {
        #[cfg(all(feature = "ai-cuda", not(feature = "ai-lemonade")))]
        {
            true
        }
        #[cfg(not(all(feature = "ai-cuda", not(feature = "ai-lemonade"))))]
        {
            crate::workspace::get_bootstrap_status()
                .map(|st| st.active_ai_framework.eq_ignore_ascii_case("CUDA_NVIDIA"))
                .unwrap_or(false)
        }
    };
    let offline_err = || {
        if is_cuda_mode {
            format!("Local CUDA server offline at {local_endpoint}. Download a GGUF model and click 'Start CUDA Server' in Settings, or switch to Cloud AI.")
        } else {
            format!("Local Lemonade Server offline at {local_endpoint}. Switch to Cloud AI or start 'LemonadeServer.exe' / check 'lemonade status'.")
        }
    };
    let trimmed_history = trim_history_for_token_budget(system_prompt, history, user_prompt, 2100, 500);
    let mut msgs = vec![json!({ "role": "system", "content": system_prompt })];
    for (role, content) in trimmed_history {
        msgs.push(json!({ "role": role, "content": content }));
    }
    msgs.push(json!({ "role": "user", "content": user_prompt }));

    let resp = client
        .post(&url)
        .json(&json!({
            "model": lemonade_model,
            "messages": msgs,
            "temperature": 0.35,
            "max_tokens": 1800
        }))
        .send()
        .await
        .map_err(|_| offline_err())?;

    let mut status = resp.status();
    let mut text_body = resp.text().await.unwrap_or_default();

    // Automatic zero-history retry if local llama-server still rejects prompt size for n_ctx
    if status.as_u16() == 400
        && (text_body.contains("context_length_exceeded")
            || text_body.contains("exceed_context_size_error"))
    {
        let fallback_msgs = vec![
            json!({ "role": "system", "content": system_prompt }),
            json!({ "role": "user", "content": user_prompt }),
        ];
        let retry_resp = client
            .post(&url)
            .json(&json!({
                "model": lemonade_model,
                "messages": fallback_msgs,
                "temperature": 0.35,
                "max_tokens": 1600
            }))
            .send()
            .await
            .map_err(|_| offline_err())?;
        status = retry_resp.status();
        text_body = retry_resp.text().await.unwrap_or_default();
    }

    if !status.is_success() {
        let server_label = if is_cuda_mode {
            "CUDA llama-server"
        } else {
            "Lemonade Server"
        };
        return Err(format!("{server_label} HTTP {status}: {text_body}"));
    }

    let val: Value = serde_json::from_str(&text_body).map_err(|e| e.to_string())?;
    let reply = val["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| "Local inference server returned no text.".to_string())?
        .trim()
        .to_string();
    Ok((unwrap_accidental_json_to_markdown(&reply), lemonade_model.to_string()))
}

pub fn prepare_chat_prompt(
    ssm_root: &Path,
    conn: &Connection,
    session_id: &str,
    language: &str,
    active_engine: &str,
) -> Result<(String, Vec<ChatMessageRecord>, Option<String>), String> {
    let archived = maybe_compress_old_messages(ssm_root, conn, session_id)?;
    let history = load_chat_history(conn, session_id)?;
    let rolling_summary = history
        .iter()
        .filter(|m| m.role == "summary")
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let context = build_rule_based_context(conn, active_engine)?;
    let sys_prompt = build_system_prompt(ssm_root, language, &context, &rolling_summary);
    Ok((sys_prompt, history, archived))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_database;
    use zip::ZipArchive;

    fn make_isolated_test_db(label: &str) -> (std::path::PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!(
            "ferrodesk_chatbot_test_{}_{}",
            label,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp chatbot test dir");
        let conn = init_database(&dir).expect("init isolated test DB");
        conn.execute(
            "UPDATE company_profile
             SET company_name = 'Your Company',
                 ssm_reg_no = '202601000001',
                 phone = '012-0000000',
                 email = 'user@example.com',
                 bank_account_no = '99990000123456',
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
             VALUES ('QT', 'QT-COMP-0001', ?1, '2026-12-01', 45000, 0, 45000, 'Approved')",
            params![cid],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO documents (doc_type, doc_no, contact_id, issue_date, subtotal_sen, discount_sen, total_sen, status)
             VALUES ('INV', 'INV-COMP-0001', ?1, '2026-12-05', 45000, 0, 45000, 'Paid')",
            params![cid],
        )
        .unwrap();
        (dir, conn)
    }

    #[test]
    fn test_rule_based_context_redacts_secrets_and_keeps_client_names() {
        let (tmp_root, conn) = make_isolated_test_db("context_redact");
        let ctx = build_rule_based_context(&conn, "IGPU_780M").unwrap();
        let s = serde_json::to_string(&ctx).unwrap();

        // Keeps client name & small-talk local context
        assert!(s.contains("Sample Client"), "Expected client name Sample Client in context");
        assert!(s.contains("rule_based_forecast"), "Expected rule_based_forecast in context");
        assert!(s.contains("filings_summary"), "Expected filings_summary in context");
        assert!(s.contains("local_context"), "Expected local_context in context");
        assert!(s.contains("small_talk_enabled"), "Expected small_talk_enabled in context");
        assert!(s.contains("Malaysia"), "Expected Malaysia location in context");
        assert_eq!(ctx["local_context"]["cloud_web_access"], false);

        let cloud_ctx = build_rule_based_context(&conn, "CLOUD_GEMINI").unwrap();
        assert_eq!(cloud_ctx["local_context"]["cloud_web_access"], true);
        assert_eq!(cloud_ctx["local_context"]["live_weather_available"], true);

        // Never includes bank account number, phone, email, or api token
        assert!(!s.contains("99990000123456"), "Bank account number must NOT appear in AI context");
        assert!(!s.contains("012-0000000"), "Client phone must NOT appear in AI context");
        assert!(!s.contains("user@example.com"), "Email must NOT appear in AI context");

        // Defense-in-depth redactor test
        let leaked = "Your key is AIzaFakeSecret12345 and account 99990000123456";
        let scrubbed = redact_sensitive_text(leaked, Some("AIzaFakeSecret12345"), Some("99990000123456"));
        assert!(!scrubbed.contains("AIzaFakeSecret12345"));
        assert!(!scrubbed.contains("99990000123456"));
        assert!(scrubbed.contains("[REDACTED_TOKEN]"));
        assert!(scrubbed.contains("[REDACTED_ACCOUNT]"));

        drop(conn);
        let _ = fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn test_plain_brief_and_json_safety_net() {
        let (tmp_root, conn) = make_isolated_test_db("plain_brief");
        let ctx = build_rule_based_context(&conn, "IGPU_780M").unwrap();
        let brief = format_context_as_plain_brief(&ctx);
        assert!(!brief.contains('{'), "Plain brief must not contain raw JSON braces");
        assert!(brief.contains("Sample Client"));
        assert!(brief.contains("20% IA / 40% AA"));

        let accidental = r#"```json
{"business_plan":{"executive_summary":"Grounded in SQLite.","recommendations":["Diversify clients","Record expenses"]}}
```"#;
        let unwrapped = unwrap_accidental_json_to_markdown(accidental);
        assert!(!unwrapped.contains('{'));
        assert!(unwrapped.contains("### Business Plan"));
        assert!(unwrapped.contains("- Diversify clients"));

        drop(conn);
        let _ = fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn test_compress_chat_archive_zip() {
        let tmp_root = std::env::temp_dir().join(format!(
            "ferrodesk_chat_archive_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_root);

        let msgs = vec![
            ChatMessageRecord {
                id: 1,
                session_id: "test".to_string(),
                role: "user".to_string(),
                language: "en".to_string(),
                content: "Forecast my 90-day revenue".to_string(),
                engine_used: None,
                created_at: "2026-12-20 22:00:00".to_string(),
            },
            ChatMessageRecord {
                id: 2,
                session_id: "test".to_string(),
                role: "assistant".to_string(),
                language: "ms".to_string(),
                content: "Ramalan hasil (revenue forecast) adalah RM 556.83.".to_string(),
                engine_used: Some("CLOUD_GEMINI".to_string()),
                created_at: "2026-12-20 22:00:03".to_string(),
            },
        ];

        let rel = write_chat_zip(&tmp_root, "test", &msgs, "unit").unwrap();
        let abs = tmp_root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        assert!(abs.is_file());
        let mut z = ZipArchive::new(File::open(&abs).unwrap()).unwrap();
        assert!(z.by_name("conversation.json").is_ok());
        assert!(z.by_name("transcript.md").is_ok());

        let _ = fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn test_local_history_budget_and_thought_stripping() {
        let raw_with_thought = "<npu_thought>\nNPU Thought Process (7 passes)\nClause 1: forecast\n</npu_thought>\n\n## Executive Business Analysis\nRevenue is RM 185.61.";
        let stripped = strip_npu_thought_block(raw_with_thought);
        assert!(!stripped.contains("<npu_thought>"));
        assert!(!stripped.contains("</npu_thought>"));
        assert!(!stripped.contains("Clause 1: forecast"));
        assert!(stripped.starts_with("## Executive Business Analysis"));
        assert!(stripped.contains("RM 185.61."));

        let sys = "System guardrail brief.";
        let user = "Compare revenue scenarios.";
        let large_body = "A".repeat(3500);
        let history: Vec<ChatMessageRecord> = (0..8)
            .map(|i| ChatMessageRecord {
                id: i + 1,
                session_id: "budget".to_string(),
                role: if i % 2 == 0 { "user" } else { "assistant" }.to_string(),
                language: "en".to_string(),
                content: format!("<npu_thought>trace {i}</npu_thought>\nMsg {i}: {large_body}"),
                engine_used: None,
                created_at: "2026-12-21 20:00:00".to_string(),
            })
            .collect();

        let trimmed = trim_history_for_token_budget(sys, &history, user, 2400, 600);
        assert!(!trimmed.is_empty());
        let total_tokens: usize = estimate_tokens(sys)
            + estimate_tokens(user)
            + 64
            + trimmed.iter().map(|(_, c)| estimate_tokens(c)).sum::<usize>();
        assert!(total_tokens <= 2400, "Estimated tokens {total_tokens} exceeded 2400 budget");

        // Verify chronological order (Msg N before Msg N+1) and thought stripping + condensation
        let mut prev_idx: Option<usize> = None;
        for (_, content) in &trimmed {
            assert!(!content.contains("<npu_thought>"));
            assert!(content.ends_with("... [earlier report condensed]"));
            let idx_str = content.strip_prefix("Msg ").unwrap().split(':').next().unwrap();
            let idx: usize = idx_str.parse().unwrap();
            if let Some(p) = prev_idx {
                assert!(idx > p, "Expected chronological order: {p} -> {idx}");
            }
            prev_idx = Some(idx);
        }
    }

    #[test]
    fn test_filtered_context_brief_token_savings() {
        let (tmp_root, conn) = make_isolated_test_db("filtered_brief");
        let ctx = build_rule_based_context(&conn, "IGPU_780M").unwrap();

        let full = format_context_as_plain_brief(&ctx);
        let smalltalk = format_filtered_context_brief(&ctx, &["greeting_smalltalk".to_string()]);
        assert!(
            smalltalk.len() < full.len() / 2,
            "Expected smalltalk brief ({}) to be < 1/2 of full brief ({})",
            smalltalk.len(),
            full.len()
        );
        assert!(smalltalk.contains("Your Company"));
        assert!(!smalltalk.contains("Top Clients:"));
        assert!(!smalltalk.contains("TCC Readiness Score:"));

        let fixed_only = format_filtered_context_brief(&ctx, &["fixed_assets_ca".to_string()]);
        assert!(fixed_only.len() < full.len());
        assert!(fixed_only.contains("20% IA / 40% AA"));
        assert!(!fixed_only.contains("Rule-Based Revenue Forecast:"));

        let sheet = format_compact_sqlite_fact_sheet(&ctx);
        assert!(
            sheet.len() < 1100,
            "Expected compact SQLite fact sheet ({} chars) to be < 1100 chars",
            sheet.len()
        );
        assert!(sheet.contains("Sample Client"));
        assert!(sheet.contains("RM"));
        assert!(sheet.contains("20% IA / 40% AA"));

        drop(conn);
        let _ = fs::remove_dir_all(&tmp_root);
    }
}
