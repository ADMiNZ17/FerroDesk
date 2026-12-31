-- ============================================================================
-- FerroDesk — Business Automation Suite Database Schema
-- Migration: 001_initial_schema.sql
-- Compatibility: SQLite 3 (Local Default) & PostgreSQL 15+ (Cloud/Server Port)
-- ORM Target: Rust rusqlite / SQLx (Standard ANSI-compatible types & constraints)
-- ============================================================================

-- 1. COMPANY PROFILE (Syncs with 'Company Setup' tab in all 5 Excel templates)
CREATE TABLE IF NOT EXISTS company_profile (
    id                      INTEGER PRIMARY KEY,
    company_name            TEXT NOT NULL DEFAULT '',
    ssm_reg_no              TEXT NOT NULL DEFAULT '',
    lhdn_tin                TEXT,                       -- Malaysia LHDN Tax Identification No. (MyInvois)
    msic_code               TEXT DEFAULT '',            -- Malaysia Standard Industrial Classification (MSIC)
    sst_registered          INTEGER NOT NULL DEFAULT 0, -- 0 = Exempt/Not Registered, 1 = Registered
    sst_reg_no              TEXT,
    address_line1           TEXT NOT NULL DEFAULT '',
    address_line2           TEXT NOT NULL DEFAULT '',
    address_line3           TEXT NOT NULL DEFAULT '',
    correspondence_address  TEXT DEFAULT '',
    phone                   TEXT NOT NULL DEFAULT '',
    email                   TEXT NOT NULL DEFAULT '',
    signatory_name          TEXT NOT NULL DEFAULT '',
    signatory_title         TEXT NOT NULL DEFAULT '',
    signatory_contact       TEXT NOT NULL DEFAULT '',
    bank_name               TEXT NOT NULL DEFAULT '',
    bank_account_no         TEXT NOT NULL DEFAULT '',
    bank_account_name       TEXT NOT NULL DEFAULT '',
    default_qt_days         INTEGER NOT NULL DEFAULT 30,
    default_inv_days        INTEGER NOT NULL DEFAULT 30,
    default_lo_days         INTEGER NOT NULL DEFAULT 14,
    default_so_days         INTEGER NOT NULL DEFAULT 7,
    setup_completed         INTEGER NOT NULL DEFAULT 0,
    doc_prefix              TEXT NOT NULL DEFAULT 'COMP',
    logo_path               TEXT,
    preferred_ai_framework  TEXT DEFAULT 'AUTO',
    updated_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- 2. CUSTOMERS & SUPPLIERS DIRECTORY
CREATE TABLE IF NOT EXISTS contacts (
    id                      INTEGER PRIMARY KEY,
    contact_type            TEXT NOT NULL CHECK (contact_type IN ('CUSTOMER', 'SUPPLIER', 'BOTH')),
    name                    TEXT NOT NULL,              -- Maps to A10 on documents
    organization_branch     TEXT,                       -- Maps to A11 (e.g., Headquarters / Regional Branch)
    phone                   TEXT,                       -- Maps to A12
    email                   TEXT,
    billing_address         TEXT,
    ssm_or_ic_no            TEXT,                       -- For LHDN MyInvois Buyer BRN / NRIC
    lhdn_tin                TEXT,                       -- Buyer/Supplier TIN
    payment_terms_days      INTEGER DEFAULT 30,
    tags                    TEXT,                       -- JSON array e.g. ["Enterprise","Repeat"]
    notes                   TEXT,
    is_active               INTEGER NOT NULL DEFAULT 1,
    created_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_contacts_type_name ON contacts(contact_type, name);

-- 3. DOCUMENT SEQUENCE COUNTERS (Guarantees gap-free QT/INV/LO/SO numbering)
CREATE TABLE IF NOT EXISTS document_sequences (
    doc_type                TEXT PRIMARY KEY CHECK (doc_type IN ('QT', 'INV', 'LO', 'SO')),
    prefix                  TEXT NOT NULL,              -- e.g., 'QT-COMP-'
    last_number             INTEGER NOT NULL DEFAULT 0,
    zero_pad                INTEGER NOT NULL DEFAULT 4
);

-- 4. BUSINESS FILING DOCUMENTS (Quotation, Invoice, Local Order, Service Order Itemized & Package)
CREATE TABLE IF NOT EXISTS documents (
    id                      INTEGER PRIMARY KEY,
    doc_type                TEXT NOT NULL CHECK (doc_type IN ('QT', 'INV', 'LO', 'SO_ITEMIZED', 'SO_PACKAGE')),
    doc_no                  TEXT NOT NULL UNIQUE,       -- e.g., 'INV-COMP-0001'
    contact_id              INTEGER REFERENCES contacts(id),
    source_doc_id           INTEGER REFERENCES documents(id), -- Links INV/SO back to QT
    reference_no            TEXT,                       -- Maps to E12 (Quotation Ref. / Quote Ref.)
    issue_date              TEXT NOT NULL,              -- ISO YYYY-MM-DD (E10)
    due_or_target_date      TEXT,                       -- ISO YYYY-MM-DD (E11)
    project_summary         TEXT,                       -- Maps to Log Tab E8
    subtotal_sen            INTEGER NOT NULL DEFAULT 0, -- Stored in sen (RM * 100) for exact financial math
    discount_sen            INTEGER NOT NULL DEFAULT 0,
    total_sen               INTEGER NOT NULL DEFAULT 0,
    status                  TEXT NOT NULL DEFAULT 'Draft',
    paid_date               TEXT,                       -- ISO YYYY-MM-DD when Invoice settled
    xlsx_path               TEXT,                       -- Relative path e.g. 'Invoice/INV-COMP-0001_Invoice.xlsx'
    pdf_path                TEXT,                       -- Relative path e.g. 'Invoice/INV-COMP-0001_Invoice.pdf'
    notes                   TEXT,
    created_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_documents_type_status ON documents(doc_type, status);
CREATE INDEX IF NOT EXISTS idx_documents_contact ON documents(contact_id);
CREATE INDEX IF NOT EXISTS idx_documents_issue_date ON documents(issue_date);

-- 5. DOCUMENT LINE ITEMS & SERVICE ORDER CHECKLIST TASKS
CREATE TABLE IF NOT EXISTS document_items (
    id                      INTEGER PRIMARY KEY,
    document_id             INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    line_order              INTEGER NOT NULL,           -- 1..12 (maps to rows 15..26)
    is_checked              INTEGER NOT NULL DEFAULT 0, -- Used by SO_ITEMIZED & SO_PACKAGE (0=unchecked, 1=checked)
    qty                     REAL DEFAULT 1,             -- Used by QT, INV, LO
    description             TEXT NOT NULL,              -- Maps to C15..C26
    unit_price_sen          INTEGER NOT NULL DEFAULT 0, -- Used by QT, INV, LO, SO_ITEMIZED
    amount_sen              INTEGER NOT NULL DEFAULT 0  -- Line total in sen
);

CREATE INDEX IF NOT EXISTS idx_doc_items_doc_id ON document_items(document_id, line_order);

-- 6. MALAYSIA LHDN TAX & CASHFLOW CATEGORIES (Pre-seeded for Form B & TCC)
CREATE TABLE IF NOT EXISTS tax_categories (
    code                    TEXT PRIMARY KEY,           -- e.g., 'INC_SERVICE', 'EXP_COGS', 'EXP_DRAWINGS'
    name                    TEXT NOT NULL,
    flow_type               TEXT NOT NULL CHECK (flow_type IN ('INFLOW', 'OUTFLOW')),
    is_tax_allowable        INTEGER NOT NULL DEFAULT 1, -- 1 = Allowable under LHDN Sec. 33, 0 = Non-allowable
    form_b_section          TEXT NOT NULL,              -- e.g., 'Gross Business Income', 'Cost of Goods Sold', 'Allowable Expenses'
    description             TEXT
);

-- 7. AUTOMATIC CASHFLOW LEDGER (Powers LHDN Form B, P&L, and TCC Readiness)
CREATE TABLE IF NOT EXISTS cashflow_entries (
    id                      INTEGER PRIMARY KEY,
    entry_date              TEXT NOT NULL,              -- ISO YYYY-MM-DD
    tax_year                INTEGER NOT NULL,           -- e.g., 2026
    flow_type               TEXT NOT NULL CHECK (flow_type IN ('INFLOW', 'OUTFLOW')),
    tax_category_code       TEXT NOT NULL REFERENCES tax_categories(code),
    document_id             INTEGER REFERENCES documents(id), -- Auto-linked when INV Paid or LO Completed
    contact_id              INTEGER REFERENCES contacts(id),
    asset_id                INTEGER REFERENCES fixed_assets(id),
    description             TEXT NOT NULL,
    amount_sen              INTEGER NOT NULL CHECK (amount_sen >= 0),
    payment_method          TEXT NOT NULL DEFAULT 'BANK_TRANSFER'
                            CHECK (payment_method IN ('BANK_TRANSFER', 'DUITNOW_QR', 'CASH', 'CHEQUE', 'CARD', 'FPX')),
    bank_reference          TEXT,
    receipt_path            TEXT,                       -- Path under Database/receipts/ (7-year LHDN retention)
    ai_categorized          INTEGER NOT NULL DEFAULT 0, -- 1 if suggested by local/cloud AI
    ai_confidence           REAL,                       -- 0.0 to 1.0
    is_reconciled           INTEGER NOT NULL DEFAULT 0,
    notes                   TEXT,
    created_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_cashflow_year_type ON cashflow_entries(tax_year, flow_type);
CREATE INDEX IF NOT EXISTS idx_cashflow_date ON cashflow_entries(entry_date);

-- 8. FIXED ASSET PURCHASE & DISPOSAL REGISTER (Malaysia Schedule 3 Capital Allowance)
CREATE TABLE IF NOT EXISTS fixed_assets (
    id                      INTEGER PRIMARY KEY,
    asset_code              TEXT NOT NULL UNIQUE,       -- e.g., 'AST-COMP-0001'
    asset_name              TEXT NOT NULL,
    asset_class             TEXT NOT NULL CHECK (asset_class IN (
                                'ICT_COMPUTER',         -- IA 20%, AA 40% (LHDN Schedule 3)
                                'OFFICE_EQUIPMENT',     -- IA 20%, AA 10%
                                'GENERAL_PLANT',        -- IA 20%, AA 14%
                                'MOTOR_VEHICLE',        -- IA 20%, AA 20%
                                'SMALL_VALUE_ASSET'     -- 100% claimable (<= RM 2,000 per item, cap RM 20,000/yr)
                            )),
    purchase_date           TEXT NOT NULL,              -- ISO YYYY-MM-DD
    purchase_cost_sen       INTEGER NOT NULL,
    supplier_id             INTEGER REFERENCES contacts(id),
    lo_document_id          INTEGER REFERENCES documents(id),
    serial_no               TEXT,
    location                TEXT,
    initial_allowance_pct   REAL NOT NULL DEFAULT 20.0,
    annual_allowance_pct    REAL NOT NULL DEFAULT 40.0,
    accumulated_ca_sen      INTEGER NOT NULL DEFAULT 0, -- Total Capital Allowance claimed to date
    residual_exp_sen        INTEGER NOT NULL DEFAULT 0, -- Residual Expenditure (Tax Written Down Value)
    status                  TEXT NOT NULL DEFAULT 'ACTIVE' CHECK (status IN ('ACTIVE', 'DISPOSED', 'WRITTEN_OFF')),
    disposal_date           TEXT,
    disposal_proceeds_sen   INTEGER,
    disposal_reason         TEXT,
    balancing_adj_sen       INTEGER,                    -- Positive = Balancing Charge, Negative = Balancing Allowance
    receipt_path            TEXT,
    notes                   TEXT,
    created_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- 9. MALAYSIA TCC (TAX COMPLIANCE CERTIFICATE) ANNUAL CHECKLIST
CREATE TABLE IF NOT EXISTS tcc_compliance_records (
    id                      INTEGER PRIMARY KEY,
    tax_year                INTEGER NOT NULL,
    checklist_code          TEXT NOT NULL,              -- e.g., 'FORM_B_FILED', 'CP500_PAID', 'SSM_ACTIVE', 'RECEIPTS_7YR'
    title                   TEXT NOT NULL,
    due_date                TEXT,                       -- e.g., '2027-06-30' for Form B
    status                  TEXT NOT NULL DEFAULT 'PENDING' CHECK (status IN ('PENDING', 'IN_PROGRESS', 'COMPLIANT', 'OVERDUE')),
    evidence_path           TEXT,                       -- LHDN e-Filing ack / TCC PDF
    notes                   TEXT,
    updated_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(tax_year, checklist_code)
);

-- 10. AI INSIGHTS CACHE & BACKGROUND JOB LOG
CREATE TABLE IF NOT EXISTS ai_insights (
    id                      INTEGER PRIMARY KEY,
    insight_type            TEXT NOT NULL,              -- 'CASHFLOW_FORECAST', 'EXPENSE_ANOMALY', 'TCC_RISK', 'CUSTOMER_CHURN', 'EXEC_SUMMARY'
    engine_used             TEXT NOT NULL,              -- 'LEMONADE_AMD', 'CUDA_NVIDIA', 'OPENVINO_INTEL', 'CLOUD_ONLY'
    model_name              TEXT NOT NULL,
    period_label            TEXT,                       -- e.g., '2026-Q4'
    payload_json            TEXT NOT NULL,              -- Structured metrics + recommendations
    created_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS background_jobs (
    id                      INTEGER PRIMARY KEY,
    job_type                TEXT NOT NULL,              -- 'EXCEL_GEN', 'PDF_EXPORT', 'AI_ANALYSIS', 'DB_BACKUP', 'TCC_EXPORT'
    status                  TEXT NOT NULL CHECK (status IN ('QUEUED', 'RUNNING', 'SUCCEEDED', 'FAILED')),
    progress_pct            INTEGER NOT NULL DEFAULT 0,
    accelerator             TEXT DEFAULT 'CPU',         -- 'CPU', 'NPU', 'GPU', 'CLOUD_API'
    message                 TEXT,
    started_at              TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    finished_at             TEXT
);

-- ============================================================================
-- INITIAL NEUTRAL SEED DATA (Blank Company Profile, Sequences & LHDN Categories)
-- ============================================================================
INSERT OR IGNORE INTO company_profile (id) VALUES (1);

INSERT OR IGNORE INTO document_sequences (doc_type, prefix, last_number, zero_pad) VALUES
    ('QT',  'QT-COMP-',  0, 4),
    ('INV', 'INV-COMP-', 0, 4),
    ('LO',  'LO-COMP-',  0, 4),
    ('SO',  'SO-COMP-',  0, 4);

INSERT OR IGNORE INTO tax_categories (code, name, flow_type, is_tax_allowable, form_b_section, description) VALUES
    ('INC_HARDWARE',   'Hardware & Components Sales',     'INFLOW',  1, 'Gross Business Income',  'Hardware, parts, and product sales'),
    ('INC_SERVICE',    'Professional & Service Fees',     'INFLOW',  1, 'Gross Business Income',  'Diagnostics, installation, maintenance, consulting, software services'),
    ('INC_OTHER',      'Other Business Income',           'INFLOW',  1, 'Other Business Income',  'Grants, rebates, miscellaneous business revenue'),
    ('EXP_COGS',       'Direct Parts & Inventory (COGS)', 'OUTFLOW', 1, 'Cost of Goods Sold',     'Components and inventory purchased for client orders'),
    ('EXP_SUBCON',     'Subcontractor / Outsourced Labor','OUTFLOW', 1, 'Allowable Expenses',     'External technical or specialist labor directly tied to jobs'),
    ('EXP_RENT_UTIL',  'Premises, Internet & Utilities',  'OUTFLOW', 1, 'Allowable Expenses',     'Office rent, electricity, water, internet, business phone'),
    ('EXP_SOFTWARE',   'Software, Cloud & AI APIs',       'OUTFLOW', 1, 'Allowable Expenses',     'Business software subscriptions, hosting, API usage'),
    ('EXP_TRANSPORT',  'Business Travel & Delivery',      'OUTFLOW', 1, 'Allowable Expenses',     'Fuel, toll, courier/postage for business operations'),
    ('EXP_MARKETING',  'Marketing & Advertising',         'OUTFLOW', 1, 'Allowable Expenses',     'Ads, website domain, promotional materials'),
    ('EXP_PROF_FEE',   'SSM, Accounting & Legal Fees',    'OUTFLOW', 1, 'Allowable Expenses',     'SSM renewal, tax agent, audit, secretarial fees'),
    ('EXP_ASSET_CAPEX','Fixed Asset Purchase (CapEx)',    'OUTFLOW', 0, 'Capital Allowance (Sch. 3)', 'Capitalized in fixed_assets; claimed via IA/AA instead of direct expense'),
    ('EXP_DRAWINGS',   'Owner Drawings (Non-Allowable)',  'OUTFLOW', 0, 'Non-Allowable Expenses', 'Personal withdrawals by business owner (excluded from tax deduction)'),
    ('EXP_PENALTY',    'Fines & Penalties (Non-Allowable)','OUTFLOW',0, 'Non-Allowable Expenses', 'LHDN/SSM/traffic penalties (strictly non-allowable under Sec. 39)');

-- 11. EXTENDED SEQUENCES (Claims & Warehouse SKUs — keeps document_sequences CHECK intact)
CREATE TABLE IF NOT EXISTS app_sequences (
    seq_key                 TEXT PRIMARY KEY,
    prefix                  TEXT NOT NULL,
    last_number             INTEGER NOT NULL DEFAULT 0,
    zero_pad                INTEGER NOT NULL DEFAULT 4
);

INSERT OR IGNORE INTO app_sequences (seq_key, prefix, last_number, zero_pad) VALUES
    ('CLM', 'CLM-COMP-', 0, 4),
    ('SKU', 'SKU-COMP-', 0, 4);

-- 12. EXPENSE CLAIMS & AUTO claim_form.pdf TALLY VERIFICATION
CREATE TABLE IF NOT EXISTS expense_claims (
    id                      INTEGER PRIMARY KEY,
    claim_no                TEXT NOT NULL UNIQUE,       -- e.g., 'CLM-COMP-0001'
    claimant_name           TEXT NOT NULL,
    staff_id_or_position    TEXT,
    department              TEXT,
    claim_period            TEXT NOT NULL,              -- e.g., '2026-12' or 'December 2026'
    submission_date         TEXT NOT NULL,              -- ISO YYYY-MM-DD
    payout_bank             TEXT,
    payout_account_no       TEXT,
    travel_sen              INTEGER NOT NULL DEFAULT 0,
    subsistence_lodging_sen INTEGER NOT NULL DEFAULT 0,
    entertainment_sen       INTEGER NOT NULL DEFAULT 0,
    misc_stock_sen          INTEGER NOT NULL DEFAULT 0,
    gross_total_sen         INTEGER NOT NULL DEFAULT 0,
    advance_deduction_sen   INTEGER NOT NULL DEFAULT 0,
    stated_net_sen          INTEGER NOT NULL DEFAULT 0, -- What the submitted PDF/form claimed
    computed_net_sen        INTEGER NOT NULL DEFAULT 0, -- Deterministic Rust sen recalculation
    tally_status            TEXT NOT NULL DEFAULT 'VERIFIED_MATCH'
                            CHECK (tally_status IN ('VERIFIED_MATCH', 'MISMATCH_FLAGGED', 'MANUAL_ENTRY')),
    tally_diff_sen          INTEGER NOT NULL DEFAULT 0, -- stated_net_sen - computed_net_sen
    tally_notes             TEXT,
    status                  TEXT NOT NULL DEFAULT 'SUBMITTED'
                            CHECK (status IN ('DRAFT', 'SUBMITTED', 'VERIFIED', 'APPROVED', 'PAID', 'REJECTED')),
    source_pdf_path         TEXT,                       -- Archived path under Database/claims_archive/
    source_file_hash        TEXT,                       -- SHA-256 / signature to prevent duplicate imports
    xlsx_path               TEXT,                       -- Optional paired Claims/CLM-...xlsx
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
    trip_multiplier         INTEGER DEFAULT 1,          -- 1 = 1-Way, 2 = 2-Way
    rate_sen_per_km         INTEGER DEFAULT 60,         -- Default RM 0.60/km
    toll_sen                INTEGER NOT NULL DEFAULT 0,
    parking_sen             INTEGER NOT NULL DEFAULT 0,
    allowance_sen           INTEGER NOT NULL DEFAULT 0,
    receipt_no              TEXT,
    inventory_item_id       INTEGER,                    -- Optional link to restock Warehouse item
    restock_qty             REAL DEFAULT 0,
    amount_sen              INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_expense_claim_items_claim ON expense_claim_items(claim_id, line_order);

-- 13. WAREHOUSE / STOCK INVENTORY (Batch, Perishable Mfg/Exp & Serialized S/N Tracking)
CREATE TABLE IF NOT EXISTS inventory_items (
    id                      INTEGER PRIMARY KEY,
    sku                     TEXT NOT NULL UNIQUE,       -- e.g., 'SKU-COMP-0001'
    name                    TEXT NOT NULL,
    category                TEXT NOT NULL DEFAULT 'Component',
    unit                    TEXT NOT NULL DEFAULT 'pcs',
    quantity                REAL NOT NULL DEFAULT 0,
    min_stock_qty           REAL NOT NULL DEFAULT 0,
    cost_price_sen          INTEGER NOT NULL DEFAULT 0,
    sell_price_sen          INTEGER NOT NULL DEFAULT 0,
    image_path              TEXT,                       -- Stored under Database/inventory_images/
    in_stock_date           TEXT NOT NULL,              -- ISO YYYY-MM-DD
    bin_location            TEXT,
    supplier_contact_id     INTEGER REFERENCES contacts(id),
    is_batch_tracked        INTEGER NOT NULL DEFAULT 0, -- Flag: Batch = true
    batch_number            TEXT,
    is_perishable           INTEGER NOT NULL DEFAULT 0, -- Flag: perishable = true
    manufacture_date        TEXT,                       -- Active when is_perishable = 1
    expired_date            TEXT,                       -- Active when is_perishable = 1
    is_serialized           INTEGER NOT NULL DEFAULT 0, -- Flag: serialized_item = true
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

CREATE INDEX IF NOT EXISTS idx_inventory_movements_item ON inventory_movements(item_id, id DESC);
