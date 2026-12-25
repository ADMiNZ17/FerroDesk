use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Embedded baseline SQL schema used as a fresh-install fallback whenever
/// `<workspace_root>/Database/migrations/001_initial_schema.sql` is not present on disk.
const EMBEDDED_INITIAL_SCHEMA_SQL: &str =
    include_str!("../../../Database/migrations/001_initial_schema.sql");

/// Delegates root resolution to `crate::workspace::resolve_ssm_root()`.
pub fn resolve_ssm_root() -> PathBuf {
    crate::workspace::resolve_ssm_root()
}

/// Resolves the active SQLite database path:
/// 1. `<root>/Database/workspace.db` (normalized FerroDesk default) if present
/// 2. `<root>/Database/admnz_ssm.db` (legacy workspace auto-detection so existing user data is never lost)
/// 3. `<root>/Database/workspace.db` for brand-new installations
pub fn database_file_path(ssm_root: &Path) -> PathBuf {
    crate::workspace::resolve_database_path(ssm_root)
}

fn run_company_profile_migrations(conn: &Connection) -> Result<(), String> {
    let mut existing_cols = HashSet::new();
    {
        let mut stmt = conn
            .prepare("PRAGMA table_info(company_profile)")
            .map_err(|e| format!("Failed to inspect company_profile schema: {e}"))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| format!("Failed to read company_profile columns: {e}"))?;
        for col in rows.filter_map(Result::ok) {
            existing_cols.insert(col.to_lowercase());
        }
    }

    let migrations = [
        (
            "setup_completed",
            "ALTER TABLE company_profile ADD COLUMN setup_completed INTEGER NOT NULL DEFAULT 0;",
        ),
        (
            "doc_prefix",
            "ALTER TABLE company_profile ADD COLUMN doc_prefix TEXT NOT NULL DEFAULT 'COMP';",
        ),
        (
            "logo_path",
            "ALTER TABLE company_profile ADD COLUMN logo_path TEXT;",
        ),
        (
            "sst_reg_no",
            "ALTER TABLE company_profile ADD COLUMN sst_reg_no TEXT;",
        ),
        (
            "preferred_ai_framework",
            "ALTER TABLE company_profile ADD COLUMN preferred_ai_framework TEXT DEFAULT 'AUTO';",
        ),
    ];

    for (col_name, ddl) in migrations {
        if !existing_cols.contains(col_name) {
            conn.execute_batch(ddl).map_err(|e| {
                format!("Failed to add company_profile.{col_name} column: {e}")
            })?;
        }
    }

    Ok(())
}

pub fn init_database(ssm_root: &Path) -> Result<Connection, String> {
    let db_dir = ssm_root.join("Database");
    fs::create_dir_all(&db_dir)
        .map_err(|e| format!("Failed to create Database directory: {e}"))?;

    let db_path = database_file_path(ssm_root);
    let conn = Connection::open(&db_path)
        .map_err(|e| format!("Failed to open SQLite database at {}: {e}", db_path.display()))?;

    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
        .map_err(|e| format!("Failed to enable WAL/FK pragmas: {e}"))?;

    let migration_path = db_dir.join("migrations").join("001_initial_schema.sql");
    let schema_sql = if migration_path.is_file() {
        fs::read_to_string(&migration_path).map_err(|e| {
            format!(
                "Failed to read migration SQL at {}: {e}",
                migration_path.display()
            )
        })?
    } else {
        EMBEDDED_INITIAL_SCHEMA_SQL.to_string()
    };

    conn.execute_batch(&schema_sql)
        .map_err(|e| format!("Failed to execute 001_initial_schema.sql: {e}"))?;

    // Idempotent company_profile schema upgrades (onboarding, doc_prefix, logo_path, sst_reg_no, preferred_ai_framework)
    run_company_profile_migrations(&conn)?;

    // Idempotent AI settings & chat history tables (upgrades existing databases seamlessly)
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS ai_settings (
            id              INTEGER PRIMARY KEY CHECK (id = 1),
            active_engine   TEXT NOT NULL DEFAULT 'IGPU_780M',
            local_endpoint  TEXT NOT NULL DEFAULT 'http://localhost:13305/v1',
            local_agent_id  TEXT NOT NULL DEFAULT 'Qwen3-4B-Instruct-2507-GGUF',
            cloud_provider  TEXT NOT NULL DEFAULT 'gemini',
            cloud_model     TEXT NOT NULL DEFAULT 'gemini-2.5-flash',
            api_token       TEXT,
            updated_at      TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        INSERT OR IGNORE INTO ai_settings (id) VALUES (1);
        UPDATE ai_settings SET local_agent_id = 'Qwen3-4B-Instruct-2507-GGUF' WHERE local_agent_id = 'qwen2.5-3b-instruct';
        UPDATE ai_settings SET local_agent_id = 'Qwen3-8B-GGUF' WHERE local_agent_id = 'qwen2.5-7b-instruct';
        UPDATE ai_settings SET local_agent_id = 'Llama-3.2-3B-Instruct-GGUF' WHERE local_agent_id = 'llama-3.2-3b-instruct';
        UPDATE ai_settings SET local_agent_id = 'Phi-4-mini-instruct-GGUF' WHERE local_agent_id = 'phi-4-mini-instruct';
        UPDATE ai_settings SET local_agent_id = 'Gemma-3-4b-it-GGUF' WHERE local_agent_id = 'gemma-3-4b-it';
        UPDATE ai_settings SET local_agent_id = 'DeepSeek-Qwen3-8B-GGUF' WHERE local_agent_id = 'deepseek-r1-qwen-7b';

        CREATE TABLE IF NOT EXISTS chat_messages (
            id          INTEGER PRIMARY KEY,
            session_id  TEXT NOT NULL,
            role        TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'summary')),
            language    TEXT NOT NULL DEFAULT 'en',
            content     TEXT NOT NULL,
            engine_used TEXT,
            created_at  TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE INDEX IF NOT EXISTS idx_chat_session ON chat_messages(session_id, id);",
    )
    .map_err(|e| format!("Failed to initialize ai_settings table: {e}"))?;

    seed_initial_records(&conn)?;
    Ok(conn)
}

fn seed_initial_records(conn: &Connection) -> Result<(), String> {
    let contacts_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM contacts", [], |r| r.get(0))
        .map_err(|e| format!("Failed to count contacts: {e}"))?;

    let docs_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
        .map_err(|e| format!("Failed to count documents: {e}"))?;

    // Auto-mark existing populated DBs as setup_completed = 1 so existing users continue seamlessly.
    // Brand-new blank DBs (0 contacts & 0 documents) stay clean with setup_completed = 0 and no personal sample rows.
    if contacts_count > 0 || docs_count > 0 {
        conn.execute(
            "UPDATE company_profile SET setup_completed = 1 WHERE id = 1 AND setup_completed = 0",
            [],
        )
        .map_err(|e| format!("Failed to auto-mark setup_completed on existing DB: {e}"))?;
    }

    // Idempotently seed Malaysia TCC compliance checklist rows (generic, non-PII)
    let checklist_items = [
        (
            "SSM_ACTIVE",
            "SSM Business Registration Active & Renewed",
            None,
            "PENDING",
            "Verify business registration details in Company Profile",
        ),
        (
            "FORM_B_FILED",
            "LHDN Form B e-Filing (Business Income)",
            Some("2027-06-30"),
            "PENDING",
            "Annual submission via MyTax portal",
        ),
        (
            "CP500_PAID",
            "CP500 Bi-Monthly Installments (if applicable)",
            Some("2026-12-31"),
            "IN_PROGRESS",
            "Check notice in MyTax",
        ),
        (
            "RECEIPTS_7YR",
            "7-Year Receipt & Proof Attachment Archive",
            None,
            "IN_PROGRESS",
            "Store proofs inside Database/receipts/",
        ),
        (
            "MYINVOIS_READY",
            "LHDN MyInvois TIN & MSIC Profile Ready",
            None,
            "PENDING",
            "Update TIN and MSIC code in Company Setup",
        ),
    ];

    for (code, title, due_date, status, notes) in checklist_items {
        conn.execute(
            "INSERT OR IGNORE INTO tcc_compliance_records (tax_year, checklist_code, title, due_date, status, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![2026_i64, code, title, due_date, status, notes],
        )
        .map_err(|e| format!("Failed to seed TCC row {code}: {e}"))?;
    }

    Ok(())
}

/// Optional onboarding helper: seeds clean, non-PII demo sample records (1 customer, 1 Quotation,
/// 1 Invoice, and 3 line items) ONLY when the database currently has zero contacts and zero documents.
#[allow(dead_code)]
pub fn seed_demo_sample_data(conn: &Connection) -> Result<(), String> {
    let contacts_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM contacts", [], |r| r.get(0))
        .map_err(|e| format!("Failed to count contacts: {e}"))?;
    let docs_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
        .map_err(|e| format!("Failed to count documents: {e}"))?;

    if contacts_count > 0 || docs_count > 0 {
        return Ok(());
    }

    let doc_prefix: String = conn
        .query_row(
            "SELECT doc_prefix FROM company_profile WHERE id = 1",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "COMP".to_string());

    let qt_no = format!("QT-{doc_prefix}-0001");
    let inv_no = format!("INV-{doc_prefix}-0001");

    conn.execute(
        "INSERT INTO contacts (contact_type, name, organization_branch, phone, email, payment_terms_days, tags, notes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            "CUSTOMER",
            "Sample Client Sdn Bhd",
            "Kuala Lumpur Branch",
            "+60 3-5550 0199",
            "client@example.com",
            30,
            r#"["Demo","SME"]"#,
            "Demo sample customer created during onboarding"
        ],
    )
    .map_err(|e| format!("Failed to seed demo contact: {e}"))?;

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
            "Workstation Preventive Maintenance & SSD Upgrade (Demo)",
            45000_i64,
            0_i64,
            45000_i64,
            "Approved",
            format!("Quatation/{qt_no}_Quotation.xlsx"),
            Option::<String>::None,
            "Demo sample quotation"
        ],
    )
    .map_err(|e| format!("Failed to seed demo quotation: {e}"))?;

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
            "Workstation Preventive Maintenance & SSD Upgrade (Demo)",
            45000_i64,
            0_i64,
            45000_i64,
            "Unpaid",
            format!("Invoice/{inv_no}_Invoice.xlsx"),
            Option::<String>::None,
            "Demo sample invoice generated from quotation"
        ],
    )
    .map_err(|e| format!("Failed to seed demo invoice: {e}"))?;

    let inv_id = conn.last_insert_rowid();

    let demo_items = [
        (1_i64, 1.0_f64, "NVMe M.2 1TB Enterprise SSD", 28000_i64, 28000_i64),
        (2_i64, 1.0_f64, "Thermal Paste & Dust Cleaning Service", 9000_i64, 9000_i64),
        (3_i64, 1.0_f64, "OS Migration & Diagnostic Verification", 8000_i64, 8000_i64),
    ];

    for doc_id in [qt_id, inv_id] {
        for (order, qty, desc, unit_sen, amt_sen) in demo_items {
            conn.execute(
                "INSERT INTO document_items (document_id, line_order, is_checked, qty, description, unit_price_sen, amount_sen)
                 VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6)",
                params![doc_id, order, qty, desc, unit_sen, amt_sen],
            )
            .map_err(|e| format!("Failed to seed demo line item: {e}"))?;
        }
    }

    Ok(())
}

pub fn sequence_key_for_doc_type(doc_type: &str) -> Result<&'static str, String> {
    match doc_type {
        "QT" => Ok("QT"),
        "INV" => Ok("INV"),
        "LO" => Ok("LO"),
        "SO_ITEMIZED" | "SO_PACKAGE" | "SO" => Ok("SO"),
        _ => Err(format!("Unsupported doc_type: {doc_type}")),
    }
}

pub fn parse_doc_suffix(doc_no: &str) -> Option<i64> {
    doc_no.trim().rsplit('-').next().and_then(|s| s.parse::<i64>().ok())
}

#[derive(Serialize, Clone, Debug)]
pub struct DocNoAvailability {
    pub available: bool,
    pub is_backfill: bool,
    pub reason: String,
}

fn doc_no_exists(conn: &Connection, doc_no: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM documents WHERE LOWER(doc_no) = LOWER(?1)",
        params![doc_no.trim()],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
        > 0
}

fn qt_exists_with_suffix(conn: &Connection, suffix: i64) -> Option<String> {
    let (qt_prefix, zero_pad): (String, i64) = conn
        .query_row(
            "SELECT prefix, zero_pad FROM document_sequences WHERE doc_type = 'QT'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_else(|_| ("QT-COMP-".to_string(), 4));

    let qt_candidate = format!("{qt_prefix}{suffix:0width$}", width = zero_pad as usize);
    if let Ok(found) = conn.query_row(
        "SELECT doc_no FROM documents WHERE doc_type = 'QT' AND LOWER(doc_no) = LOWER(?1) LIMIT 1",
        params![qt_candidate],
        |r| r.get::<_, String>(0),
    ) {
        return Some(found);
    }

    // Also match any QT regardless of historical prefix if suffix matches
    let mut stmt = conn
        .prepare("SELECT doc_no FROM documents WHERE doc_type = 'QT'")
        .ok()?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0)).ok()?;
    for doc_no in rows.filter_map(Result::ok) {
        if parse_doc_suffix(&doc_no) == Some(suffix) {
            return Some(doc_no);
        }
    }
    None
}

pub fn next_available_doc_number(
    conn: &Connection,
    doc_type: &str,
    convert_from_doc_no: Option<&str>,
) -> Result<(String, i64), String> {
    let seq_key = sequence_key_for_doc_type(doc_type)?;
    let (prefix, last_number, zero_pad): (String, i64, i64) = conn
        .query_row(
            "SELECT prefix, last_number, zero_pad FROM document_sequences WHERE doc_type = ?1",
            params![seq_key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|e| format!("Failed to read sequence for {seq_key}: {e}"))?;

    // If converting from a Quotation, prefer pairing with that Quotation's numeric suffix
    if doc_type != "QT" {
        if let Some(src_no) = convert_from_doc_no {
            if let Some(n) = parse_doc_suffix(src_no) {
                let candidate = format!("{prefix}{n:0width$}", width = zero_pad as usize);
                if !doc_no_exists(conn, &candidate) {
                    return Ok((candidate, n));
                }
            }
        }
    }

    // Find max existing suffix for this sequence group
    let mut stmt = conn
        .prepare(
            "SELECT doc_no FROM documents WHERE doc_type = ?1 OR (?1 = 'SO' AND doc_type IN ('SO_ITEMIZED', 'SO_PACKAGE'))",
        )
        .map_err(|e| format!("Failed to scan documents for sequence: {e}"))?;
    let max_existing: i64 = stmt
        .query_map(params![seq_key], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter_map(|no| parse_doc_suffix(&no))
        .max()
        .unwrap_or(0);

    let mut candidate_num = last_number.max(max_existing) + 1;
    let is_quick_non_qt = convert_from_doc_no.is_none()
        && matches!(doc_type, "INV" | "SO_ITEMIZED" | "SO_PACKAGE");

    for _ in 0..10_000 {
        let candidate = format!("{prefix}{candidate_num:0width$}", width = zero_pad as usize);
        let taken = doc_no_exists(conn, &candidate);
        let reserved_by_qt = is_quick_non_qt && qt_exists_with_suffix(conn, candidate_num).is_some();
        if !taken && !reserved_by_qt {
            return Ok((candidate, candidate_num));
        }
        candidate_num += 1;
    }

    Err(format!("Unable to find available document number for {doc_type}"))
}

pub fn check_doc_no_availability_inner(
    conn: &Connection,
    doc_type: &str,
    doc_no: &str,
    source_doc_id: Option<i64>,
) -> Result<DocNoAvailability, String> {
    let trimmed = doc_no.trim();
    if trimmed.is_empty() {
        return Ok(DocNoAvailability {
            available: false,
            is_backfill: false,
            reason: "Document number cannot be empty.".to_string(),
        });
    }

    // 1. Strict duplicate check across ALL documents
    if doc_no_exists(conn, trimmed) {
        return Ok(DocNoAvailability {
            available: false,
            is_backfill: false,
            reason: format!("Document number '{trimmed}' already exists in SQLite."),
        });
    }

    let seq_key = sequence_key_for_doc_type(doc_type)?;
    let last_number: i64 = conn
        .query_row(
            "SELECT last_number FROM document_sequences WHERE doc_type = ?1",
            params![seq_key],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let parsed_suffix = parse_doc_suffix(trimmed);

    // 2. QT-Sync Protection: Quick Action INV/SO cannot steal a number paired with an existing Quotation
    if matches!(doc_type, "INV" | "SO_ITEMIZED" | "SO_PACKAGE") && source_doc_id.is_none() {
        if let Some(n) = parsed_suffix {
            if let Some(qt_no) = qt_exists_with_suffix(conn, n) {
                return Ok(DocNoAvailability {
                    available: false,
                    is_backfill: false,
                    reason: format!(
                        "Number {n:04} is paired with Quotation {qt_no}. Use the '→ INV' or '→ SO' Convert button on that Quotation instead."
                    ),
                });
            }
        }
    }

    // 3. Admin backfill detection (0000..last_number when unused)
    if let Some(n) = parsed_suffix {
        if n <= last_number {
            return Ok(DocNoAvailability {
                available: true,
                is_backfill: true,
                reason: "Unused earlier number — Admin backfill allowed (next auto-sequence unchanged).".to_string(),
            });
        }
    }

    Ok(DocNoAvailability {
        available: true,
        is_backfill: false,
        reason: "Available (sequential).".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_workspace(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ferrodesk_db_test_{}_{}",
            label,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn test_fresh_blank_database_has_embedded_schema_and_neutral_defaults() {
        let root = make_temp_workspace("fresh");
        let conn = init_database(&root).expect("Fresh database initialization failed");

        let table_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
                [],
                |r| r.get(0),
            )
            .expect("Failed to query table count");
        assert_eq!(
            table_count, 13,
            "Expected 13 tables in workspace.db (including ai_settings & chat_messages)"
        );

        let contacts_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM contacts", [], |r| r.get(0))
            .unwrap();
        let docs_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(contacts_count, 0, "Brand-new DB must have 0 seeded contacts");
        assert_eq!(docs_count, 0, "Brand-new DB must have 0 seeded documents");

        let (company_name, setup_completed, doc_prefix, logo_path, preferred_fw): (
            String,
            i64,
            String,
            Option<String>,
            Option<String>,
        ) = conn
            .query_row(
                "SELECT company_name, setup_completed, doc_prefix, logo_path, preferred_ai_framework FROM company_profile WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .expect("company_profile migration columns must exist");
        assert_eq!(company_name, "");
        assert_eq!(setup_completed, 0);
        assert_eq!(doc_prefix, "COMP");
        assert!(logo_path.is_none());
        assert_eq!(preferred_fw.as_deref(), Some("AUTO"));

        let tcc_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tcc_compliance_records WHERE tax_year = 2026",
                [],
                |r| r.get(0),
            )
            .expect("Failed to count TCC checklist");
        assert_eq!(tcc_count, 5, "Expected 5 TCC compliance checklist rows");

        let db_path = database_file_path(&root);
        assert!(db_path.is_file(), "Expected workspace.db to exist on disk");
        assert_eq!(
            db_path.file_name().and_then(|s| s.to_str()),
            Some("workspace.db")
        );

        drop(conn);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_legacy_admnz_db_autodetection_preserves_existing_data() {
        let root = make_temp_workspace("legacy_detect");
        let db_dir = root.join("Database");
        fs::create_dir_all(&db_dir).unwrap();
        let legacy_path = db_dir.join("admnz_ssm.db");

        // Create a pre-existing legacy SQLite DB at Database/admnz_ssm.db
        {
            let legacy_conn = Connection::open(&legacy_path).unwrap();
            legacy_conn
                .execute_batch(EMBEDDED_INITIAL_SCHEMA_SQL)
                .unwrap();
            legacy_conn
                .execute(
                    "INSERT INTO contacts (contact_type, name) VALUES ('CUSTOMER', 'Existing Client')",
                    [],
                )
                .unwrap();
        }

        // database_file_path must auto-detect Database/admnz_ssm.db
        let detected = database_file_path(&root);
        assert_eq!(
            detected.file_name().and_then(|s| s.to_str()),
            Some("admnz_ssm.db")
        );

        // init_database must migrate cleanly and auto-set setup_completed = 1
        let conn = init_database(&root).expect("Legacy DB init failed");
        let setup_completed: i64 = conn
            .query_row(
                "SELECT setup_completed FROM company_profile WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(setup_completed, 1);

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM contacts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        drop(conn);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_demo_seed_auto_setup_completed_and_qt_sync() {
        let root = make_temp_workspace("demo_sync");
        let conn = init_database(&root).expect("Database initialization failed");
        seed_demo_sample_data(&conn).expect("Demo seeding failed");
        // Calling a second time must be a safe no-op
        seed_demo_sample_data(&conn).expect("Idempotent demo seeding failed");

        // Advance sequence counter to 21 to verify admin backfill detection
        conn.execute(
            "UPDATE document_sequences SET last_number = 21 WHERE doc_type = 'QT'",
            [],
        )
        .unwrap();

        drop(conn);

        // Re-initializing a populated DB auto-marks setup_completed = 1
        let conn = init_database(&root).expect("Re-init failed");
        let setup_completed: i64 = conn
            .query_row(
                "SELECT setup_completed FROM company_profile WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(setup_completed, 1);

        // Duplicate QT-COMP-0001 rejected
        let dup = check_doc_no_availability_inner(&conn, "QT", "QT-COMP-0001", None).unwrap();
        assert!(!dup.available, "Duplicate QT-COMP-0001 must be blocked");

        // Admin backfill QT-COMP-0005 allowed & flagged as backfill (last_number is 21)
        let bf = check_doc_no_availability_inner(&conn, "QT", "QT-COMP-0005", None).unwrap();
        assert!(
            bf.available && bf.is_backfill,
            "Unused QT-COMP-0005 should be allowed as backfill"
        );

        // Quick Action SO-COMP-0001 rejected because suffix 0001 is paired with QT-COMP-0001
        let so_qt_sync =
            check_doc_no_availability_inner(&conn, "SO_ITEMIZED", "SO-COMP-0001", None).unwrap();
        assert!(
            !so_qt_sync.available,
            "Quick Action SO-COMP-0001 must be blocked due to QT sync"
        );
        assert!(so_qt_sync.reason.contains("QT-COMP-0001"));

        // Convert Action SO-COMP-0001 (with source_doc_id = Some) IS allowed!
        let so_convert =
            check_doc_no_availability_inner(&conn, "SO_ITEMIZED", "SO-COMP-0001", Some(1)).unwrap();
        assert!(
            so_convert.available,
            "Converted SO-COMP-0001 with source_doc_id must be allowed"
        );

        let (next_qt, num_qt) = next_available_doc_number(&conn, "QT", None).unwrap();
        assert!(num_qt >= 22, "Next QT should be >= 0022, got {next_qt}");

        let endpoint: String = conn
            .query_row("SELECT local_endpoint FROM ai_settings WHERE id = 1", [], |r| {
                r.get(0)
            })
            .expect("Expected ai_settings row 1");
        assert!(endpoint.contains("13305"));

        drop(conn);
        let _ = fs::remove_dir_all(&root);
    }
}
