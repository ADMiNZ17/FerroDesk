use chrono::{Datelike, Local};
use rusqlite::{params, Connection};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const MAX_RECEIPT_BYTES: usize = 15 * 1024 * 1024; // 15 MB

pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    // Strip optional data URL header (`data:...;base64,`)
    let payload = match input.find(',') {
        Some(idx) if input[..idx].contains("base64") => &input[idx + 1..],
        _ => input,
    };

    let mut clean = Vec::with_capacity(payload.len());
    for b in payload.bytes() {
        if !b.is_ascii_whitespace() {
            clean.push(b);
        }
    }
    if clean.is_empty() {
        return Err("Empty receipt file data.".to_string());
    }
    if clean.len() % 4 != 0 {
        return Err("Invalid base64 length.".to_string());
    }

    let val = |c: u8| -> Result<u8, String> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(format!("Invalid base64 byte: {c}")),
        }
    };

    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(dead_code)]
pub fn encode_base64_stub(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((bytes.len() + 2) / 3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn sanitize_receipt_name(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("receipt.bin");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "receipt.bin".to_string()
    } else {
        cleaned
    }
}

pub fn save_receipt_file(
    ssm_root: &Path,
    tax_year: i64,
    filename: &str,
    base64_data: &str,
) -> Result<String, String> {
    let bytes = decode_base64(base64_data)?;
    if bytes.len() > MAX_RECEIPT_BYTES {
        return Err("Receipt file exceeds 15 MB limit.".to_string());
    }

    let safe_name = sanitize_receipt_name(filename);
    let ts = Local::now().format("%Y%m%d_%H%M%S");
    let final_name = format!("{ts}_{safe_name}");
    let dir = ssm_root
        .join("Database")
        .join("receipts")
        .join(tax_year.to_string());
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create receipt directory: {e}"))?;

    let target = dir.join(&final_name);
    fs::write(&target, &bytes).map_err(|e| format!("Failed to write receipt file: {e}"))?;
    Ok(format!("Database/receipts/{tax_year}/{final_name}"))
}

pub fn safe_delete_workspace_file(ssm_root: &Path, relative_path: &str) -> bool {
    let trimmed = relative_path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let canon_root = match fs::canonicalize(ssm_root) {
        Ok(p) => p,
        Err(_) => return false,
    };
    let target = ssm_root.join(trimmed.replace('/', std::path::MAIN_SEPARATOR_STR));
    let canon_target = match fs::canonicalize(&target) {
        Ok(p) => p,
        Err(_) => return false,
    };
    if !canon_target.starts_with(&canon_root) || !canon_target.is_file() {
        return false;
    }
    fs::remove_file(canon_target).is_ok()
}

/// Returns Malaysia LHDN Schedule 3 `(initial_allowance_pct, annual_allowance_pct)`.
pub fn schedule3_rates(asset_class: &str) -> Result<(f64, f64), String> {
    match asset_class {
        "ICT_COMPUTER" => Ok((20.0, 40.0)),
        "GENERAL_PLANT" => Ok((20.0, 14.0)),
        "OFFICE_EQUIPMENT" => Ok((20.0, 10.0)),
        "MOTOR_VEHICLE" => Ok((20.0, 20.0)),
        "SMALL_VALUE_ASSET" => Ok((100.0, 0.0)),
        _ => Err(format!("Unsupported asset class: {asset_class}")),
    }
}

/// Calculates `(accumulated_ca_sen, residual_exp_sen)` as of `as_of_year`.
pub fn calculate_capital_allowance(
    cost_sen: i64,
    ia_pct: f64,
    aa_pct: f64,
    purchase_year: i32,
    as_of_year: i32,
) -> (i64, i64) {
    if cost_sen <= 0 || as_of_year < purchase_year {
        return (0, cost_sen.max(0));
    }
    let mut remaining = cost_sen;
    for year in purchase_year..=as_of_year {
        if remaining <= 0 {
            break;
        }
        let claim = if year == purchase_year {
            if ia_pct >= 100.0 {
                remaining
            } else {
                ((cost_sen as f64) * (ia_pct + aa_pct) / 100.0).round() as i64
            }
        } else {
            ((cost_sen as f64) * aa_pct / 100.0).round() as i64
        };
        remaining = (remaining - claim.min(remaining)).max(0);
    }
    (cost_sen - remaining, remaining)
}

/// Positive = Balancing Charge (capped at accumulated CA per Sch. 3 para 37).
/// Negative = Balancing Allowance.
pub fn calculate_balancing_adjustment(
    proceeds_sen: i64,
    residual_exp_sen: i64,
    accumulated_ca_sen: i64,
) -> i64 {
    let raw = proceeds_sen - residual_exp_sen;
    if raw > 0 {
        raw.min(accumulated_ca_sen.max(0))
    } else {
        raw
    }
}

pub fn auto_record_document_cashflow(
    conn: &Connection,
    document_id: i64,
    new_status: &str,
) -> Result<Option<String>, String> {
    let existing: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM cashflow_entries WHERE document_id = ?1",
            params![document_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if existing > 0 {
        return Ok(None);
    }

    let (doc_type, doc_no, contact_id, summary, total_sen): (String, String, Option<i64>, Option<String>, i64) =
        conn.query_row(
            "SELECT doc_type, doc_no, contact_id, project_summary, total_sen FROM documents WHERE id = ?1",
            params![document_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|e| format!("Failed to read document for auto-cashflow: {e}"))?;

    if total_sen <= 0 {
        return Ok(None);
    }

    let today = Local::now();
    let entry_date = today.format("%Y-%m-%d").to_string();
    let tax_year = today.year() as i64;
    let sum_suffix = summary
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!(" — {}", s.trim()))
        .unwrap_or_default();

    if doc_type == "INV" && new_status.eq_ignore_ascii_case("Paid") {
        let desc = format!("Invoice Payment: {doc_no}{sum_suffix}");
        conn.execute(
            "INSERT INTO cashflow_entries (
                entry_date, tax_year, flow_type, tax_category_code, document_id,
                contact_id, description, amount_sen, payment_method, is_reconciled
             ) VALUES (?1, ?2, 'INFLOW', 'INC_SERVICE', ?3, ?4, ?5, ?6, 'BANK_TRANSFER', 0)",
            params![entry_date, tax_year, document_id, contact_id, desc, total_sen],
        )
        .map_err(|e| format!("Failed to auto-record invoice cashflow: {e}"))?;
        return Ok(Some(format!(
            "Auto-recorded INFLOW RM {:.2} in Cashflow Ledger",
            total_sen as f64 / 100.0
        )));
    }

    if doc_type == "LO"
        && (new_status.eq_ignore_ascii_case("Completed")
            || new_status.eq_ignore_ascii_case("Delivered"))
    {
        let desc = format!("Local Order: {doc_no}{sum_suffix}");
        conn.execute(
            "INSERT INTO cashflow_entries (
                entry_date, tax_year, flow_type, tax_category_code, document_id,
                contact_id, description, amount_sen, payment_method, is_reconciled
             ) VALUES (?1, ?2, 'OUTFLOW', 'EXP_COGS', ?3, ?4, ?5, ?6, 'BANK_TRANSFER', 0)",
            params![entry_date, tax_year, document_id, contact_id, desc, total_sen],
        )
        .map_err(|e| format!("Failed to auto-record LO cashflow: {e}"))?;
        return Ok(Some(format!(
            "Auto-recorded OUTFLOW RM {:.2} (COGS) in Cashflow Ledger",
            total_sen as f64 / 100.0
        )));
    }

    Ok(None)
}

fn csv_cell(val: &str) -> String {
    if val.contains(',') || val.contains('"') || val.contains('\n') || val.contains('\r') {
        format!("\"{}\"", val.replace('"', "\"\""))
    } else {
        val.to_string()
    }
}

fn sen_to_rm_str(sen: i64) -> String {
    format!("{:.2}", sen as f64 / 100.0)
}

pub fn build_tcc_tax_pack_zip(
    ssm_root: &Path,
    conn: &Connection,
    tax_year: i64,
) -> Result<String, String> {
    let backups_dir = ssm_root.join("Database").join("backups");
    fs::create_dir_all(&backups_dir)
        .map_err(|e| format!("Failed to create backups dir: {e}"))?;

    let date_tag = Local::now().format("%Y%m%d").to_string();
    let doc_prefix: String = conn
        .query_row(
            "SELECT COALESCE(NULLIF(TRIM(doc_prefix), ''), 'FerroDesk') FROM company_profile WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| "FerroDesk".to_string());
    let zip_filename = format!("{doc_prefix}_TCC_TaxPack_YA{tax_year}_{date_tag}.zip");
    let zip_path = backups_dir.join(&zip_filename);
    let rel_zip = format!("Database/backups/{zip_filename}");

    // Query Form B summary for tax_year
    let gross_income: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_sen), 0) FROM cashflow_entries WHERE tax_year = ?1 AND flow_type = 'INFLOW'",
            params![tax_year],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let cogs: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_sen), 0) FROM cashflow_entries WHERE tax_year = ?1 AND tax_category_code = 'EXP_COGS'",
            params![tax_year],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let allowable_exp: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(c.amount_sen), 0) FROM cashflow_entries c
             JOIN tax_categories t ON t.code = c.tax_category_code
             WHERE c.tax_year = ?1 AND c.flow_type = 'OUTFLOW' AND t.is_tax_allowable = 1 AND c.tax_category_code <> 'EXP_COGS'",
            params![tax_year],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let non_allowable: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(c.amount_sen), 0) FROM cashflow_entries c
             JOIN tax_categories t ON t.code = c.tax_category_code
             WHERE c.tax_year = ?1 AND c.flow_type = 'OUTFLOW' AND t.is_tax_allowable = 0",
            params![tax_year],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let total_ca: i64 = conn
        .query_row("SELECT COALESCE(SUM(accumulated_ca_sen), 0) FROM fixed_assets", [], |r| r.get(0))
        .unwrap_or(0);
    let net_bal_adj: i64 = conn
        .query_row("SELECT COALESCE(SUM(COALESCE(balancing_adj_sen, 0)), 0) FROM fixed_assets", [], |r| r.get(0))
        .unwrap_or(0);

    let adjusted_income = gross_income - cogs - allowable_exp;
    let statutory_income = adjusted_income - total_ca + net_bal_adj;

    let mut csv_pnl = String::from("Section,Amount (RM)\n");
    csv_pnl.push_str(&format!("Year of Assessment,YA {tax_year}\n"));
    csv_pnl.push_str(&format!("Gross Business Income,{}\n", sen_to_rm_str(gross_income)));
    csv_pnl.push_str(&format!("Less: Cost of Goods Sold (COGS),{}\n", sen_to_rm_str(cogs)));
    csv_pnl.push_str(&format!("Less: Allowable Expenses (Sec. 33),{}\n", sen_to_rm_str(allowable_exp)));
    csv_pnl.push_str(&format!("Non-Allowable Expenses (Excluded / Add-Back),{}\n", sen_to_rm_str(non_allowable)));
    csv_pnl.push_str(&format!("Adjusted Business Income,{}\n", sen_to_rm_str(adjusted_income)));
    csv_pnl.push_str(&format!("Accumulated Capital Allowance (Sch. 3),{}\n", sen_to_rm_str(total_ca)));
    csv_pnl.push_str(&format!("Net Balancing Charge / (Allowance),{}\n", sen_to_rm_str(net_bal_adj)));
    csv_pnl.push_str(&format!("Estimated Statutory Business Income,{}\n", sen_to_rm_str(statutory_income)));

    // Cashflow Ledger CSV
    let mut receipt_paths: HashSet<String> = HashSet::new();
    let mut csv_cf = String::from(
        "Date,Flow,Category Code,Category Name,Form B Section,Allowable,Description,Amount (RM),Payment Method,Reference,Reconciled,Receipt Path\n",
    );
    {
        let mut stmt = conn
            .prepare(
                "SELECT c.entry_date, c.flow_type, c.tax_category_code, t.name, t.form_b_section,
                        t.is_tax_allowable, c.description, c.amount_sen, c.payment_method,
                        COALESCE(c.bank_reference, ''), c.is_reconciled, COALESCE(c.receipt_path, '')
                 FROM cashflow_entries c
                 JOIN tax_categories t ON t.code = c.tax_category_code
                 WHERE c.tax_year = ?1
                 ORDER BY c.entry_date ASC, c.id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![tax_year], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)? != 0,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, i64>(10)? != 0,
                    r.get::<_, String>(11)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (dt, ft, cc, cn, fb, al, desc, amt, pm, rf, rec, rp) =
                row.map_err(|e| e.to_string())?;
            if !rp.is_empty() {
                receipt_paths.insert(rp.clone());
            }
            csv_cf.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{},{}\n",
                csv_cell(&dt),
                csv_cell(&ft),
                csv_cell(&cc),
                csv_cell(&cn),
                csv_cell(&fb),
                if al { "Yes" } else { "No" },
                csv_cell(&desc),
                sen_to_rm_str(amt),
                csv_cell(&pm),
                csv_cell(&rf),
                if rec { "Yes" } else { "No" },
                csv_cell(&rp)
            ));
        }
    }

    // Fixed Assets CSV
    let mut csv_fa = String::from(
        "Asset Code,Asset Name,Class,Purchase Date,Cost (RM),IA %,AA %,Accumulated CA (RM),Residual Exp (RM),Status,Disposal Date,Proceeds (RM),Balancing Adj (RM),Receipt Path\n",
    );
    {
        let mut stmt = conn
            .prepare(
                "SELECT asset_code, asset_name, asset_class, purchase_date, purchase_cost_sen,
                        initial_allowance_pct, annual_allowance_pct, accumulated_ca_sen, residual_exp_sen,
                        status, COALESCE(disposal_date, ''), COALESCE(disposal_proceeds_sen, 0),
                        COALESCE(balancing_adj_sen, 0), COALESCE(receipt_path, '')
                 FROM fixed_assets ORDER BY purchase_date ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, f64>(5)?,
                    r.get::<_, f64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, i64>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, String>(13)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (code, name, cls, pd, cost, ia, aa, ca, re, st, dd, pr, ba, rp) =
                row.map_err(|e| e.to_string())?;
            if !rp.is_empty() {
                receipt_paths.insert(rp.clone());
            }
            csv_fa.push_str(&format!(
                "{},{},{},{},{},{:.0},{:.0},{},{},{},{},{},{},{}\n",
                csv_cell(&code),
                csv_cell(&name),
                csv_cell(&cls),
                csv_cell(&pd),
                sen_to_rm_str(cost),
                ia,
                aa,
                sen_to_rm_str(ca),
                sen_to_rm_str(re),
                csv_cell(&st),
                csv_cell(&dd),
                if dd.is_empty() { String::new() } else { sen_to_rm_str(pr) },
                if dd.is_empty() { String::new() } else { sen_to_rm_str(ba) },
                csv_cell(&rp)
            ));
        }
    }

    // TCC Checklist CSV
    let mut csv_tcc = String::from("Code,Checklist Item,Due Date,Status,Notes\n");
    {
        let mut stmt = conn
            .prepare(
                "SELECT checklist_code, title, COALESCE(due_date, ''), status, COALESCE(notes, '')
                 FROM tcc_compliance_records WHERE tax_year = ?1 ORDER BY id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![tax_year], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (c, t, d, s, n) = row.map_err(|e| e.to_string())?;
            csv_tcc.push_str(&format!(
                "{},{},{},{},{}\n",
                csv_cell(&c),
                csv_cell(&t),
                csv_cell(&d),
                csv_cell(&s),
                csv_cell(&n)
            ));
        }
    }

    let zfile = File::create(&zip_path)
        .map_err(|e| format!("Failed to create TCC ZIP: {e}"))?;
    let mut zw = ZipWriter::new(zfile);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for (fname, content) in [
        (format!("01_Form_B_PnL_Summary_YA{tax_year}.csv"), csv_pnl),
        (format!("02_Cashflow_Ledger_YA{tax_year}.csv"), csv_cf),
        (format!("03_Fixed_Assets_Capital_Allowance_YA{tax_year}.csv"), csv_fa),
        (format!("04_TCC_Readiness_Checklist_YA{tax_year}.csv"), csv_tcc),
    ] {
        zw.start_file(&fname, opts)
            .map_err(|e| format!("ZIP entry error: {e}"))?;
        zw.write_all(content.as_bytes())
            .map_err(|e| format!("ZIP write error: {e}"))?;
    }

    // Attach existing receipt files
    for rp in receipt_paths {
        let abs = ssm_root.join(rp.replace('/', std::path::MAIN_SEPARATOR_STR));
        if abs.is_file() {
            if let Some(fname) = abs.file_name().and_then(|s| s.to_str()) {
                let mut buf = Vec::new();
                if File::open(&abs).and_then(|mut f| f.read_to_end(&mut buf)).is_ok() {
                    let entry_name = format!("receipts/{fname}");
                    if zw.start_file(&entry_name, opts).is_ok() {
                        let _ = zw.write_all(&buf);
                    }
                }
            }
        }
    }

    zw.finish().map_err(|e| format!("Failed to finalize TCC ZIP: {e}"))?;
    Ok(rel_zip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_database;
    use zip::ZipArchive;

    #[test]
    fn test_schedule3_capital_allowance_and_disposal() {
        // ICT Computer RM 5,000.00 (500,000 sen): IA 20%, AA 40%
        let (acc_y1, re_y1) = calculate_capital_allowance(500_000, 20.0, 40.0, 2026, 2026);
        assert_eq!(acc_y1, 300_000); // 60% in year 1
        assert_eq!(re_y1, 200_000);  // 40% residual

        let (acc_y2, re_y2) = calculate_capital_allowance(500_000, 20.0, 40.0, 2026, 2027);
        assert_eq!(acc_y2, 500_000); // Remaining 40% claimed in year 2
        assert_eq!(re_y2, 0);

        // Small value asset RM 1,800: 100% immediate
        let (sv_acc, sv_re) = calculate_capital_allowance(180_000, 100.0, 0.0, 2026, 2026);
        assert_eq!(sv_acc, 180_000);
        assert_eq!(sv_re, 0);

        // Balancing Allowance (sold below residual exp)
        assert_eq!(calculate_balancing_adjustment(150_000, 200_000, 300_000), -50_000);
        // Balancing Charge (capped at accumulated CA)
        assert_eq!(calculate_balancing_adjustment(600_000, 200_000, 300_000), 300_000);
    }

    #[test]
    fn test_tcc_tax_pack_zip_export() {
        let tmp_root = std::env::temp_dir().join(format!(
            "ferrodesk_phase3_tcc_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_root);
        fs::create_dir_all(tmp_root.join("Database").join("backups")).unwrap();
        let conn = init_database(&tmp_root).unwrap();

        let rel = build_tcc_tax_pack_zip(&tmp_root, &conn, 2026).unwrap();
        let abs = tmp_root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        assert!(abs.is_file());

        let mut z = ZipArchive::new(File::open(&abs).unwrap()).unwrap();
        for expected in [
            "01_Form_B_PnL_Summary_YA2026.csv",
            "02_Cashflow_Ledger_YA2026.csv",
            "03_Fixed_Assets_Capital_Allowance_YA2026.csv",
            "04_TCC_Readiness_Checklist_YA2026.csv",
        ] {
            assert!(z.by_name(expected).is_ok(), "Missing {expected} in TCC ZIP");
        }

        drop(conn);
        let _ = fs::remove_dir_all(&tmp_root);
    }
}
