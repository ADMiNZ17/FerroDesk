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

/// Idempotently upgrades the `documents` table CHECK constraint to allow `doc_type = 'CLM'`
/// so Expense Claims live-sync into Document Filing Records on both fresh and legacy databases.
fn run_documents_clm_migration(conn: &Connection) -> Result<(), String> {
    let table_sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'documents'",
            [],
            |r| r.get(0),
        )
        .ok();
    let Some(sql) = table_sql else {
        return Ok(());
    };
    if sql.contains("'CLM'") {
        return Ok(());
    }

    // In SQLite, PRAGMA foreign_keys MUST be toggled outside an active transaction.
    conn.execute_batch("PRAGMA foreign_keys = OFF;")
        .map_err(|e| format!("Failed to disable foreign_keys for documents CLM migration: {e}"))?;

    let rebuild_res = conn.execute_batch(
        "BEGIN IMMEDIATE;
         CREATE TABLE documents_clm_mig (
             id                      INTEGER PRIMARY KEY,
             doc_type                TEXT NOT NULL CHECK (doc_type IN ('QT', 'INV', 'LO', 'SO_ITEMIZED', 'SO_PACKAGE', 'CLM')),
             doc_no                  TEXT NOT NULL UNIQUE,
             contact_id              INTEGER REFERENCES contacts(id),
             source_doc_id           INTEGER REFERENCES documents(id),
             reference_no            TEXT,
             issue_date              TEXT NOT NULL,
             due_or_target_date      TEXT,
             project_summary         TEXT,
             subtotal_sen            INTEGER NOT NULL DEFAULT 0,
             discount_sen            INTEGER NOT NULL DEFAULT 0,
             total_sen               INTEGER NOT NULL DEFAULT 0,
             status                  TEXT NOT NULL DEFAULT 'Draft',
             paid_date               TEXT,
             xlsx_path               TEXT,
             pdf_path                TEXT,
             notes                   TEXT,
             created_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
             updated_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
         );
         INSERT INTO documents_clm_mig (
             id, doc_type, doc_no, contact_id, source_doc_id, reference_no,
             issue_date, due_or_target_date, project_summary, subtotal_sen,
             discount_sen, total_sen, status, paid_date, xlsx_path, pdf_path,
             notes, created_at, updated_at
         )
         SELECT
             id, doc_type, doc_no, contact_id, source_doc_id, reference_no,
             issue_date, due_or_target_date, project_summary, subtotal_sen,
             discount_sen, total_sen, status, paid_date, xlsx_path, pdf_path,
             notes, created_at, updated_at
         FROM documents;
         DROP TABLE documents;
         ALTER TABLE documents_clm_mig RENAME TO documents;
         CREATE INDEX IF NOT EXISTS idx_documents_type_status ON documents(doc_type, status);
         CREATE INDEX IF NOT EXISTS idx_documents_contact ON documents(contact_id);
         CREATE INDEX IF NOT EXISTS idx_documents_issue_date ON documents(issue_date);
         COMMIT;",
    );

    if let Err(err) = rebuild_res {
        let _ = conn.execute_batch("ROLLBACK;");
        let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
        return Err(format!("Failed to migrate documents table for CLM support: {err}"));
    }

    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(|e| format!("Failed to re-enable foreign_keys after documents CLM migration: {e}"))?;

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

    // Idempotent documents table upgrade to allow doc_type = 'CLM' (Expense Claims)
    run_documents_clm_migration(&conn)?;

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
        CREATE INDEX IF NOT EXISTS idx_chat_session ON chat_messages(session_id, id);

        CREATE TABLE IF NOT EXISTS app_sequences (
            seq_key     TEXT PRIMARY KEY,
            prefix      TEXT NOT NULL,
            last_number INTEGER NOT NULL DEFAULT 0,
            zero_pad    INTEGER NOT NULL DEFAULT 4
        );
        INSERT OR IGNORE INTO app_sequences (seq_key, prefix, last_number, zero_pad) VALUES
            ('CLM', 'CLM-COMP-', 0, 4),
            ('SKU', 'SKU-COMP-', 0, 4);

        CREATE TABLE IF NOT EXISTS expense_claims (
            id                      INTEGER PRIMARY KEY,
            claim_no                TEXT NOT NULL UNIQUE,
            claimant_name           TEXT NOT NULL,
            staff_id_or_position    TEXT,
            department              TEXT,
            claim_period            TEXT NOT NULL,
            submission_date         TEXT NOT NULL,
            payout_bank             TEXT,
            payout_account_no       TEXT,
            travel_sen              INTEGER NOT NULL DEFAULT 0,
            subsistence_lodging_sen INTEGER NOT NULL DEFAULT 0,
            entertainment_sen       INTEGER NOT NULL DEFAULT 0,
            misc_stock_sen          INTEGER NOT NULL DEFAULT 0,
            gross_total_sen         INTEGER NOT NULL DEFAULT 0,
            advance_deduction_sen   INTEGER NOT NULL DEFAULT 0,
            stated_net_sen          INTEGER NOT NULL DEFAULT 0,
            computed_net_sen        INTEGER NOT NULL DEFAULT 0,
            tally_status            TEXT NOT NULL DEFAULT 'VERIFIED_MATCH'
                                    CHECK (tally_status IN ('VERIFIED_MATCH', 'MISMATCH_FLAGGED', 'MANUAL_ENTRY')),
            tally_diff_sen          INTEGER NOT NULL DEFAULT 0,
            tally_notes             TEXT,
            status                  TEXT NOT NULL DEFAULT 'SUBMITTED'
                                    CHECK (status IN ('DRAFT', 'SUBMITTED', 'VERIFIED', 'APPROVED', 'PAID', 'REJECTED')),
            source_pdf_path         TEXT,
            source_file_hash        TEXT,
            xlsx_path               TEXT,
            cashflow_synced         INTEGER NOT NULL DEFAULT 0,
            approved_by             TEXT,
            approved_at             TEXT,
            notes                   TEXT,
            created_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE INDEX IF NOT EXISTS idx_expense_claims_status ON expense_claims(status, submission_date);

        CREATE TABLE IF NOT EXISTS expense_claim_items (
            id                      INTEGER PRIMARY KEY,
            claim_id                INTEGER NOT NULL REFERENCES expense_claims(id) ON DELETE CASCADE,
            line_order              INTEGER NOT NULL,
            category                TEXT NOT NULL CHECK (category IN ('TRAVEL', 'SUBSISTENCE_LODGING', 'ENTERTAINMENT', 'MISC_STOCK')),
            item_date               TEXT,
            vendor_or_route         TEXT,
            purpose                 TEXT NOT NULL,
            distance_km             REAL,
            trip_multiplier         INTEGER DEFAULT 1,
            rate_sen_per_km         INTEGER DEFAULT 60,
            toll_sen                INTEGER NOT NULL DEFAULT 0,
            parking_sen             INTEGER NOT NULL DEFAULT 0,
            allowance_sen           INTEGER NOT NULL DEFAULT 0,
            receipt_no              TEXT,
            inventory_item_id       INTEGER,
            restock_qty             REAL DEFAULT 0,
            amount_sen              INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_expense_claim_items_claim ON expense_claim_items(claim_id, line_order);

        CREATE TABLE IF NOT EXISTS inventory_items (
            id                      INTEGER PRIMARY KEY,
            sku                     TEXT NOT NULL UNIQUE,
            name                    TEXT NOT NULL,
            category                TEXT NOT NULL DEFAULT 'Component',
            unit                    TEXT NOT NULL DEFAULT 'pcs',
            quantity                REAL NOT NULL DEFAULT 0,
            min_stock_qty           REAL NOT NULL DEFAULT 0,
            cost_price_sen          INTEGER NOT NULL DEFAULT 0,
            sell_price_sen          INTEGER NOT NULL DEFAULT 0,
            image_path              TEXT,
            in_stock_date           TEXT NOT NULL,
            bin_location            TEXT,
            supplier_contact_id     INTEGER REFERENCES contacts(id),
            is_batch_tracked        INTEGER NOT NULL DEFAULT 0,
            batch_number            TEXT,
            is_perishable           INTEGER NOT NULL DEFAULT 0,
            manufacture_date        TEXT,
            expired_date            TEXT,
            is_serialized           INTEGER NOT NULL DEFAULT 0,
            notes                   TEXT,
            is_active               INTEGER NOT NULL DEFAULT 1,
            created_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE INDEX IF NOT EXISTS idx_inventory_sku_cat ON inventory_items(is_active, category, name);

        CREATE TABLE IF NOT EXISTS inventory_serials (
            id                      INTEGER PRIMARY KEY,
            item_id                 INTEGER NOT NULL REFERENCES inventory_items(id) ON DELETE CASCADE,
            serial_no               TEXT NOT NULL,
            batch_number            TEXT,
            status                  TEXT NOT NULL DEFAULT 'IN_STOCK'
                                    CHECK (status IN ('IN_STOCK', 'RESERVED', 'SOLD', 'USED_IN_SERVICE', 'DEFECTIVE')),
            linked_document_id      INTEGER REFERENCES documents(id),
            in_stock_date           TEXT NOT NULL,
            out_date                TEXT,
            notes                   TEXT,
            UNIQUE(item_id, serial_no)
        );
        CREATE INDEX IF NOT EXISTS idx_inventory_serials_item ON inventory_serials(item_id, status);

        CREATE TABLE IF NOT EXISTS inventory_movements (
            id                      INTEGER PRIMARY KEY,
            item_id                 INTEGER NOT NULL REFERENCES inventory_items(id) ON DELETE CASCADE,
            movement_type           TEXT NOT NULL
                                    CHECK (movement_type IN ('STOCK_IN', 'SALE_OUT', 'SERVICE_USE', 'LO_RESTOCK', 'CLAIM_RESTOCK', 'ADJUSTMENT', 'EXPIRED_WRITEOFF')),
            qty_delta               REAL NOT NULL,
            balance_after           REAL NOT NULL,
            unit_cost_sen           INTEGER NOT NULL DEFAULT 0,
            serial_nos_json         TEXT,
            reference_label         TEXT,
            document_id             INTEGER REFERENCES documents(id),
            claim_id                INTEGER REFERENCES expense_claims(id),
            notes                   TEXT,
            created_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE INDEX IF NOT EXISTS idx_inventory_movements_item ON inventory_movements(item_id, id DESC);",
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
        // Expense Claims keep their counter in `app_sequences` (seq_key = 'CLM') and their
        // numbers in `expense_claims.claim_no` — see `next_available_doc_number`.
        "CLM" => Ok("CLM"),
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

/// Read-only preview of the next Expense Claim number (`app_sequences.seq_key = 'CLM'` +
/// `expense_claims.claim_no`). Does not advance the counter.
fn next_available_claim_number(conn: &Connection) -> Result<(String, i64), String> {
    let (prefix, last_number, zero_pad): (String, i64, i64) = conn
        .query_row(
            "SELECT prefix, last_number, zero_pad FROM app_sequences WHERE seq_key = 'CLM'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap_or_else(|_| ("CLM-COMP-".to_string(), 0, 4));
    let mut stmt = conn
        .prepare("SELECT claim_no FROM expense_claims")
        .map_err(|e| format!("Failed to scan expense_claims for sequence: {e}"))?;
    let max_existing: i64 = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter_map(|no| parse_doc_suffix(&no))
        .max()
        .unwrap_or(0);
    let mut candidate_num = last_number.max(max_existing) + 1;
    for _ in 0..10_000 {
        let candidate = format!("{prefix}{candidate_num:0width$}", width = zero_pad.max(1) as usize);
        let taken: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM expense_claims WHERE LOWER(claim_no) = LOWER(?1)",
                params![candidate],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if taken == 0 {
            return Ok((candidate, candidate_num));
        }
        candidate_num += 1;
    }
    Err("Unable to find available document number for CLM".to_string())
}

pub fn next_available_doc_number(
    conn: &Connection,
    doc_type: &str,
    convert_from_doc_no: Option<&str>,
) -> Result<(String, i64), String> {
    let seq_key = sequence_key_for_doc_type(doc_type)?;
    if seq_key == "CLM" {
        return next_available_claim_number(conn);
    }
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

    // 1. Strict duplicate check across ALL documents (and Expense Claims for CLM)
    let claim_dup = doc_type == "CLM"
        && conn
            .query_row(
                "SELECT COUNT(*) FROM expense_claims WHERE LOWER(claim_no) = LOWER(?1)",
                params![trimmed],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
            > 0;
    if doc_no_exists(conn, trimmed) || claim_dup {
        return Ok(DocNoAvailability {
            available: false,
            is_backfill: false,
            reason: format!("Document number '{trimmed}' already exists in SQLite."),
        });
    }

    let seq_key = sequence_key_for_doc_type(doc_type)?;
    let last_number: i64 = conn
        .query_row(
            if seq_key == "CLM" {
                "SELECT last_number FROM app_sequences WHERE seq_key = ?1"
            } else {
                "SELECT last_number FROM document_sequences WHERE doc_type = ?1"
            },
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
            table_count, 19,
            "Expected 19 tables in workspace.db (including ai_settings, chat_messages, claims & warehouse inventory)"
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

    #[test]
    fn test_clm_doc_type_sequence_and_availability() {
        let root = make_temp_workspace("clm_seq");
        let conn = init_database(&root).expect("Database initialization failed");

        assert_eq!(sequence_key_for_doc_type("CLM").unwrap(), "CLM");
        let (next_clm, num_clm) = next_available_doc_number(&conn, "CLM", None).unwrap();
        assert_eq!(next_clm, "CLM-COMP-0001");
        assert_eq!(num_clm, 1);

        let avail = check_doc_no_availability_inner(&conn, "CLM", "CLM-COMP-0001", None).unwrap();
        assert!(avail.available);

        // Insert CLM-COMP-0001 into expense_claims -> duplicate must be blocked and next advances to 0002
        conn.execute(
            "INSERT INTO expense_claims (claim_no, claimant_name, claim_period, submission_date)
             VALUES ('CLM-COMP-0001', 'Alex Tan', '2026-12', '2026-12-30')",
            [],
        )
        .unwrap();

        let dup = check_doc_no_availability_inner(&conn, "CLM", "CLM-COMP-0001", None).unwrap();
        assert!(!dup.available, "Existing CLM-COMP-0001 must not be available");

        let (next_clm2, num_clm2) = next_available_doc_number(&conn, "CLM", None).unwrap();
        assert_eq!(next_clm2, "CLM-COMP-0002");
        assert_eq!(num_clm2, 2);

        drop(conn);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_documents_clm_migration_preserves_existing_rows_and_allows_clm() {
        let root = make_temp_workspace("clm_mig");
        let db_dir = root.join("Database");
        fs::create_dir_all(&db_dir).unwrap();
        let db_path = db_dir.join("workspace.db");

        // Create a legacy DB using the original schema (without 'CLM' in documents CHECK)
        {
            let legacy = Connection::open(&db_path).unwrap();
            legacy.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            legacy.execute_batch(EMBEDDED_INITIAL_SCHEMA_SQL).unwrap();
            seed_demo_sample_data(&legacy).unwrap();
            // Confirm legacy schema blocks CLM before migration
            let blocked = legacy.execute(
                "INSERT INTO documents (doc_type, doc_no, issue_date, status) VALUES ('CLM', 'CLM-COMP-0001', '2026-12-30', 'Submitted')",
                [],
            );
            assert!(blocked.is_err(), "Legacy CHECK constraint should reject CLM");
        }

        // Now run init_database -> must migrate cleanly preserving QT/INV + document_items
        let conn = init_database(&root).expect("Migration via init_database failed");
        let fk_errors: i64 = conn
            .prepare("PRAGMA foreign_key_check")
            .unwrap()
            .query_map([], |_| Ok(1i64))
            .unwrap()
            .count() as i64;
        assert_eq!(fk_errors, 0, "Foreign key check must pass with zero violations");

        let existing_docs: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(existing_docs, 2, "Existing QT and INV rows must be preserved");

        let existing_items: i64 = conn
            .query_row("SELECT COUNT(*) FROM document_items", [], |r| r.get(0))
            .unwrap();
        assert!(existing_items >= 3, "Existing document_items must be preserved");

        // Now inserting doc_type = 'CLM' must succeed
        conn.execute(
            "INSERT INTO documents (doc_type, doc_no, issue_date, total_sen, status, xlsx_path)
             VALUES ('CLM', 'CLM-COMP-0001', '2026-12-30', 12550, 'Submitted', 'Claims/CLM-COMP-0001_Claim.xlsx')",
            [],
        )
        .expect("Migrated documents table must allow doc_type = 'CLM'");

        drop(conn);
        let _ = fs::remove_dir_all(&root);
    }
}
