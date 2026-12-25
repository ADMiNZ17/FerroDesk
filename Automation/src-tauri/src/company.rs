use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use crate::excel::{
    clear_template_logo, replace_template_logo, sync_company_to_template_xlsx, CompanySetupFields,
};

const MAX_LOGO_BYTES: usize = 4 * 1024 * 1024; // 4 MB
const MAX_DOC_PREFIX_LEN: usize = 16;
const DEFAULT_DOC_PREFIX: &str = "COMP";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BootstrapStatus {
    pub workspace_root: String,
    pub templates_dir: String,
    pub database_path: String,
    pub database_exists: bool,
    pub setup_completed: bool,
    pub has_company_logo: bool,
    pub existing_data_detected: bool,
    pub app_version: String,
    pub company_name: String,
    pub doc_prefix: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CompanyProfileDto {
    pub id: i64,
    pub company_name: String,
    pub ssm_reg_no: String,
    pub lhdn_tin: Option<String>,
    pub msic_code: Option<String>,
    pub sst_registered: bool,
    pub sst_reg_no: Option<String>,
    pub address_line1: String,
    pub address_line2: String,
    pub address_line3: String,
    pub correspondence_address: Option<String>,
    pub phone: String,
    pub email: String,
    pub signatory_name: String,
    pub signatory_title: String,
    pub bank_name: String,
    pub bank_account_no: String,
    pub bank_account_name: String,
    pub default_qt_days: i64,
    pub default_inv_days: i64,
    pub default_lo_days: i64,
    pub default_so_days: i64,
    pub setup_completed: bool,
    pub doc_prefix: String,
    pub logo_path: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct SaveCompanySetupInput {
    pub company_name: String,
    #[serde(default)]
    pub doc_prefix: String,
    #[serde(default)]
    pub ssm_reg_no: String,
    #[serde(default)]
    pub lhdn_tin: Option<String>,
    #[serde(default)]
    pub msic_code: Option<String>,
    #[serde(default)]
    pub sst_registered: bool,
    #[serde(default)]
    pub sst_reg_no: Option<String>,
    #[serde(default)]
    pub address_line1: String,
    #[serde(default)]
    pub address_line2: String,
    #[serde(default)]
    pub address_line3: String,
    #[serde(default)]
    pub correspondence_address: Option<String>,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub signatory_name: String,
    #[serde(default)]
    pub signatory_title: String,
    #[serde(default)]
    pub bank_name: String,
    #[serde(default)]
    pub bank_account_no: String,
    #[serde(default)]
    pub bank_account_name: String,
    #[serde(default)]
    pub start_qt_no: Option<i64>,
    #[serde(default)]
    pub start_inv_no: Option<i64>,
    #[serde(default)]
    pub start_lo_no: Option<i64>,
    #[serde(default)]
    pub start_so_no: Option<i64>,
    #[serde(default)]
    pub seed_demo_data: bool,
    #[serde(default, alias = "ai_framework")]
    pub preferred_ai_framework: Option<String>,
    #[serde(default)]
    pub logo_base64: Option<String>,
    #[serde(default)]
    pub remove_logo: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct CompanyLogoResult {
    pub has_logo: bool,
    pub logo_path: Option<String>,
    pub data_url: Option<String>,
}

/// Sanitizes a document prefix to uppercase ASCII alphanumeric characters (max 16 chars),
/// falling back to `"COMP"` if empty after sanitization.
pub fn sanitize_doc_prefix(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .take(MAX_DOC_PREFIX_LEN)
        .collect();
    if cleaned.is_empty() {
        DEFAULT_DOC_PREFIX.to_string()
    } else {
        cleaned
    }
}

fn opt_trim(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Ensures the extended onboarding/branding columns exist on `company_profile` idempotently.
fn ensure_company_profile_columns(conn: &Connection) -> Result<(), String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(company_profile)")
        .map_err(|e| format!("Failed to inspect company_profile columns: {e}"))?;
    let existing: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| format!("Failed to read company_profile table_info: {e}"))?
        .filter_map(Result::ok)
        .collect();

    let additions = [
        ("setup_completed", "ALTER TABLE company_profile ADD COLUMN setup_completed INTEGER NOT NULL DEFAULT 0"),
        ("doc_prefix", "ALTER TABLE company_profile ADD COLUMN doc_prefix TEXT NOT NULL DEFAULT 'COMP'"),
        ("logo_path", "ALTER TABLE company_profile ADD COLUMN logo_path TEXT"),
        ("sst_reg_no", "ALTER TABLE company_profile ADD COLUMN sst_reg_no TEXT"),
    ];

    for (col, ddl) in additions {
        if !existing.iter().any(|c| c.eq_ignore_ascii_case(col)) {
            conn.execute(ddl, [])
                .map_err(|e| format!("Failed to migrate company_profile.{col}: {e}"))?;
        }
    }

    conn.execute("INSERT OR IGNORE INTO company_profile (id) VALUES (1)", [])
        .map_err(|e| format!("Failed to ensure default company_profile row: {e}"))?;

    Ok(())
}

/// Loads the singleton company profile (`id = 1`) from SQLite.
pub fn get_company_profile_inner(conn: &Connection) -> Result<CompanyProfileDto, String> {
    ensure_company_profile_columns(conn)?;

    conn.query_row(
        "SELECT id, company_name, ssm_reg_no, lhdn_tin, msic_code, sst_registered, sst_reg_no,
                address_line1, address_line2, address_line3, correspondence_address,
                phone, email, signatory_name, signatory_title,
                bank_name, bank_account_no, bank_account_name,
                default_qt_days, default_inv_days, default_lo_days, default_so_days,
                COALESCE(setup_completed, 0), COALESCE(doc_prefix, 'COMP'), logo_path
         FROM company_profile WHERE id = 1",
        [],
        |r| {
            Ok(CompanyProfileDto {
                id: r.get(0)?,
                company_name: r.get(1)?,
                ssm_reg_no: r.get(2)?,
                lhdn_tin: r.get(3)?,
                msic_code: r.get(4)?,
                sst_registered: r.get::<_, i64>(5)? != 0,
                sst_reg_no: r.get(6)?,
                address_line1: r.get(7)?,
                address_line2: r.get(8)?,
                address_line3: r.get(9)?,
                correspondence_address: r.get(10)?,
                phone: r.get(11)?,
                email: r.get(12)?,
                signatory_name: r.get(13)?,
                signatory_title: r.get(14)?,
                bank_name: r.get(15)?,
                bank_account_no: r.get(16)?,
                bank_account_name: r.get(17)?,
                default_qt_days: r.get(18)?,
                default_inv_days: r.get(19)?,
                default_lo_days: r.get(20)?,
                default_so_days: r.get(21)?,
                setup_completed: r.get::<_, i64>(22)? != 0,
                doc_prefix: r.get(23)?,
                logo_path: r.get(24)?,
            })
        },
    )
    .map_err(|e| format!("Failed to load company_profile: {e}"))
}

fn detect_image_format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    // Returns (file_extension, mime_type)
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1A\n" {
        Some(("png", "image/png"))
    } else if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        Some(("jpg", "image/jpeg"))
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else {
        None
    }
}

fn strip_base64_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    let payload = if trimmed.starts_with("data:") {
        if let Some(idx) = trimmed.find(";base64,") {
            &trimmed[idx + 8..]
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    payload.chars().filter(|c| !c.is_ascii_whitespace()).collect()
}

fn iter_template_xlsx_files(ssm_root: &Path) -> Vec<std::path::PathBuf> {
    let tpl_dir = ssm_root.join("Templete");
    let Ok(entries) = fs::read_dir(&tpl_dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with("~$") {
            continue;
        }
        if name.to_ascii_lowercase().ends_with(".xlsx") {
            files.push(path);
        }
    }
    files.sort();
    files
}

fn read_active_logo_bytes(ssm_root: &Path, logo_path: Option<&str>) -> Option<Vec<u8>> {
    let rel = logo_path.map(str::trim).filter(|s| !s.is_empty())?;
    let full = ssm_root.join(rel);
    if !full.is_file() {
        return None;
    }
    fs::read(&full).ok().filter(|bytes| !bytes.is_empty())
}

fn sync_logo_to_all_templates(ssm_root: &Path, logo_bytes: Option<&[u8]>) -> Result<(), String> {
    for tpl_path in iter_template_xlsx_files(ssm_root) {
        match logo_bytes.filter(|b| !b.is_empty()) {
            Some(bytes) => {
                replace_template_logo(&tpl_path, bytes).map_err(|e| {
                    format!(
                        "Failed to update logo in template {}: {e}",
                        tpl_path.display()
                    )
                })?;
            }
            None => {
                clear_template_logo(&tpl_path).map_err(|e| {
                    format!(
                        "Failed to clear logo in template {}: {e}",
                        tpl_path.display()
                    )
                })?;
            }
        }
    }
    Ok(())
}

/// Seeds strictly neutral demo records (`Sample Client Sdn Bhd`, `client@example.com`,
/// `QT-<PREFIX>-0001`, `INV-<PREFIX>-0001`) only when `contacts` and `documents` are empty.
fn seed_neutral_demo_data(conn: &Connection, doc_prefix: &str) -> Result<(), String> {
    let contacts_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM contacts", [], |r| r.get(0))
        .unwrap_or(0);
    let docs_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
        .unwrap_or(0);
    if contacts_count > 0 || docs_count > 0 {
        return Ok(());
    }

    let qt_no = format!("QT-{doc_prefix}-0001");
    let inv_no = format!("INV-{doc_prefix}-0001");

    conn.execute(
        "INSERT INTO contacts (contact_type, name, organization_branch, phone, email, payment_terms_days, tags, notes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            "CUSTOMER",
            "Sample Client Sdn Bhd",
            "HQ Branch",
            "+60 12-345 6789",
            "client@example.com",
            30,
            r#"["Demo","Sample"]"#,
            "Neutral sample customer created during onboarding"
        ],
    )
    .map_err(|e| format!("Failed to seed neutral demo contact: {e}"))?;
    let client_id = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO documents (
            doc_type, doc_no, contact_id, reference_no, issue_date, due_or_target_date,
            project_summary, subtotal_sen, discount_sen, total_sen, status, xlsx_path, pdf_path, notes
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            "QT",
            &qt_no,
            client_id,
            Option::<String>::None,
            "2026-12-01",
            "2026-12-31",
            "Sample Consultation & System Maintenance (Demo)",
            45000_i64,
            0_i64,
            45000_i64,
            "Approved",
            format!("Quatation/{qt_no}_Quotation.xlsx"),
            Option::<String>::None,
            "Neutral demo quotation"
        ],
    )
    .map_err(|e| format!("Failed to seed neutral demo quotation: {e}"))?;
    let qt_id = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO documents (
            doc_type, doc_no, contact_id, source_doc_id, reference_no, issue_date, due_or_target_date,
            project_summary, subtotal_sen, discount_sen, total_sen, status, xlsx_path, pdf_path, notes
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            "INV",
            &inv_no,
            client_id,
            qt_id,
            &qt_no,
            "2026-12-05",
            "2027-01-04",
            "Sample Consultation & System Maintenance (Demo)",
            45000_i64,
            0_i64,
            45000_i64,
            "Unpaid",
            format!("Invoice/{inv_no}_Invoice.xlsx"),
            Option::<String>::None,
            "Neutral demo invoice"
        ],
    )
    .map_err(|e| format!("Failed to seed neutral demo invoice: {e}"))?;
    let inv_id = conn.last_insert_rowid();

    let demo_items = [
        (1_i64, 1.0_f64, "Hardware Inspection & Optimization", 25000_i64, 25000_i64),
        (2_i64, 1.0_f64, "Preventive Maintenance Service", 12000_i64, 12000_i64),
        (3_i64, 1.0_f64, "Verification & Reporting", 8000_i64, 8000_i64),
    ];
    for doc_id in [qt_id, inv_id] {
        for (order, qty, desc, unit_sen, amt_sen) in demo_items {
            conn.execute(
                "INSERT INTO document_items (document_id, line_order, is_checked, qty, description, unit_price_sen, amount_sen)
                 VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6)",
                params![doc_id, order, qty, desc, unit_sen, amt_sen],
            )
            .map_err(|e| format!("Failed to seed neutral demo item: {e}"))?;
        }
    }

    Ok(())
}

/// Returns a company-centric `BootstrapStatus` snapshot for onboarding/settings checks.
#[allow(dead_code)]
pub fn get_company_bootstrap_status(
    ssm_root: &Path,
    conn: &Connection,
) -> Result<BootstrapStatus, String> {
    let profile = get_company_profile_inner(conn)?;
    let db_path = crate::db::database_file_path(ssm_root);
    let contacts_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM contacts", [], |r| r.get(0))
        .unwrap_or(0);
    let docs_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
        .unwrap_or(0);
    let has_company_logo = read_active_logo_bytes(ssm_root, profile.logo_path.as_deref()).is_some();

    Ok(BootstrapStatus {
        workspace_root: ssm_root.to_string_lossy().to_string(),
        templates_dir: ssm_root.join("Templete").to_string_lossy().to_string(),
        database_path: db_path.to_string_lossy().to_string(),
        database_exists: db_path.is_file(),
        setup_completed: profile.setup_completed,
        has_company_logo,
        existing_data_detected: contacts_count > 0 || docs_count > 0,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        company_name: profile.company_name,
        doc_prefix: profile.doc_prefix,
    })
}

/// Saves company setup details to SQLite (`setup_completed = 1`), updates document sequences,
/// optionally seeds demo data and saves the active AI framework pointer, and propagates company
/// details + active logo (or 1x1 transparent PNG placeholder) into all `.xlsx` templates.
pub fn save_company_setup_inner(
    ssm_root: &Path,
    conn: &Connection,
    input: &SaveCompanySetupInput,
) -> Result<CompanyProfileDto, String> {
    ensure_company_profile_columns(conn)?;

    let company_name = input.company_name.trim();
    if company_name.is_empty() {
        return Err("Company name cannot be empty.".to_string());
    }

    let doc_prefix = sanitize_doc_prefix(&input.doc_prefix);
    let ssm_reg_no = input.ssm_reg_no.trim();
    let lhdn_tin = opt_trim(input.lhdn_tin.as_deref());
    let msic_code = opt_trim(input.msic_code.as_deref()).or_else(|| Some("62099".to_string()));
    let sst_registered_int: i64 = if input.sst_registered { 1 } else { 0 };
    let sst_reg_no = if input.sst_registered {
        opt_trim(input.sst_reg_no.as_deref())
    } else {
        None
    };
    let address_line1 = input.address_line1.trim();
    let address_line2 = input.address_line2.trim();
    let address_line3 = input.address_line3.trim();
    let correspondence_address = opt_trim(input.correspondence_address.as_deref());
    let phone = input.phone.trim();
    let email = input.email.trim();
    let signatory_name = input.signatory_name.trim();
    let signatory_title = input.signatory_title.trim();
    let bank_name = input.bank_name.trim();
    let bank_account_no = input.bank_account_no.trim();
    let bank_account_name = if input.bank_account_name.trim().is_empty() {
        company_name
    } else {
        input.bank_account_name.trim()
    };

    conn.execute(
        "INSERT INTO company_profile (
            id, company_name, ssm_reg_no, lhdn_tin, msic_code, sst_registered, sst_reg_no,
            address_line1, address_line2, address_line3, correspondence_address,
            phone, email, signatory_name, signatory_title, signatory_contact,
            bank_name, bank_account_no, bank_account_name,
            setup_completed, doc_prefix, updated_at
         ) VALUES (
            1, ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10,
            ?11, ?12, ?13, ?14, ?11,
            ?15, ?16, ?17,
            1, ?18, CURRENT_TIMESTAMP
         )
         ON CONFLICT(id) DO UPDATE SET
            company_name = excluded.company_name,
            ssm_reg_no = excluded.ssm_reg_no,
            lhdn_tin = excluded.lhdn_tin,
            msic_code = excluded.msic_code,
            sst_registered = excluded.sst_registered,
            sst_reg_no = excluded.sst_reg_no,
            address_line1 = excluded.address_line1,
            address_line2 = excluded.address_line2,
            address_line3 = excluded.address_line3,
            correspondence_address = excluded.correspondence_address,
            phone = excluded.phone,
            email = excluded.email,
            signatory_name = excluded.signatory_name,
            signatory_title = excluded.signatory_title,
            signatory_contact = excluded.signatory_contact,
            bank_name = excluded.bank_name,
            bank_account_no = excluded.bank_account_no,
            bank_account_name = excluded.bank_account_name,
            setup_completed = 1,
            doc_prefix = excluded.doc_prefix,
            updated_at = CURRENT_TIMESTAMP",
        params![
            company_name,
            ssm_reg_no,
            lhdn_tin,
            msic_code,
            sst_registered_int,
            sst_reg_no,
            address_line1,
            address_line2,
            address_line3,
            correspondence_address,
            phone,
            email,
            signatory_name,
            signatory_title,
            bank_name,
            bank_account_no,
            bank_account_name,
            doc_prefix,
        ],
    )
    .map_err(|e| format!("Failed to save company_profile: {e}"))?;

    // Update document sequence prefixes and optional starting numbers
    let seq_specs = [
        ("QT", input.start_qt_no.unwrap_or(0)),
        ("INV", input.start_inv_no.unwrap_or(0)),
        ("LO", input.start_lo_no.unwrap_or(0)),
        ("SO", input.start_so_no.unwrap_or(0)),
    ];
    for (dt, start_no) in seq_specs {
        let prefix = format!("{dt}-{doc_prefix}-");
        if start_no >= 1 {
            let last_num = (start_no - 1).max(0);
            conn.execute(
                "INSERT INTO document_sequences (doc_type, prefix, last_number, zero_pad)
                 VALUES (?1, ?2, ?3, 4)
                 ON CONFLICT(doc_type) DO UPDATE SET
                    prefix = excluded.prefix,
                    last_number = excluded.last_number",
                params![dt, prefix, last_num],
            )
            .map_err(|e| format!("Failed to update sequence {dt}: {e}"))?;
        } else {
            conn.execute(
                "INSERT INTO document_sequences (doc_type, prefix, last_number, zero_pad)
                 VALUES (?1, ?2, 0, 4)
                 ON CONFLICT(doc_type) DO UPDATE SET
                    prefix = excluded.prefix",
                params![dt, prefix],
            )
            .map_err(|e| format!("Failed to update sequence prefix {dt}: {e}"))?;
        }
    }

    // Handle optional inline logo removal or upload during setup save
    if input.remove_logo {
        let branding_dir = ssm_root.join("Database").join("branding");
        clear_existing_branding_logos(&branding_dir);
        conn.execute(
            "UPDATE company_profile SET logo_path = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = 1",
            [],
        )
        .map_err(|e| format!("Failed to clear company_profile.logo_path: {e}"))?;
    } else if let Some(ref b64) = input.logo_base64 {
        if !b64.trim().is_empty() {
            store_logo_file_and_db(ssm_root, conn, "company_logo.png", b64)?;
        }
    }

    // Seed neutral demo sample data only when requested AND contacts/documents are empty
    if input.seed_demo_data {
        seed_neutral_demo_data(conn, &doc_prefix)?;
    }

    // Persist active AI framework selection into workspace pointer (non-fatal if unwritable)
    if let Some(ref fw) = input.preferred_ai_framework {
        let fw_trimmed = fw.trim();
        if !fw_trimmed.is_empty() {
            let _ = crate::workspace::save_active_ai_framework(fw_trimmed);
        }
    }

    let profile = get_company_profile_inner(conn)?;

    // Propagate updated company details + active logo (or None when empty) to all templates
    let setup_fields = CompanySetupFields {
        company_name: profile.company_name.clone(),
        ssm_reg_no: profile.ssm_reg_no.clone(),
        address_line1: profile.address_line1.clone(),
        address_line2: profile.address_line2.clone(),
        address_line3: profile.address_line3.clone(),
        correspondence_address: profile.correspondence_address.clone(),
        phone: profile.phone.clone(),
        email: profile.email.clone(),
        signatory_name: profile.signatory_name.clone(),
        signatory_title: profile.signatory_title.clone(),
        signatory_contact: Some(profile.phone.clone()),
        bank_name: profile.bank_name.clone(),
        bank_account_no: profile.bank_account_no.clone(),
        bank_account_name: profile.bank_account_name.clone(),
        default_qt_days: Some(profile.default_qt_days),
        default_inv_days: Some(profile.default_inv_days),
        default_lo_days: Some(profile.default_lo_days),
        default_so_days: Some(profile.default_so_days),
    };
    let logo_bytes = read_active_logo_bytes(ssm_root, profile.logo_path.as_deref());

    for tpl_path in iter_template_xlsx_files(ssm_root) {
        sync_company_to_template_xlsx(&tpl_path, &setup_fields, logo_bytes.as_deref()).map_err(
            |e| {
                format!(
                    "Failed to sync company details/logo in template {}: {e}",
                    tpl_path.display()
                )
            },
        )?;
    }

    Ok(profile)
}

/// Concise alias for `save_company_setup_inner`.
#[allow(dead_code)]
pub fn save_company_setup(
    ssm_root: &Path,
    conn: &Connection,
    input: &SaveCompanySetupInput,
) -> Result<CompanyProfileDto, String> {
    save_company_setup_inner(ssm_root, conn, input)
}

fn clear_existing_branding_logos(branding_dir: &Path) {
    if let Ok(entries) = fs::read_dir(branding_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                    if name.starts_with("company_logo.") {
                        let _ = fs::remove_file(path);
                    }
                }
            }
        }
    }
}

fn store_logo_file_and_db(
    ssm_root: &Path,
    conn: &Connection,
    filename: &str,
    base64_data: &str,
) -> Result<(Vec<u8>, String, &'static str), String> {
    let cleaned_b64 = strip_base64_prefix(base64_data);
    if cleaned_b64.is_empty() {
        return Err("Logo image payload is empty.".to_string());
    }

    let bytes = BASE64_STANDARD
        .decode(&cleaned_b64)
        .map_err(|e| format!("Invalid base64 image data for '{filename}': {e}"))?;

    if bytes.is_empty() {
        return Err("Decoded logo file is empty.".to_string());
    }
    if bytes.len() > MAX_LOGO_BYTES {
        return Err(format!(
            "Logo file exceeds maximum size of 4 MB ({} bytes).",
            bytes.len()
        ));
    }

    let (ext, mime) = detect_image_format(&bytes).ok_or_else(|| {
        format!(
            "Unsupported image format for '{filename}'. Please upload a valid PNG, JPEG, or WEBP image."
        )
    })?;

    let branding_dir = ssm_root.join("Database").join("branding");
    fs::create_dir_all(&branding_dir)
        .map_err(|e| format!("Failed to create branding directory: {e}"))?;

    clear_existing_branding_logos(&branding_dir);

    let dest_name = format!("company_logo.{ext}");
    let dest_path = branding_dir.join(&dest_name);
    fs::write(&dest_path, &bytes)
        .map_err(|e| format!("Failed to write logo file {}: {e}", dest_path.display()))?;

    let rel_path = format!("Database/branding/{dest_name}");
    conn.execute(
        "UPDATE company_profile SET logo_path = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = 1",
        params![rel_path],
    )
    .map_err(|e| format!("Failed to save company_profile.logo_path: {e}"))?;

    Ok((bytes, rel_path, mime))
}

/// Validates and stores a company logo under `<ssm_root>/Database/branding/company_logo.<ext>`,
/// updates `company_profile.logo_path`, and embeds the logo into all `.xlsx` templates.
pub fn upload_company_logo_inner(
    ssm_root: &Path,
    conn: &Connection,
    filename: &str,
    base64_data: &str,
) -> Result<CompanyLogoResult, String> {
    ensure_company_profile_columns(conn)?;

    let (bytes, rel_path, mime) = store_logo_file_and_db(ssm_root, conn, filename, base64_data)?;
    sync_logo_to_all_templates(ssm_root, Some(&bytes))?;

    let data_url = format!("data:{mime};base64,{}", BASE64_STANDARD.encode(&bytes));
    Ok(CompanyLogoResult {
        has_logo: true,
        logo_path: Some(rel_path),
        data_url: Some(data_url),
    })
}

/// Concise alias for `upload_company_logo_inner`.
#[allow(dead_code)]
pub fn upload_company_logo(
    ssm_root: &Path,
    conn: &Connection,
    filename: &str,
    base64_bytes: &str,
) -> Result<CompanyLogoResult, String> {
    upload_company_logo_inner(ssm_root, conn, filename, base64_bytes)
}

/// Removes the stored company logo from disk and SQLite, and clears embedded logos from all
/// `.xlsx` templates (leaving `xl/media/` empty on clean templates or restoring a 1x1 transparent
/// PNG placeholder on legacy `richData` templates).
pub fn remove_company_logo_inner(
    ssm_root: &Path,
    conn: &Connection,
) -> Result<CompanyLogoResult, String> {
    ensure_company_profile_columns(conn)?;

    let branding_dir = ssm_root.join("Database").join("branding");
    clear_existing_branding_logos(&branding_dir);

    conn.execute(
        "UPDATE company_profile SET logo_path = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = 1",
        [],
    )
    .map_err(|e| format!("Failed to clear company_profile.logo_path: {e}"))?;

    sync_logo_to_all_templates(ssm_root, None)?;

    Ok(CompanyLogoResult {
        has_logo: false,
        logo_path: None,
        data_url: None,
    })
}

/// Concise alias for `remove_company_logo_inner`.
#[allow(dead_code)]
pub fn remove_company_logo(
    ssm_root: &Path,
    conn: &Connection,
) -> Result<CompanyLogoResult, String> {
    remove_company_logo_inner(ssm_root, conn)
}

/// Returns the company logo as a `data:image/<mime>;base64,...` URL if configured and present on
/// disk, or `Ok(None)` otherwise (empty by default).
pub fn get_company_logo_data_url_inner(
    ssm_root: &Path,
    conn: &Connection,
) -> Result<Option<String>, String> {
    ensure_company_profile_columns(conn)?;

    let logo_path: Option<String> = conn
        .query_row(
            "SELECT logo_path FROM company_profile WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .map_err(|e| format!("Failed to query company_profile.logo_path: {e}"))?;

    let Some(rel) = logo_path.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };

    let full_path = ssm_root.join(&rel);
    if !full_path.is_file() {
        return Ok(None);
    }

    let bytes = fs::read(&full_path)
        .map_err(|e| format!("Failed to read logo file {}: {e}", full_path.display()))?;
    if bytes.is_empty() {
        return Ok(None);
    }

    let mime = detect_image_format(&bytes)
        .map(|(_, m)| m)
        .unwrap_or_else(|| {
            let lower = rel.to_ascii_lowercase();
            if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                "image/jpeg"
            } else if lower.ends_with(".webp") {
                "image/webp"
            } else {
                "image/png"
            }
        });

    Ok(Some(format!(
        "data:{mime};base64,{}",
        BASE64_STANDARD.encode(&bytes)
    )))
}

/// Concise alias for `get_company_logo_data_url_inner`.
#[allow(dead_code)]
pub fn get_company_logo_data_url(
    ssm_root: &Path,
    conn: &Connection,
) -> Result<Option<String>, String> {
    get_company_logo_data_url_inner(ssm_root, conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::excel::{resolve_template_path, TRANSPARENT_1X1_PNG};
    use std::io::Read;
    use zip::ZipArchive;

    fn setup_in_memory_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE company_profile (
                id INTEGER PRIMARY KEY,
                company_name TEXT NOT NULL DEFAULT '',
                ssm_reg_no TEXT NOT NULL DEFAULT '',
                lhdn_tin TEXT,
                msic_code TEXT DEFAULT '62099',
                sst_registered INTEGER NOT NULL DEFAULT 0,
                sst_reg_no TEXT,
                address_line1 TEXT NOT NULL DEFAULT '',
                address_line2 TEXT NOT NULL DEFAULT '',
                address_line3 TEXT NOT NULL DEFAULT '',
                correspondence_address TEXT,
                phone TEXT NOT NULL DEFAULT '',
                email TEXT NOT NULL DEFAULT '',
                signatory_name TEXT NOT NULL DEFAULT '',
                signatory_title TEXT NOT NULL DEFAULT '',
                signatory_contact TEXT NOT NULL DEFAULT '',
                bank_name TEXT NOT NULL DEFAULT '',
                bank_account_no TEXT NOT NULL DEFAULT '',
                bank_account_name TEXT NOT NULL DEFAULT '',
                default_qt_days INTEGER NOT NULL DEFAULT 30,
                default_inv_days INTEGER NOT NULL DEFAULT 30,
                default_lo_days INTEGER NOT NULL DEFAULT 14,
                default_so_days INTEGER NOT NULL DEFAULT 7,
                setup_completed INTEGER NOT NULL DEFAULT 0,
                doc_prefix TEXT NOT NULL DEFAULT 'COMP',
                logo_path TEXT,
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            INSERT INTO company_profile (id) VALUES (1);
            CREATE TABLE document_sequences (
                doc_type TEXT PRIMARY KEY,
                prefix TEXT NOT NULL,
                last_number INTEGER NOT NULL DEFAULT 0,
                zero_pad INTEGER NOT NULL DEFAULT 4
            );
            INSERT INTO document_sequences VALUES ('QT', 'QT-COMP-', 0, 4);
            INSERT INTO document_sequences VALUES ('INV', 'INV-COMP-', 0, 4);
            INSERT INTO document_sequences VALUES ('LO', 'LO-COMP-', 0, 4);
            INSERT INTO document_sequences VALUES ('SO', 'SO-COMP-', 0, 4);
            CREATE TABLE contacts (
                id INTEGER PRIMARY KEY,
                contact_type TEXT,
                name TEXT,
                organization_branch TEXT,
                phone TEXT,
                email TEXT,
                payment_terms_days INTEGER,
                tags TEXT,
                notes TEXT
            );
            CREATE TABLE documents (
                id INTEGER PRIMARY KEY,
                doc_type TEXT,
                doc_no TEXT,
                contact_id INTEGER,
                source_doc_id INTEGER,
                reference_no TEXT,
                issue_date TEXT,
                due_or_target_date TEXT,
                project_summary TEXT,
                subtotal_sen INTEGER,
                discount_sen INTEGER,
                total_sen INTEGER,
                status TEXT,
                xlsx_path TEXT,
                pdf_path TEXT,
                notes TEXT
            );
            CREATE TABLE document_items (
                id INTEGER PRIMARY KEY,
                document_id INTEGER,
                line_order INTEGER,
                is_checked INTEGER,
                qty REAL,
                description TEXT,
                unit_price_sen INTEGER,
                amount_sen INTEGER
            );",
        )
        .unwrap();
        conn
    }

    #[test]
    fn test_sanitize_doc_prefix() {
        assert_eq!(sanitize_doc_prefix("acme-tech!"), "ACMETECH");
        assert_eq!(sanitize_doc_prefix("  my_co 123 "), "MYCO123");
        assert_eq!(sanitize_doc_prefix("---"), "COMP");
        assert_eq!(sanitize_doc_prefix(""), "COMP");
        assert_eq!(
            sanitize_doc_prefix("ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
            "ABCDEFGHIJKLMNOP"
        );
    }

    #[test]
    fn test_logo_upload_remove_and_clean_logo_free_template() {
        let conn = setup_in_memory_db();
        let tmp_root = std::env::temp_dir().join(format!(
            "ferrodesk_company_logo_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_root);
        fs::create_dir_all(tmp_root.join("Templete")).unwrap();
        fs::create_dir_all(tmp_root.join("Database")).unwrap();

        let test_tpl = tmp_root.join("Templete").join("Quotation_Template.xlsx");
        if let Ok(real_tpl) = resolve_template_path(&crate::db::resolve_ssm_root(), "QT") {
            fs::copy(&real_tpl, &test_tpl).unwrap();
        }

        // Empty by default
        assert!(get_company_logo_data_url_inner(&tmp_root, &conn)
            .unwrap()
            .is_none());

        // Reject invalid magic bytes
        let bad_b64 = BASE64_STANDARD.encode(b"not-an-image-at-all");
        assert!(upload_company_logo_inner(&tmp_root, &conn, "bad.png", &bad_b64).is_err());

        // Upload valid PNG with data URI prefix -> embeds into clean logo-free template
        let valid_b64 = format!(
            "data:image/png;base64,{}",
            BASE64_STANDARD.encode(TRANSPARENT_1X1_PNG)
        );
        let uploaded =
            upload_company_logo_inner(&tmp_root, &conn, "acme_logo.png", &valid_b64).unwrap();
        assert!(uploaded.has_logo);
        assert_eq!(
            uploaded.logo_path.as_deref(),
            Some("Database/branding/company_logo.png")
        );
        assert!(uploaded
            .data_url
            .as_deref()
            .unwrap()
            .starts_with("data:image/png;base64,"));

        if test_tpl.is_file() {
            let f = fs::File::open(&test_tpl).unwrap();
            let mut z = ZipArchive::new(f).unwrap();
            let mut img_bytes = Vec::new();
            z.by_name("xl/media/image1.png")
                .unwrap()
                .read_to_end(&mut img_bytes)
                .unwrap();
            assert_eq!(img_bytes.as_slice(), TRANSPARENT_1X1_PNG);
        }

        // Upload JPEG -> replaces old PNG cleanly
        let jpeg_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
        let jpg_b64 = BASE64_STANDARD.encode(&jpeg_bytes);
        let uploaded_jpg =
            upload_company_logo_inner(&tmp_root, &conn, "logo.jpg", &jpg_b64).unwrap();
        assert_eq!(
            uploaded_jpg.logo_path.as_deref(),
            Some("Database/branding/company_logo.jpg")
        );
        assert!(!tmp_root
            .join("Database/branding/company_logo.png")
            .exists());
        assert!(tmp_root
            .join("Database/branding/company_logo.jpg")
            .is_file());

        // Data URL returns JPEG mime
        let fetched = get_company_logo_data_url_inner(&tmp_root, &conn)
            .unwrap()
            .unwrap();
        assert!(fetched.starts_with("data:image/jpeg;base64,"));

        // Remove logo -> deletes file and cleans injected drawing/media from clean template
        let removed = remove_company_logo_inner(&tmp_root, &conn).unwrap();
        assert!(!removed.has_logo);
        assert!(removed.logo_path.is_none());
        assert!(get_company_logo_data_url_inner(&tmp_root, &conn)
            .unwrap()
            .is_none());

        if test_tpl.is_file() {
            let f = fs::File::open(&test_tpl).unwrap();
            let mut z = ZipArchive::new(f).unwrap();
            assert!(z.by_name("xl/media/image1.png").is_err());
            assert!(z.by_name("xl/media/image1.jpg").is_err());
        }

        let _ = fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn test_save_company_setup_and_template_sync() {
        let conn = setup_in_memory_db();
        let tmp_root = std::env::temp_dir().join(format!(
            "ferrodesk_company_setup_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_root);
        fs::create_dir_all(tmp_root.join("Templete")).unwrap();
        fs::create_dir_all(tmp_root.join("Database")).unwrap();

        let test_qt = tmp_root.join("Templete").join("Quotation_Template.xlsx");
        let test_lo = tmp_root.join("Templete").join("Local_Order_Template.xlsx");
        if let Ok(real_tpl) = resolve_template_path(&crate::db::resolve_ssm_root(), "QT") {
            fs::copy(&real_tpl, &test_qt).unwrap();
        }
        if let Ok(real_lo) = resolve_template_path(&crate::db::resolve_ssm_root(), "LO") {
            fs::copy(&real_lo, &test_lo).unwrap();
        }

        let input = SaveCompanySetupInput {
            company_name: "ACME TEST SDN BHD".to_string(),
            doc_prefix: "acme-01".to_string(),
            ssm_reg_no: "202601099999 (009999999-T)".to_string(),
            lhdn_tin: Some("C1234567890".to_string()),
            msic_code: Some("62099".to_string()),
            sst_registered: true,
            sst_reg_no: Some("W10-2026-00001234".to_string()),
            address_line1: "UNIT 8, TEST PLAZA,".to_string(),
            address_line2: "JALAN INNOVASI 2,".to_string(),
            address_line3: "50000 KUALA LUMPUR".to_string(),
            correspondence_address: Some("PO BOX 123 KUALA LUMPUR".to_string()),
            phone: "+60 12-345 6789".to_string(),
            email: "billing@acme-test.example".to_string(),
            signatory_name: "Aina Test".to_string(),
            signatory_title: "Director".to_string(),
            bank_name: "DEMO BANK".to_string(),
            bank_account_no: "000123456789".to_string(),
            bank_account_name: "ACME TEST SDN BHD".to_string(),
            start_qt_no: Some(5),
            start_inv_no: Some(10),
            start_lo_no: Some(1),
            start_so_no: None,
            seed_demo_data: true,
            preferred_ai_framework: None,
            logo_base64: None,
            remove_logo: false,
        };

        let saved = save_company_setup_inner(&tmp_root, &conn, &input).unwrap();
        assert!(saved.setup_completed);
        assert_eq!(saved.doc_prefix, "ACME01");
        assert_eq!(saved.company_name, "ACME TEST SDN BHD");
        assert_eq!(saved.sst_reg_no.as_deref(), Some("W10-2026-00001234"));

        // Verify neutral demo data seeded cleanly
        let (demo_name, demo_email): (String, String) = conn
            .query_row(
                "SELECT name, email FROM contacts LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(demo_name, "Sample Client Sdn Bhd");
        assert_eq!(demo_email, "client@example.com");

        let demo_qt_no: String = conn
            .query_row(
                "SELECT doc_no FROM documents WHERE doc_type = 'QT' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(demo_qt_no, "QT-ACME01-0001");

        // Verify BootstrapStatus snapshot
        let status = get_company_bootstrap_status(&tmp_root, &conn).unwrap();
        assert!(status.setup_completed);
        assert!(!status.has_company_logo);
        assert!(status.existing_data_detected);
        assert_eq!(status.doc_prefix, "ACME01");

        let (qt_prefix, qt_last): (String, i64) = conn
            .query_row(
                "SELECT prefix, last_number FROM document_sequences WHERE doc_type = 'QT'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(qt_prefix, "QT-ACME01-");
        assert_eq!(qt_last, 4);

        let (inv_prefix, inv_last): (String, i64) = conn
            .query_row(
                "SELECT prefix, last_number FROM document_sequences WHERE doc_type = 'INV'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(inv_prefix, "INV-ACME01-");
        assert_eq!(inv_last, 9);

        if test_qt.is_file() {
            let f = fs::File::open(&test_qt).unwrap();
            let mut z = ZipArchive::new(f).unwrap();
            let mut sst = String::new();
            z.by_name("xl/sharedStrings.xml")
                .unwrap()
                .read_to_string(&mut sst)
                .unwrap();
            assert!(sst.contains("ACME TEST SDN BHD"));
            assert!(sst.contains("DEMO BANK"));
            assert!(sst.contains("000123456789"));
            assert!(
                z.by_name("xl/media/image1.png").is_err(),
                "Logo-free setup must leave xl/media/ empty"
            );
        }

        if test_lo.is_file() {
            let f = fs::File::open(&test_lo).unwrap();
            let mut z = ZipArchive::new(f).unwrap();
            let mut sst = String::new();
            z.by_name("xl/sharedStrings.xml")
                .unwrap()
                .read_to_string(&mut sst)
                .unwrap();
            assert!(sst.contains("ACME TEST SDN BHD"));
            assert!(sst.contains("UNIT 8, TEST PLAZA,"));
            assert!(
                !sst.contains("DEMO BANK"),
                "Local Order delivery address section should not be overwritten with bank name"
            );
        }

        let _ = fs::remove_dir_all(&tmp_root);
    }
}
