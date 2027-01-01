use crate::ai::{
    delete_lemonade_model_cli, list_lemonade_catalog, load_ai_settings,
    probe_lemonade_server as run_lemonade_probe, pull_lemonade_model_cli,
    save_ai_settings as store_ai_settings, AiSettingsView, LemonadeModelProgressEvent,
    LemonadeModelStatus, LemonadeProbeResult, SaveAiSettingsInput,
};
use crate::ai_backends::{
    compiled_frameworks, probe_ai_framework as run_ai_framework_probe, FrameworkProbeResult,
};
use crate::chatbot::{
    archive_chat_session, build_filtered_system_prompt, build_rule_based_context, call_llm,
    clear_chat_session, format_compact_sqlite_fact_sheet, list_chat_archives, load_chat_history,
    prepare_chat_prompt, redact_sensitive_text, strip_npu_thought_block, ChatArchiveInfo,
    ChatMessageRecord, ChatReplyResult,
};
use crate::company::{
    get_company_logo_data_url_inner, get_company_logos_inner, get_company_profile_inner,
    remove_company_logo_variant_inner, save_company_setup_inner, upload_company_logo_variant_inner,
    CompanyLogoResult, CompanyProfileDto, SaveCompanySetupInput,
};
use crate::cuda_runtime::{
    answer_via_cuda_worker_engine, delete_cuda_model, deliberate_cuda,
    ensure_cuda_llama_server_binary as install_cuda_llama_server,
    get_cuda_runtime_status as fetch_cuda_runtime_status, get_cuda_worker_as_npu_status,
    is_cuda_framework_active, list_cuda_models, probe_cuda_server, pull_cuda_model,
    resolve_live_cuda_chat_endpoint, run_cuda_worker_benchmark as exec_cuda_worker_benchmark,
    start_cuda_llama_server as launch_cuda_llama_server,
    stop_cuda_llama_server as halt_cuda_llama_server, suggest_cashflow_category_cuda,
    CudaRuntimeStatus,
};
use crate::db::{
    check_doc_no_availability_inner, init_database, next_available_doc_number,
    resolve_ssm_root, sequence_key_for_doc_type, DocNoAvailability,
};
use crate::claims::{
    approve_and_reimburse_claim, create_expense_claim as create_claim_inner,
    delete_expense_claim as delete_claim_inner, ensure_claim_template_exists,
    get_expense_claim_detail as get_claim_detail_inner,
    list_expense_claims as list_claims_inner, scan_submitted_claim_pdfs,
    submit_claim_pdf_bytes, sync_all_claims_to_documents, sync_claim_to_documents,
    sync_document_status_to_claim, ClaimScanSummary, CreateClaimInput, ExpenseClaimDetail,
    ExpenseClaimRecord,
};
use crate::excel::{
    export_xlsx_to_pdf, generate_filing_xlsx, resolve_template_path, template_spec,
    FilingExcelInput, FilingItemInput,
};
use crate::gridcraft_engine::{
    evaluate_workbook as gridcraft_eval_inner, fill_down_edits as gridcraft_fill_inner,
    get_gridcraft_meta as gridcraft_meta_inner, EvaluatedWorkbookResult, FillRangeRequest,
    GridCraftMeta,
};
use crate::inventory::{
    apply_filing_stock_hook, delete_inventory_item as delete_inv_inner,
    get_inventory_image_data_url as get_inv_img_inner,
    get_inventory_item_detail as get_inv_detail_inner,
    get_warehouse_summary as get_warehouse_summary_inner,
    list_inventory_items as list_inv_inner, record_stock_movement as record_mov_inner,
    save_inventory_item as save_inv_inner, upload_inventory_image as upload_inv_img_inner,
    InventoryItemDetail, InventoryItemRecord, SaveInventoryItemInput, StockMovementInput,
    WarehouseSummary,
};
use crate::hardware::{
    detect_hardware as probe_detected_hardware,
    detect_system_hardware as probe_system_hardware,
    DetectedHardware, SystemHardwareReport,
};
use crate::npu::{
    answer_via_npu_engine, deliberate_npu_only, generate_via_smollm2_npu,
    get_npu_status as fetch_npu_status, run_npu_benchmark as exec_npu_benchmark,
    smollm2_model_ready, suggest_cashflow_category_npu, synthesize_deliberative_npu_reply,
    NpuBenchmarkResult, NpuCategorySuggestion, NpuStatusInfo,
};
use crate::phase3::{
    auto_record_document_cashflow, build_tcc_tax_pack_zip, calculate_balancing_adjustment,
    calculate_capital_allowance, safe_delete_workspace_file, save_receipt_file, schedule3_rates,
};
use crate::workspace::{
    get_bootstrap_status as fetch_bootstrap_status,
    resolve_database_path,
    restore_existing_workspace as run_restore_workspace,
    set_active_ai_framework as update_active_ai_framework,
    set_workspace_root as update_workspace_root, BootstrapStatus,
};
use crate::xlsx_studio::{
    add_xlsx_sheet_inner, create_xlsx_file_inner, import_xlsx_file_inner, list_xlsx_files_inner,
    read_xlsx_workbook_inner, save_xlsx_edits_inner, sync_xlsx_to_database_inner, XlsxCellEdit,
    XlsxFileEntry, XlsxSaveResult, XlsxSyncResult, XlsxWorkbookData,
};
use chrono::{Datelike, Local, NaiveDate};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::fs;
use std::process::Command;
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter};
use tokio::time::{sleep, Duration};

static CACHED_DETECTED_HARDWARE: OnceLock<DetectedHardware> = OnceLock::new();

fn hardware_profile_from_detected(hw: &DetectedHardware) -> HardwareProfile {
    let cpu = if hw.cpu_cores > 0 {
        format!("{} ({}C)", hw.cpu, hw.cpu_cores)
    } else {
        hw.cpu.clone()
    };

    let igpu = if let Some(gpu_name) = hw.gpus.first() {
        if hw.vram_gb > 0.0 {
            format!("{} ({:.1} GB VRAM)", gpu_name, hw.vram_gb)
        } else {
            gpu_name.clone()
        }
    } else {
        "Integrated / Basic Display".to_string()
    };

    let npu = if hw.npu.trim().is_empty() {
        "None detected".to_string()
    } else {
        hw.npu.clone()
    };

    let os = if hw.ram_gb > 0.0 {
        format!("{} • {:.1} GB RAM", hw.os, hw.ram_gb)
    } else {
        hw.os.clone()
    };

    HardwareProfile {
        cpu,
        igpu,
        npu,
        os,
        rust_backend: format!(
            "FerroDesk • Tauri v2 • v{} • {}",
            env!("CARGO_PKG_VERSION"),
            hw.recommended_framework
        ),
    }
}

#[derive(Serialize, Clone)]
pub struct CompanyProfile {
    pub id: i64,
    pub company_name: String,
    pub ssm_reg_no: String,
    pub lhdn_tin: Option<String>,
    pub msic_code: Option<String>,
    pub sst_registered: bool,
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
    pub sst_reg_no: Option<String>,
    pub preferred_ai_framework: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct TemplateStatus {
    pub code: String,
    pub label: String,
    pub filename: String,
    pub prefix: String,
    pub default_offset_days: i64,
    pub exists: bool,
    pub size_bytes: u64,
    pub output_dir: String,
}

#[derive(Serialize, Clone)]
pub struct OutputFolderStatus {
    pub label: String,
    pub relative_path: String,
    pub exists: bool,
    pub file_count: usize,
}

#[derive(Serialize, Clone)]
pub struct HardwareProfile {
    pub cpu: String,
    pub igpu: String,
    pub npu: String,
    pub os: String,
    pub rust_backend: String,
}

#[derive(Serialize, Clone)]
pub struct WorkspaceStatus {
    pub ssm_root: String,
    pub database_path: String,
    pub database_exists: bool,
    pub database_size_bytes: u64,
    pub database_mode: String,
    pub templates_linked_count: usize,
    pub templates_total_count: usize,
    pub templates: Vec<TemplateStatus>,
    pub output_folders: Vec<OutputFolderStatus>,
    pub hardware: HardwareProfile,
}

#[derive(Serialize, Clone)]
pub struct ContactRecord {
    pub id: i64,
    pub contact_type: String,
    pub name: String,
    pub organization_branch: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub ssm_or_ic_no: Option<String>,
    pub lhdn_tin: Option<String>,
    pub payment_terms_days: i64,
    pub tags: Option<String>,
    pub is_active: bool,
}

#[derive(Serialize, Clone)]
pub struct DocumentSummary {
    pub id: i64,
    pub doc_type: String,
    pub doc_no: String,
    pub contact_name: Option<String>,
    pub reference_no: Option<String>,
    pub issue_date: String,
    pub due_or_target_date: Option<String>,
    pub project_summary: Option<String>,
    pub subtotal_sen: i64,
    pub discount_sen: i64,
    pub total_sen: i64,
    pub status: String,
    pub xlsx_path: Option<String>,
    pub pdf_path: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct TaxCategoryRecord {
    pub code: String,
    pub name: String,
    pub flow_type: String,
    pub is_tax_allowable: bool,
    pub form_b_section: String,
    pub description: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct TccChecklistItem {
    pub id: i64,
    pub tax_year: i64,
    pub checklist_code: String,
    pub title: String,
    pub due_date: Option<String>,
    pub status: String,
    pub notes: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct FixedAssetRecord {
    pub id: i64,
    pub asset_code: String,
    pub asset_name: String,
    pub asset_class: String,
    pub purchase_date: String,
    pub purchase_cost_sen: i64,
    pub serial_no: Option<String>,
    pub location: Option<String>,
    pub initial_allowance_pct: f64,
    pub annual_allowance_pct: f64,
    pub accumulated_ca_sen: i64,
    pub residual_exp_sen: i64,
    pub status: String,
    pub disposal_date: Option<String>,
    pub disposal_proceeds_sen: Option<i64>,
    pub disposal_reason: Option<String>,
    pub balancing_adj_sen: Option<i64>,
    pub receipt_path: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct CashflowEntryRecord {
    pub id: i64,
    pub entry_date: String,
    pub tax_year: i64,
    pub flow_type: String,
    pub tax_category_code: String,
    pub tax_category_name: String,
    pub is_tax_allowable: bool,
    pub form_b_section: String,
    pub document_id: Option<i64>,
    pub doc_no: Option<String>,
    pub contact_id: Option<i64>,
    pub contact_name: Option<String>,
    pub asset_id: Option<i64>,
    pub description: String,
    pub amount_sen: i64,
    pub payment_method: String,
    pub bank_reference: Option<String>,
    pub receipt_path: Option<String>,
    pub is_reconciled: bool,
    pub notes: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct MonthlyCashflowPoint {
    pub month: String,
    pub revenue: f64,
    pub expenses: f64,
}

#[derive(Serialize, Clone)]
pub struct CashflowSummary {
    pub gross_income_sen: i64,
    pub cogs_sen: i64,
    pub allowable_expenses_sen: i64,
    pub non_allowable_sen: i64,
    pub adjusted_income_sen: i64,
    pub entry_count: i64,
    pub receipt_attached_count: i64,
}

#[derive(Serialize, Clone)]
pub struct BackgroundJobRecord {
    pub id: i64,
    pub job_type: String,
    pub status: String,
    pub progress_pct: i64,
    pub accelerator: String,
    pub message: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct DashboardSnapshot {
    pub company: CompanyProfile,
    pub contacts: Vec<ContactRecord>,
    pub documents: Vec<DocumentSummary>,
    pub tax_categories: Vec<TaxCategoryRecord>,
    pub tcc_checklist: Vec<TccChecklistItem>,
    pub fixed_assets: Vec<FixedAssetRecord>,
    pub cashflow_entries: Vec<CashflowEntryRecord>,
    pub monthly_cashflow: Vec<MonthlyCashflowPoint>,
    pub cashflow_summary: CashflowSummary,
    pub recent_jobs: Vec<BackgroundJobRecord>,
    pub total_invoiced_sen: i64,
    pub active_quotations_count: i64,
    pub unpaid_invoices_count: i64,
    pub tcc_readiness_pct: i64,
}

#[derive(Serialize, Clone)]
pub struct JobProgressEvent {
    pub job_id: i64,
    pub job_type: String,
    pub status: String,
    pub progress_pct: i64,
    pub accelerator: String,
    pub message: String,
    pub activity_state: String,
}

#[derive(Deserialize, Clone)]
pub struct ContactInput {
    pub contact_type: String,
    pub name: String,
    pub organization_branch: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub billing_address: Option<String>,
    pub ssm_or_ic_no: Option<String>,
    pub lhdn_tin: Option<String>,
    pub payment_terms_days: Option<i64>,
    pub tags: Option<String>,
    pub notes: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct DocumentItemRecord {
    pub id: i64,
    pub line_order: i64,
    pub is_checked: bool,
    pub qty: f64,
    pub description: String,
    pub unit_price_sen: i64,
    pub amount_sen: i64,
}

#[derive(Serialize, Clone)]
pub struct DocumentDetail {
    pub document: DocumentSummary,
    pub contact_id: Option<i64>,
    pub notes: Option<String>,
    pub items: Vec<DocumentItemRecord>,
}

#[derive(Deserialize, Clone)]
pub struct CreateFilingItemInput {
    pub is_checked: bool,
    pub qty: f64,
    pub description: String,
    pub unit_price_sen: i64,
    pub amount_sen: i64,
    pub inventory_item_id: Option<i64>,
    pub serial_no: Option<String>,
}

#[derive(Deserialize, Clone)]
pub struct CreateFilingInput {
    pub doc_type: String,
    pub doc_no: Option<String>,
    pub contact_id: Option<i64>,
    pub party_name: String,
    pub party_org: Option<String>,
    pub party_phone: Option<String>,
    pub source_doc_id: Option<i64>,
    pub reference_no: Option<String>,
    pub issue_date: String,
    pub due_or_target_date: String,
    pub project_summary: Option<String>,
    pub status: Option<String>,
    pub notes: Option<String>,
    pub items: Vec<CreateFilingItemInput>,
    pub package_fee_sen: Option<i64>,
    pub discount_sen: i64,
    pub export_pdf: bool,
}

fn map_activity_state(job_type: &str, accelerator: &str) -> &'static str {
    if job_type == "EXCEL_GEN" || job_type == "PDF_EXPORT" || job_type == "TCC_EXPORT" {
        "documentGenerating"
    } else if job_type == "DB_BACKUP" || job_type == "DB_SYNC" {
        "databaseSyncOrBackup"
    } else if accelerator.to_uppercase().contains("CLOUD") {
        "aiRunningCloud"
    } else {
        "aiRunningLocal"
    }
}

#[tauri::command]
pub fn get_workspace_status() -> Result<WorkspaceStatus, String> {
    let ssm_root = resolve_ssm_root();
    let db_path = resolve_database_path(&ssm_root);
    let db_meta = fs::metadata(&db_path).ok();

    let active_prefix = if db_path.is_file() {
        init_database(&ssm_root)
            .ok()
            .and_then(|conn| {
                conn.query_row(
                    "SELECT COALESCE(NULLIF(TRIM(doc_prefix), ''), 'COMP') FROM company_profile WHERE id = 1",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .ok()
            })
            .unwrap_or_else(|| "COMP".to_string())
    } else {
        "COMP".to_string()
    };

    let template_entries = [
        ("QT", "Quotation", "QT", 30_i64),
        ("INV", "Invoice", "INV", 30_i64),
        ("LO", "Local Order", "LO", 14_i64),
        ("SO_ITEMIZED", "Service Order — Itemized", "SO", 7_i64),
        ("SO_PACKAGE", "Service Order — Package", "SO", 7_i64),
        ("CLM", "Expense Claim Form", "CLM", 30_i64),
    ];

    let mut templates = Vec::new();
    let mut linked_count = 0usize;

    for (code, label, seq_prefix, days) in template_entries {
        let (default_filename, out_dir_name, _, _) = template_spec(code)?;
        let resolved_path = resolve_template_path(&ssm_root, code)
            .unwrap_or_else(|_| ssm_root.join("Templete").join(default_filename));
        let meta = fs::metadata(&resolved_path).ok();
        let exists = meta.as_ref().map(|m| m.is_file()).unwrap_or(false);
        if exists {
            linked_count += 1;
        }
        let filename = resolved_path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(default_filename)
            .to_string();
        templates.push(TemplateStatus {
            code: code.to_string(),
            label: label.to_string(),
            filename,
            prefix: format!("{seq_prefix}-{active_prefix}-"),
            default_offset_days: days,
            exists,
            size_bytes: meta.map(|m| m.len()).unwrap_or(0),
            output_dir: format!("../{out_dir_name}"),
        });
    }

    let folder_names = ["Quatation", "Invoice", "Local Order", "Service Order", "Claims"];
    let mut output_folders = Vec::new();
    for name in folder_names {
        let dir = ssm_root.join(name);
        let exists = dir.is_dir();
        let file_count = if exists {
            fs::read_dir(&dir)
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .filter(|e| e.path().is_file())
                        .count()
                })
                .unwrap_or(0)
        } else {
            0
        };
        output_folders.push(OutputFolderStatus {
            label: name.to_string(),
            relative_path: format!("../{name}"),
            exists,
            file_count,
        });
    }

    Ok(WorkspaceStatus {
        ssm_root: ssm_root.to_string_lossy().to_string(),
        database_path: db_path.to_string_lossy().to_string(),
        database_exists: db_meta.is_some(),
        database_size_bytes: db_meta.map(|m| m.len()).unwrap_or(0),
        database_mode: "SQLite WAL • Local".to_string(),
        templates_linked_count: linked_count,
        templates_total_count: templates.len(),
        templates,
        output_folders,
        hardware: hardware_profile_from_detected(
            CACHED_DETECTED_HARDWARE.get_or_init(probe_detected_hardware),
        ),
    })
}

#[tauri::command]
pub fn get_dashboard_snapshot() -> Result<DashboardSnapshot, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let _ = sync_all_claims_to_documents(&conn, &ssm_root);

    let company = conn
        .query_row(
            "SELECT id, company_name, ssm_reg_no, lhdn_tin, msic_code, sst_registered,
                    address_line1, address_line2, address_line3, correspondence_address,
                    phone, email, signatory_name, signatory_title, bank_name, bank_account_no,
                    bank_account_name, default_qt_days, default_inv_days, default_lo_days, default_so_days,
                    COALESCE(setup_completed, 0), COALESCE(doc_prefix, 'COMP'), logo_path, sst_reg_no,
                    COALESCE(preferred_ai_framework, 'AUTO')
             FROM company_profile WHERE id = 1",
            [],
            |r| {
                Ok(CompanyProfile {
                    id: r.get(0)?,
                    company_name: r.get(1)?,
                    ssm_reg_no: r.get(2)?,
                    lhdn_tin: r.get(3)?,
                    msic_code: r.get(4)?,
                    sst_registered: r.get::<_, i64>(5)? != 0,
                    address_line1: r.get(6)?,
                    address_line2: r.get(7)?,
                    address_line3: r.get(8)?,
                    correspondence_address: r.get(9)?,
                    phone: r.get(10)?,
                    email: r.get(11)?,
                    signatory_name: r.get(12)?,
                    signatory_title: r.get(13)?,
                    bank_name: r.get(14)?,
                    bank_account_no: r.get(15)?,
                    bank_account_name: r.get(16)?,
                    default_qt_days: r.get(17)?,
                    default_inv_days: r.get(18)?,
                    default_lo_days: r.get(19)?,
                    default_so_days: r.get(20)?,
                    setup_completed: r.get::<_, i64>(21)? != 0,
                    doc_prefix: r.get(22)?,
                    logo_path: r.get(23)?,
                    sst_reg_no: r.get(24)?,
                    preferred_ai_framework: r.get(25)?,
                })
            },
        )
        .map_err(|e| format!("Failed to load company_profile: {e}"))?;

    let mut stmt = conn
        .prepare(
            "SELECT id, contact_type, name, organization_branch, phone, email,
                    ssm_or_ic_no, lhdn_tin, payment_terms_days, tags, is_active
             FROM contacts ORDER BY name ASC",
        )
        .map_err(|e| e.to_string())?;
    let contacts = stmt
        .query_map([], |r| {
            Ok(ContactRecord {
                id: r.get(0)?,
                contact_type: r.get(1)?,
                name: r.get(2)?,
                organization_branch: r.get(3)?,
                phone: r.get(4)?,
                email: r.get(5)?,
                ssm_or_ic_no: r.get(6)?,
                lhdn_tin: r.get(7)?,
                payment_terms_days: r.get(8)?,
                tags: r.get(9)?,
                is_active: r.get::<_, i64>(10)? != 0,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let mut stmt = conn
        .prepare(
            "SELECT d.id, d.doc_type, d.doc_no, COALESCE(c.name, ec.claimant_name), d.reference_no, d.issue_date,
                    d.due_or_target_date, d.project_summary, d.subtotal_sen, d.discount_sen,
                    d.total_sen, d.status, d.xlsx_path, d.pdf_path
             FROM documents d
             LEFT JOIN contacts c ON c.id = d.contact_id
             LEFT JOIN expense_claims ec ON d.doc_type = 'CLM' AND LOWER(ec.claim_no) = LOWER(d.doc_no)
             ORDER BY d.issue_date DESC, d.id DESC",
        )
        .map_err(|e| e.to_string())?;
    let documents = stmt
        .query_map([], |r| {
            Ok(DocumentSummary {
                id: r.get(0)?,
                doc_type: r.get(1)?,
                doc_no: r.get(2)?,
                contact_name: r.get(3)?,
                reference_no: r.get(4)?,
                issue_date: r.get(5)?,
                due_or_target_date: r.get(6)?,
                project_summary: r.get(7)?,
                subtotal_sen: r.get(8)?,
                discount_sen: r.get(9)?,
                total_sen: r.get(10)?,
                status: r.get(11)?,
                xlsx_path: r.get(12)?,
                pdf_path: r.get(13)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let mut stmt = conn
        .prepare(
            "SELECT code, name, flow_type, is_tax_allowable, form_b_section, description
             FROM tax_categories ORDER BY flow_type DESC, code ASC",
        )
        .map_err(|e| e.to_string())?;
    let tax_categories = stmt
        .query_map([], |r| {
            Ok(TaxCategoryRecord {
                code: r.get(0)?,
                name: r.get(1)?,
                flow_type: r.get(2)?,
                is_tax_allowable: r.get::<_, i64>(3)? != 0,
                form_b_section: r.get(4)?,
                description: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let mut stmt = conn
        .prepare(
            "SELECT id, tax_year, checklist_code, title, due_date, status, notes
             FROM tcc_compliance_records WHERE tax_year = 2026 ORDER BY id ASC",
        )
        .map_err(|e| e.to_string())?;
    let tcc_checklist = stmt
        .query_map([], |r| {
            Ok(TccChecklistItem {
                id: r.get(0)?,
                tax_year: r.get(1)?,
                checklist_code: r.get(2)?,
                title: r.get(3)?,
                due_date: r.get(4)?,
                status: r.get(5)?,
                notes: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let mut stmt = conn
        .prepare(
            "SELECT id, asset_code, asset_name, asset_class, purchase_date, purchase_cost_sen,
                    serial_no, location, initial_allowance_pct, annual_allowance_pct,
                    accumulated_ca_sen, residual_exp_sen, status, disposal_date,
                    disposal_proceeds_sen, disposal_reason, balancing_adj_sen, receipt_path
             FROM fixed_assets ORDER BY purchase_date DESC, id DESC",
        )
        .map_err(|e| e.to_string())?;
    let fixed_assets = stmt
        .query_map([], |r| {
            Ok(FixedAssetRecord {
                id: r.get(0)?,
                asset_code: r.get(1)?,
                asset_name: r.get(2)?,
                asset_class: r.get(3)?,
                purchase_date: r.get(4)?,
                purchase_cost_sen: r.get(5)?,
                serial_no: r.get(6)?,
                location: r.get(7)?,
                initial_allowance_pct: r.get(8)?,
                annual_allowance_pct: r.get(9)?,
                accumulated_ca_sen: r.get(10)?,
                residual_exp_sen: r.get(11)?,
                status: r.get(12)?,
                disposal_date: r.get(13)?,
                disposal_proceeds_sen: r.get(14)?,
                disposal_reason: r.get(15)?,
                balancing_adj_sen: r.get(16)?,
                receipt_path: r.get(17)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.entry_date, c.tax_year, c.flow_type, c.tax_category_code,
                    t.name, t.is_tax_allowable, t.form_b_section, c.document_id, d.doc_no,
                    c.contact_id, ct.name, c.asset_id, c.description, c.amount_sen,
                    c.payment_method, c.bank_reference, c.receipt_path, c.is_reconciled, c.notes
             FROM cashflow_entries c
             JOIN tax_categories t ON t.code = c.tax_category_code
             LEFT JOIN documents d ON d.id = c.document_id
             LEFT JOIN contacts ct ON ct.id = c.contact_id
             ORDER BY c.entry_date DESC, c.id DESC",
        )
        .map_err(|e| e.to_string())?;
    let cashflow_entries = stmt
        .query_map([], |r| {
            Ok(CashflowEntryRecord {
                id: r.get(0)?,
                entry_date: r.get(1)?,
                tax_year: r.get(2)?,
                flow_type: r.get(3)?,
                tax_category_code: r.get(4)?,
                tax_category_name: r.get(5)?,
                is_tax_allowable: r.get::<_, i64>(6)? != 0,
                form_b_section: r.get(7)?,
                document_id: r.get(8)?,
                doc_no: r.get(9)?,
                contact_id: r.get(10)?,
                contact_name: r.get(11)?,
                asset_id: r.get(12)?,
                description: r.get(13)?,
                amount_sen: r.get(14)?,
                payment_method: r.get(15)?,
                bank_reference: r.get(16)?,
                receipt_path: r.get(17)?,
                is_reconciled: r.get::<_, i64>(18)? != 0,
                notes: r.get(19)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    // Compute live 6-month rolling cashflow points from SQLite
    let mut monthly_cashflow = Vec::with_capacity(6);
    let now = Local::now();
    for back in (0..6).rev() {
        let mut y = now.year();
        let mut m = now.month() as i32 - back;
        while m <= 0 {
            m += 12;
            y -= 1;
        }
        let ym = format!("{y:04}-{m:02}");
        let label = NaiveDate::from_ymd_opt(y, m as u32, 1)
            .map(|d| d.format("%b").to_string())
            .unwrap_or_else(|| ym.clone());
        let rev_sen: i64 = cashflow_entries
            .iter()
            .filter(|e| e.flow_type == "INFLOW" && e.entry_date.starts_with(&ym))
            .map(|e| e.amount_sen)
            .sum();
        let exp_sen: i64 = cashflow_entries
            .iter()
            .filter(|e| e.flow_type == "OUTFLOW" && e.is_tax_allowable && e.entry_date.starts_with(&ym))
            .map(|e| e.amount_sen)
            .sum();
        monthly_cashflow.push(MonthlyCashflowPoint {
            month: label,
            revenue: rev_sen as f64 / 100.0,
            expenses: exp_sen as f64 / 100.0,
        });
    }

    let mut stmt = conn
        .prepare(
            "SELECT id, job_type, status, progress_pct, accelerator, message, started_at, finished_at
             FROM background_jobs ORDER BY id DESC LIMIT 15",
        )
        .map_err(|e| e.to_string())?;
    let recent_jobs = stmt
        .query_map([], |r| {
            Ok(BackgroundJobRecord {
                id: r.get(0)?,
                job_type: r.get(1)?,
                status: r.get(2)?,
                progress_pct: r.get(3)?,
                accelerator: r.get(4)?,
                message: r.get(5)?,
                started_at: r.get(6)?,
                finished_at: r.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let gross_income_sen: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_sen), 0) FROM cashflow_entries WHERE flow_type = 'INFLOW'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let cogs_sen: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_sen), 0) FROM cashflow_entries WHERE tax_category_code = 'EXP_COGS'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let allowable_expenses_sen: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(c.amount_sen), 0)
             FROM cashflow_entries c
             JOIN tax_categories t ON t.code = c.tax_category_code
             WHERE c.flow_type = 'OUTFLOW' AND t.is_tax_allowable = 1 AND c.tax_category_code <> 'EXP_COGS'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let non_allowable_sen: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(c.amount_sen), 0)
             FROM cashflow_entries c
             JOIN tax_categories t ON t.code = c.tax_category_code
             WHERE c.flow_type = 'OUTFLOW' AND t.is_tax_allowable = 0",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let entry_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM cashflow_entries", [], |r| r.get(0))
        .unwrap_or(0);
    let receipt_attached_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM cashflow_entries WHERE receipt_path IS NOT NULL AND receipt_path <> ''",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let total_invoiced_sen: i64 = documents
        .iter()
        .filter(|d| d.doc_type == "INV")
        .map(|d| d.total_sen)
        .sum();
    let active_quotations_count = documents.iter().filter(|d| d.doc_type == "QT").count() as i64;
    let unpaid_invoices_count = documents
        .iter()
        .filter(|d| d.doc_type == "INV" && d.status == "Unpaid")
        .count() as i64;

    let tcc_score_total: i64 = tcc_checklist
        .iter()
        .map(|item| match item.status.as_str() {
            "COMPLIANT" => 100,
            "IN_PROGRESS" => 50,
            _ => 0,
        })
        .sum();
    let tcc_readiness_pct = if tcc_checklist.is_empty() {
        0
    } else {
        tcc_score_total / (tcc_checklist.len() as i64)
    };

    Ok(DashboardSnapshot {
        company,
        contacts,
        documents,
        tax_categories,
        tcc_checklist,
        fixed_assets,
        cashflow_entries,
        monthly_cashflow,
        cashflow_summary: CashflowSummary {
            gross_income_sen,
            cogs_sen,
            allowable_expenses_sen,
            non_allowable_sen,
            adjusted_income_sen: gross_income_sen - cogs_sen - allowable_expenses_sen,
            entry_count,
            receipt_attached_count,
        },
        recent_jobs,
        total_invoiced_sen,
        active_quotations_count,
        unpaid_invoices_count,
        tcc_readiness_pct,
    })
}

#[tauri::command]
pub async fn simulate_background_job(
    app: AppHandle,
    job_type: String,
    accelerator: String,
) -> Result<BackgroundJobRecord, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;

    let initial_msg = format!("Initializing {job_type} pipeline on {accelerator}...");
    conn.execute(
        "INSERT INTO background_jobs (job_type, status, progress_pct, accelerator, message)
         VALUES (?1, 'RUNNING', 5, ?2, ?3)",
        params![job_type, accelerator, initial_msg],
    )
    .map_err(|e| format!("Failed to insert background_job: {e}"))?;

    let job_id = conn.last_insert_rowid();
    let started_at: String = conn
        .query_row(
            "SELECT started_at FROM background_jobs WHERE id = ?1",
            params![job_id],
            |r| r.get(0),
        )
        .unwrap_or_default();

    let record = BackgroundJobRecord {
        id: job_id,
        job_type: job_type.clone(),
        status: "RUNNING".to_string(),
        progress_pct: 5,
        accelerator: accelerator.clone(),
        message: Some(initial_msg),
        started_at,
        finished_at: None,
    };

    let activity_state = map_activity_state(&job_type, &accelerator).to_string();
    let app_clone = app.clone();
    let ssm_root_clone = ssm_root.clone();

    tauri::async_runtime::spawn(async move {
        let steps = [
            (15_i64, format!("Warming up {accelerator} worker...")),
            (45_i64, format!("Processing {job_type} off UI thread...")),
            (75_i64, format!("Verifying workspace records & checksums...")),
            (100_i64, format!("{job_type} completed cleanly.")),
        ];

        for (pct, msg) in steps {
            sleep(Duration::from_millis(600)).await;
            let done = pct >= 100;
            let status = if done { "SUCCEEDED" } else { "RUNNING" };
            let ev_state = if done { "idle" } else { activity_state.as_str() };

            if let Ok(c) = init_database(&ssm_root_clone) {
                if done {
                    let _ = c.execute(
                        "UPDATE background_jobs
                         SET status = 'SUCCEEDED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP
                         WHERE id = ?2",
                        params![msg, job_id],
                    );
                } else {
                    let _ = c.execute(
                        "UPDATE background_jobs SET progress_pct = ?1, message = ?2 WHERE id = ?3",
                        params![pct, msg, job_id],
                    );
                }
            }

            let _ = app_clone.emit(
                "job-progress",
                JobProgressEvent {
                    job_id,
                    job_type: job_type.clone(),
                    status: status.to_string(),
                    progress_pct: pct,
                    accelerator: accelerator.clone(),
                    message: msg,
                    activity_state: ev_state.to_string(),
                },
            );
        }
    });

    Ok(record)
}

fn opt_trim(opt: Option<String>) -> Option<String> {
    opt.and_then(|s| {
        let t = s.trim().to_string();
        if t.is_empty() { None } else { Some(t) }
    })
}

fn parse_seq_suffix(doc_no: &str) -> Option<i64> {
    doc_no.rsplit('-').next().and_then(|s| s.parse::<i64>().ok())
}

fn emit_job(
    app: &AppHandle,
    job_id: i64,
    job_type: &str,
    status: &str,
    progress_pct: i64,
    accelerator: &str,
    message: &str,
) {
    let activity_state = if status == "RUNNING" {
        map_activity_state(job_type, accelerator)
    } else {
        "idle"
    };
    let _ = app.emit(
        "job-progress",
        JobProgressEvent {
            job_id,
            job_type: job_type.to_string(),
            status: status.to_string(),
            progress_pct,
            accelerator: accelerator.to_string(),
            message: message.to_string(),
            activity_state: activity_state.to_string(),
        },
    );
}

#[tauri::command]
pub fn create_contact(input: ContactInput) -> Result<ContactRecord, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Contact name is required.".to_string());
    }
    let contact_type = match input.contact_type.trim().to_uppercase().as_str() {
        "CUSTOMER" | "SUPPLIER" | "BOTH" => input.contact_type.trim().to_uppercase(),
        _ => return Err("Contact type must be CUSTOMER, SUPPLIER, or BOTH.".to_string()),
    };

    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let org = opt_trim(input.organization_branch);
    let phone = opt_trim(input.phone);
    let email = opt_trim(input.email);
    let addr = opt_trim(input.billing_address);
    let ssm_ic = opt_trim(input.ssm_or_ic_no);
    let tin = opt_trim(input.lhdn_tin);
    let terms = input.payment_terms_days.unwrap_or(30).max(0);
    let tags = opt_trim(input.tags);
    let notes = opt_trim(input.notes);

    conn.execute(
        "INSERT INTO contacts (
            contact_type, name, organization_branch, phone, email, billing_address,
            ssm_or_ic_no, lhdn_tin, payment_terms_days, tags, notes, is_active
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 1)",
        params![contact_type, name, org, phone, email, addr, ssm_ic, tin, terms, tags, notes],
    )
    .map_err(|e| format!("Failed to create contact: {e}"))?;

    let id = conn.last_insert_rowid();
    Ok(ContactRecord {
        id,
        contact_type,
        name: name.to_string(),
        organization_branch: org,
        phone,
        email,
        ssm_or_ic_no: ssm_ic,
        lhdn_tin: tin,
        payment_terms_days: terms,
        tags,
        is_active: true,
    })
}

#[tauri::command]
pub fn update_contact(id: i64, input: ContactInput) -> Result<ContactRecord, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Contact name is required.".to_string());
    }
    let contact_type = match input.contact_type.trim().to_uppercase().as_str() {
        "CUSTOMER" | "SUPPLIER" | "BOTH" => input.contact_type.trim().to_uppercase(),
        _ => return Err("Contact type must be CUSTOMER, SUPPLIER, or BOTH.".to_string()),
    };

    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let org = opt_trim(input.organization_branch);
    let phone = opt_trim(input.phone);
    let email = opt_trim(input.email);
    let addr = opt_trim(input.billing_address);
    let ssm_ic = opt_trim(input.ssm_or_ic_no);
    let tin = opt_trim(input.lhdn_tin);
    let terms = input.payment_terms_days.unwrap_or(30).max(0);
    let tags = opt_trim(input.tags);
    let notes = opt_trim(input.notes);

    let changed = conn
        .execute(
            "UPDATE contacts
             SET contact_type = ?1, name = ?2, organization_branch = ?3, phone = ?4, email = ?5,
                 billing_address = ?6, ssm_or_ic_no = ?7, lhdn_tin = ?8, payment_terms_days = ?9,
                 tags = ?10, notes = ?11, updated_at = CURRENT_TIMESTAMP
             WHERE id = ?12",
            params![contact_type, name, org, phone, email, addr, ssm_ic, tin, terms, tags, notes, id],
        )
        .map_err(|e| format!("Failed to update contact: {e}"))?;

    if changed == 0 {
        return Err("Contact not found.".to_string());
    }

    Ok(ContactRecord {
        id,
        contact_type,
        name: name.to_string(),
        organization_branch: org,
        phone,
        email,
        ssm_or_ic_no: ssm_ic,
        lhdn_tin: tin,
        payment_terms_days: terms,
        tags,
        is_active: true,
    })
}

#[tauri::command]
pub fn delete_contact(id: i64) -> Result<(), String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;

    let doc_refs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM documents WHERE contact_id = ?1",
            params![id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if doc_refs > 0 {
        return Err(format!(
            "Cannot delete this contact because it is linked to {doc_refs} filing document(s)."
        ));
    }

    let changed = conn
        .execute("DELETE FROM contacts WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete contact: {e}"))?;
    if changed == 0 {
        return Err("Contact not found.".to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn get_next_doc_no(
    doc_type: String,
    convert_from_doc_no: Option<String>,
) -> Result<String, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let (formatted, _) = next_available_doc_number(
        &conn,
        doc_type.trim(),
        convert_from_doc_no.as_deref().filter(|s| !s.trim().is_empty()),
    )?;
    Ok(formatted)
}

#[tauri::command]
pub fn check_doc_no_availability(
    doc_type: String,
    doc_no: String,
    source_doc_id: Option<i64>,
) -> Result<DocNoAvailability, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    check_doc_no_availability_inner(&conn, doc_type.trim(), doc_no.trim(), source_doc_id)
}

#[tauri::command]
pub fn get_document_detail(document_id: i64) -> Result<DocumentDetail, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;

    let (document, contact_id, notes) = conn
        .query_row(
            "SELECT d.id, d.doc_type, d.doc_no, COALESCE(c.name, ec.claimant_name), d.reference_no, d.issue_date,
                    d.due_or_target_date, d.project_summary, d.subtotal_sen, d.discount_sen,
                    d.total_sen, d.status, d.xlsx_path, d.pdf_path, d.contact_id, d.notes
             FROM documents d
             LEFT JOIN contacts c ON c.id = d.contact_id
             LEFT JOIN expense_claims ec ON d.doc_type = 'CLM' AND LOWER(ec.claim_no) = LOWER(d.doc_no)
             WHERE d.id = ?1",
            params![document_id],
            |r| {
                Ok((
                    DocumentSummary {
                        id: r.get(0)?,
                        doc_type: r.get(1)?,
                        doc_no: r.get(2)?,
                        contact_name: r.get(3)?,
                        reference_no: r.get(4)?,
                        issue_date: r.get(5)?,
                        due_or_target_date: r.get(6)?,
                        project_summary: r.get(7)?,
                        subtotal_sen: r.get(8)?,
                        discount_sen: r.get(9)?,
                        total_sen: r.get(10)?,
                        status: r.get(11)?,
                        xlsx_path: r.get(12)?,
                        pdf_path: r.get(13)?,
                    },
                    r.get::<_, Option<i64>>(14)?,
                    r.get::<_, Option<String>>(15)?,
                ))
            },
        )
        .map_err(|e| format!("Document not found: {e}"))?;

    let mut stmt = conn
        .prepare(
            "SELECT id, line_order, is_checked, qty, description, unit_price_sen, amount_sen
             FROM document_items
             WHERE document_id = ?1
             ORDER BY line_order ASC",
        )
        .map_err(|e| e.to_string())?;
    let items = stmt
        .query_map(params![document_id], |r| {
            Ok(DocumentItemRecord {
                id: r.get(0)?,
                line_order: r.get(1)?,
                is_checked: r.get::<_, i64>(2)? != 0,
                qty: r.get(3)?,
                description: r.get(4)?,
                unit_price_sen: r.get(5)?,
                amount_sen: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(DocumentDetail {
        document,
        contact_id,
        notes,
        items,
    })
}

#[tauri::command]
pub async fn create_filing(
    app: AppHandle,
    input: CreateFilingInput,
) -> Result<DocumentSummary, String> {
    let doc_type = input.doc_type.trim().to_uppercase();
    let seq_key = sequence_key_for_doc_type(&doc_type)?;

    let party_name = input.party_name.trim().to_string();
    if party_name.is_empty() {
        return Err("Client / Supplier name is required.".to_string());
    }

    let stock_links: Vec<(Option<i64>, Option<String>, f64)> = input
        .items
        .iter()
        .filter(|it| !it.description.trim().is_empty())
        .take(12)
        .map(|it| (it.inventory_item_id, it.serial_no.clone(), if it.qty <= 0.0 { 1.0 } else { it.qty }))
        .collect();

    let valid_items: Vec<FilingItemInput> = input
        .items
        .into_iter()
        .filter(|it| !it.description.trim().is_empty())
        .take(12)
        .enumerate()
        .map(|(idx, it)| {
            let amount_sen = if doc_type == "SO_ITEMIZED" {
                it.amount_sen.max(0)
            } else if doc_type == "SO_PACKAGE" {
                0
            } else {
                let qty = if it.qty <= 0.0 { 1.0 } else { it.qty };
                (qty * it.unit_price_sen as f64).round() as i64
            };
            FilingItemInput {
                line_order: (idx + 1) as i64,
                is_checked: it.is_checked,
                qty: if it.qty <= 0.0 { 1.0 } else { it.qty },
                description: it.description.trim().to_string(),
                unit_price_sen: it.unit_price_sen.max(0),
                amount_sen,
            }
        })
        .collect();

    if valid_items.is_empty() {
        return Err("Please add at least one line item or service task.".to_string());
    }

    let subtotal_sen = if doc_type == "SO_PACKAGE" {
        input.package_fee_sen.unwrap_or(0).max(0)
    } else {
        valid_items.iter().map(|i| i.amount_sen).sum()
    };
    let discount_sen = input.discount_sen.max(0).min(subtotal_sen);
    let total_sen = subtotal_sen - discount_sen;

    let ssm_root = resolve_ssm_root();
    let mut conn = init_database(&ssm_root)?;

    // Log running EXCEL_GEN job
    conn.execute(
        "INSERT INTO background_jobs (job_type, status, progress_pct, accelerator, message)
         VALUES ('EXCEL_GEN', 'RUNNING', 15, 'RUST_CPU', ?1)",
        params![format!("Preparing {doc_type} filing for {party_name}...")],
    )
    .map_err(|e| format!("Failed to create background job: {e}"))?;
    let job_id = conn.last_insert_rowid();
    emit_job(
        &app,
        job_id,
        "EXCEL_GEN",
        "RUNNING",
        20,
        "RUST_CPU",
        &format!("Validating {doc_type} data & sequence number..."),
    );

    // Resolve party org/phone from contact_id if omitted
    let mut party_org = opt_trim(input.party_org).unwrap_or_default();
    let mut party_phone = opt_trim(input.party_phone).unwrap_or_default();
    if let Some(cid) = input.contact_id {
        if let Ok((c_org, c_phone)) = conn.query_row(
            "SELECT organization_branch, phone FROM contacts WHERE id = ?1",
            params![cid],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)),
        ) {
            if party_org.is_empty() {
                party_org = c_org.unwrap_or_default();
            }
            if party_phone.is_empty() {
                party_phone = c_phone.unwrap_or_default();
            }
        }
    }

    let src_qt_no = opt_trim(input.reference_no.clone());
    let (auto_doc_no, auto_num) = next_available_doc_number(
        &conn,
        &doc_type,
        if input.source_doc_id.is_some() {
            src_qt_no.as_deref()
        } else {
            None
        },
    )?;
    let doc_no = opt_trim(input.doc_no).unwrap_or(auto_doc_no);

    // Enforce SQL duplicate & QT-sync protection before generating any files
    let avail = check_doc_no_availability_inner(&conn, &doc_type, &doc_no, input.source_doc_id)?;
    if !avail.available {
        let _ = conn.execute(
            "UPDATE background_jobs SET status = 'FAILED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
            params![avail.reason, job_id],
        );
        emit_job(&app, job_id, "EXCEL_GEN", "FAILED", 100, "RUST_CPU", &avail.reason);
        return Err(avail.reason);
    }
    let status = opt_trim(input.status).unwrap_or_else(|| "Draft".to_string());
    let ref_no = opt_trim(input.reference_no);
    let project_summary = opt_trim(input.project_summary).unwrap_or_default();
    let notes = opt_trim(input.notes).unwrap_or_default();

    // Generate OOXML .xlsx BEFORE committing or inside atomic flow
    emit_job(
        &app,
        job_id,
        "EXCEL_GEN",
        "RUNNING",
        55,
        "RUST_CPU",
        &format!("Cloning template & writing {doc_no}..."),
    );

    let excel_input = FilingExcelInput {
        doc_type: doc_type.clone(),
        doc_no: doc_no.clone(),
        party_name: party_name.clone(),
        party_org,
        party_phone,
        issue_date: input.issue_date.trim().to_string(),
        due_date: input.due_or_target_date.trim().to_string(),
        reference_no: ref_no.clone(),
        project_summary: project_summary.clone(),
        status: status.clone(),
        notes: notes.clone(),
        items: valid_items.clone(),
        subtotal_sen,
        discount_sen,
        total_sen,
    };

    let (xlsx_abs, xlsx_rel) = match generate_filing_xlsx(&ssm_root, &excel_input, None) {
        Ok(res) => res,
        Err(err) => {
            let _ = conn.execute(
                "UPDATE background_jobs SET status = 'FAILED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![err, job_id],
            );
            emit_job(&app, job_id, "EXCEL_GEN", "FAILED", 100, "RUST_CPU", &err);
            return Err(err);
        }
    };

    // Persist document, items, and sequence increment inside a transaction
    let tx = conn
        .transaction()
        .map_err(|e| format!("Failed to start DB transaction: {e}"))?;

    tx.execute(
        "INSERT INTO documents (
            doc_type, doc_no, contact_id, source_doc_id, reference_no, issue_date,
            due_or_target_date, project_summary, subtotal_sen, discount_sen, total_sen,
            status, xlsx_path, notes
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            doc_type,
            doc_no,
            input.contact_id,
            input.source_doc_id,
            ref_no,
            input.issue_date.trim(),
            input.due_or_target_date.trim(),
            if project_summary.is_empty() { None } else { Some(project_summary.clone()) },
            subtotal_sen,
            discount_sen,
            total_sen,
            status,
            xlsx_rel,
            if notes.is_empty() { None } else { Some(notes.clone()) },
        ],
    )
    .map_err(|e| format!("Failed to save document {doc_no} (check duplicate Doc No.): {e}"))?;

    let doc_id = tx.last_insert_rowid();

    for it in &valid_items {
        tx.execute(
            "INSERT INTO document_items (document_id, line_order, is_checked, qty, description, unit_price_sen, amount_sen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                doc_id,
                it.line_order,
                if it.is_checked { 1_i64 } else { 0_i64 },
                it.qty,
                it.description,
                it.unit_price_sen,
                it.amount_sen
            ],
        )
        .map_err(|e| format!("Failed to save line item: {e}"))?;
    }

    let next_last = if avail.is_backfill {
        0
    } else {
        parse_seq_suffix(&doc_no).unwrap_or(auto_num).max(auto_num)
    };
    tx.execute(
        "UPDATE document_sequences SET last_number = MAX(last_number, ?1) WHERE doc_type = ?2",
        params![next_last, seq_key],
    )
    .map_err(|e| format!("Failed to update sequence counter: {e}"))?;

    tx.commit()
        .map_err(|e| format!("Failed to commit filing transaction: {e}"))?;

    // Apply optional Warehouse stock deduction / restock hooks for linked line items
    for (maybe_item_id, maybe_sn, qty) in stock_links {
        if let Some(inv_id) = maybe_item_id {
            let _ = apply_filing_stock_hook(
                &conn,
                &doc_type,
                doc_id,
                &doc_no,
                inv_id,
                qty,
                maybe_sn.as_deref(),
            );
        }
    }

    // Optional PDF export via Excel COM (non-fatal if Excel unavailable)
    let mut pdf_rel: Option<String> = None;
    let mut final_msg = format!("Generated {xlsx_rel}");
    if input.export_pdf {
        emit_job(
            &app,
            job_id,
            "EXCEL_GEN",
            "RUNNING",
            85,
            "RUST_CPU",
            &format!("Exporting PDF for {doc_no} via Microsoft Excel..."),
        );
        match export_xlsx_to_pdf(&xlsx_abs) {
            Ok(pdf_abs) => {
                if let Ok(rel) = pdf_abs.strip_prefix(&ssm_root) {
                    let rel_s = rel.to_string_lossy().replace('\\', "/");
                    let _ = conn.execute(
                        "UPDATE documents SET pdf_path = ?1 WHERE id = ?2",
                        params![rel_s, doc_id],
                    );
                    final_msg = format!("Generated {xlsx_rel} & PDF");
                    pdf_rel = Some(rel_s);
                }
            }
            Err(pdf_err) => {
                final_msg = format!("Generated {xlsx_rel} (PDF skipped: {pdf_err})");
            }
        }
    }

    let _ = conn.execute(
        "UPDATE background_jobs SET status = 'SUCCEEDED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![final_msg, job_id],
    );
    emit_job(&app, job_id, "EXCEL_GEN", "SUCCEEDED", 100, "RUST_CPU", &final_msg);

    Ok(DocumentSummary {
        id: doc_id,
        doc_type,
        doc_no,
        contact_name: Some(party_name),
        reference_no: ref_no,
        issue_date: input.issue_date,
        due_or_target_date: Some(input.due_or_target_date),
        project_summary: if project_summary.is_empty() { None } else { Some(project_summary) },
        subtotal_sen,
        discount_sen,
        total_sen,
        status,
        xlsx_path: Some(xlsx_rel),
        pdf_path: pdf_rel,
    })
}

#[derive(Serialize, Clone)]
pub struct StatusUpdateResult {
    pub status: String,
    pub auto_cashflow_message: Option<String>,
}

#[tauri::command]
pub fn update_document_status(document_id: i64, status: String) -> Result<StatusUpdateResult, String> {
    let trimmed = status.trim();
    if trimmed.is_empty() {
        return Err("Status cannot be empty.".to_string());
    }
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let doc_type: String = conn
        .query_row(
            "SELECT doc_type FROM documents WHERE id = ?1",
            params![document_id],
            |r| r.get(0),
        )
        .map_err(|_| "Document not found.".to_string())?;

    let paid_clause = if trimmed.eq_ignore_ascii_case("Paid") {
        ", paid_date = date('now')"
    } else {
        ""
    };
    let sql = format!(
        "UPDATE documents SET status = ?1, updated_at = CURRENT_TIMESTAMP{paid_clause} WHERE id = ?2"
    );
    let changed = conn
        .execute(&sql, params![trimmed, document_id])
        .map_err(|e| format!("Failed to update status: {e}"))?;
    if changed == 0 {
        return Err("Document not found.".to_string());
    }

    let auto_cashflow_message = if doc_type == "CLM" {
        sync_document_status_to_claim(&conn, document_id, trimmed, "Employer Admin")?
    } else {
        auto_record_document_cashflow(&conn, document_id, trimmed)?
    };
    Ok(StatusUpdateResult {
        status: trimmed.to_string(),
        auto_cashflow_message,
    })
}

#[tauri::command]
pub async fn export_document_pdf(app: AppHandle, document_id: i64) -> Result<String, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;

    let (doc_no, xlsx_rel): (String, String) = conn
        .query_row(
            "SELECT doc_no, COALESCE(xlsx_path, '') FROM documents WHERE id = ?1",
            params![document_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| format!("Document not found: {e}"))?;

    if xlsx_rel.is_empty() {
        return Err("No XLSX file linked to this document.".to_string());
    }

    let xlsx_abs = ssm_root.join(xlsx_rel.replace('/', std::path::MAIN_SEPARATOR_STR));

    conn.execute(
        "INSERT INTO background_jobs (job_type, status, progress_pct, accelerator, message)
         VALUES ('PDF_EXPORT', 'RUNNING', 30, 'RUST_CPU', ?1)",
        params![format!("Exporting {doc_no} to PDF via Excel COM...")],
    )
    .map_err(|e| format!("Failed to log PDF job: {e}"))?;
    let job_id = conn.last_insert_rowid();
    emit_job(
        &app,
        job_id,
        "PDF_EXPORT",
        "RUNNING",
        35,
        "RUST_CPU",
        &format!("Exporting {doc_no} to PDF via Excel COM..."),
    );

    match export_xlsx_to_pdf(&xlsx_abs) {
        Ok(pdf_abs) => {
            let rel = pdf_abs
                .strip_prefix(&ssm_root)
                .map_err(|_| "PDF output outside SSM root".to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            conn.execute(
                "UPDATE documents SET pdf_path = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![rel, document_id],
            )
            .map_err(|e| format!("Failed to save pdf_path: {e}"))?;

            let msg = format!("Exported {rel}");
            let _ = conn.execute(
                "UPDATE background_jobs SET status = 'SUCCEEDED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![msg, job_id],
            );
            emit_job(&app, job_id, "PDF_EXPORT", "SUCCEEDED", 100, "RUST_CPU", &msg);
            Ok(rel)
        }
        Err(err) => {
            let _ = conn.execute(
                "UPDATE background_jobs SET status = 'FAILED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![err, job_id],
            );
            emit_job(&app, job_id, "PDF_EXPORT", "FAILED", 100, "RUST_CPU", &err);
            Err(err)
        }
    }
}

#[tauri::command]
pub fn open_workspace_file(relative_path: String) -> Result<(), String> {
    let ssm_root = resolve_ssm_root();
    let canon_root = fs::canonicalize(&ssm_root)
        .map_err(|e| format!("Failed to resolve SSM root: {e}"))?;
    let target = ssm_root.join(relative_path.replace('/', std::path::MAIN_SEPARATOR_STR));
    let canon_target = fs::canonicalize(&target)
        .map_err(|e| format!("File not found ({relative_path}): {e}"))?;

    if !canon_target.starts_with(&canon_root) {
        return Err("Access denied: path escapes SSM workspace.".to_string());
    }

    Command::new("cmd")
        .args(["/C", "start", "", &canon_target.to_string_lossy()])
        .spawn()
        .map_err(|e| format!("Failed to open file: {e}"))?;
    Ok(())
}

// ============================================================================
// Anti-Bot Human-Verified Draft Discard & Workspace DB Sync/Tally
// ============================================================================

#[derive(Deserialize, Clone)]
pub struct HumanVerificationTelemetry {
    pub hold_duration_ms: u64,
    pub reaction_ms: u64,
    pub pointer_samples: u32,
    pub path_distance_px: f64,
}

#[tauri::command]
pub fn discard_draft_document(
    document_id: i64,
    confirmation_text: String,
    telemetry: HumanVerificationTelemetry,
) -> Result<String, String> {
    if confirmation_text.trim() != "CONFIRM" {
        return Err("Exact uppercase word CONFIRM is required to discard a draft.".to_string());
    }
    if telemetry.hold_duration_ms < 1400 {
        return Err(format!(
            "Human verification hold too short ({}ms). Hold steady until the ring turns green.",
            telemetry.hold_duration_ms
        ));
    }
    if telemetry.reaction_ms < 150 {
        return Err("Verification reaction time was suspiciously fast. Please try again manually.".to_string());
    }

    let ssm_root = resolve_ssm_root();
    let mut conn = init_database(&ssm_root)?;

    let (doc_type, doc_no, status, xlsx_path, pdf_path): (
        String,
        String,
        String,
        Option<String>,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT doc_type, doc_no, status, xlsx_path, pdf_path FROM documents WHERE id = ?1",
            params![document_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|e| format!("Document not found: {e}"))?;

    if !status.eq_ignore_ascii_case("Draft") {
        return Err(format!(
            "Only Draft documents can be discarded ({doc_no} is '{status}')."
        ));
    }

    let tx = conn
        .transaction()
        .map_err(|e| format!("Failed to start discard transaction: {e}"))?;

    tx.execute(
        "DELETE FROM cashflow_entries WHERE document_id = ?1",
        params![document_id],
    )
    .map_err(|e| format!("Failed to clear linked cashflow rows: {e}"))?;
    tx.execute(
        "UPDATE fixed_assets SET lo_document_id = NULL WHERE lo_document_id = ?1",
        params![document_id],
    )
    .map_err(|e| format!("Failed to clear asset LO links: {e}"))?;
    tx.execute(
        "UPDATE documents SET source_doc_id = NULL WHERE source_doc_id = ?1",
        params![document_id],
    )
    .map_err(|e| format!("Failed to clear child document links: {e}"))?;
    tx.execute("DELETE FROM documents WHERE id = ?1", params![document_id])
        .map_err(|e| format!("Failed to delete draft record: {e}"))?;

    // Re-sync sequence counter if this was the highest sequence number
    if let Ok(seq_key) = sequence_key_for_doc_type(&doc_type) {
        let mut stmt = tx
            .prepare(
                "SELECT doc_no FROM documents WHERE doc_type = ?1 OR (?1 = 'SO' AND doc_type IN ('SO_ITEMIZED', 'SO_PACKAGE'))",
            )
            .map_err(|e| e.to_string())?;
        let max_num: i64 = stmt
            .query_map(params![seq_key], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .filter_map(|no| parse_seq_suffix(&no))
            .max()
            .unwrap_or(0);
        drop(stmt);
        let _ = tx.execute(
            "UPDATE document_sequences SET last_number = ?1 WHERE doc_type = ?2",
            params![max_num, seq_key],
        );
    }

    tx.commit()
        .map_err(|e| format!("Failed to commit draft discard: {e}"))?;

    let mut deleted_files = 0usize;
    if let Some(ref xp) = xlsx_path {
        if safe_delete_workspace_file(&ssm_root, xp) {
            deleted_files += 1;
        }
    }
    if let Some(ref pp) = pdf_path {
        if safe_delete_workspace_file(&ssm_root, pp) {
            deleted_files += 1;
        }
    }

    // Log audit event in background_jobs
    let msg = format!(
        "Discarded draft {doc_no} ({deleted_files} file(s) removed; hold {}ms, reaction {}ms, {} pts, {:.0}px)",
        telemetry.hold_duration_ms,
        telemetry.reaction_ms,
        telemetry.pointer_samples,
        telemetry.path_distance_px
    );
    let _ = conn.execute(
        "INSERT INTO background_jobs (job_type, status, progress_pct, accelerator, message, finished_at)
         VALUES ('DB_SYNC', 'SUCCEEDED', 100, 'HUMAN_VERIFIED', ?1, CURRENT_TIMESTAMP)",
        params![msg],
    );

    Ok(msg)
}

#[derive(Serialize, Clone)]
pub struct SyncReport {
    pub integrity_ok: bool,
    pub documents_checked: usize,
    pub pdfs_discovered: usize,
    pub missing_xlsx: usize,
    pub untracked_files: usize,
    pub receipts_verified: usize,
    pub receipts_missing: usize,
    pub sequences_synced: bool,
    pub message: String,
}

#[tauri::command]
pub async fn sync_workspace_database(app: AppHandle) -> Result<SyncReport, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;

    conn.execute(
        "INSERT INTO background_jobs (job_type, status, progress_pct, accelerator, message)
         VALUES ('DB_SYNC', 'RUNNING', 15, 'SQLITE_WAL', 'Running SQLite integrity check & WAL checkpoint...')",
        [],
    )
    .map_err(|e| format!("Failed to log sync job: {e}"))?;
    let job_id = conn.last_insert_rowid();
    emit_job(
        &app,
        job_id,
        "DB_SYNC",
        "RUNNING",
        20,
        "SQLITE_WAL",
        "Running PRAGMA quick_check & WAL checkpoint...",
    );

    let check_res: String = conn
        .query_row("PRAGMA quick_check;", [], |r| r.get(0))
        .unwrap_or_else(|_| "error".to_string());
    let integrity_ok = check_res.eq_ignore_ascii_case("ok");
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");

    sleep(Duration::from_millis(250)).await;
    emit_job(
        &app,
        job_id,
        "DB_SYNC",
        "RUNNING",
        60,
        "SQLITE_WAL",
        "Reconciling documents, PDFs, receipts & sequences...",
    );

    // Backfill expense claims into documents before reconciling disk files
    let _ = sync_all_claims_to_documents(&conn, &ssm_root);

    // Reconcile documents against disk
    let mut tracked_xlsx = std::collections::HashSet::new();
    let mut docs_rows = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, doc_type, doc_no, xlsx_path, pdf_path FROM documents")
            .map_err(|e| e.to_string())?;
        let iter = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in iter {
            docs_rows.push(row.map_err(|e| e.to_string())?);
        }
    }

    let mut pdfs_discovered = 0usize;
    let mut missing_xlsx = 0usize;
    let mut max_seq: std::collections::HashMap<&'static str, i64> = std::collections::HashMap::new();

    for (id, doc_type, doc_no, xlsx_path, pdf_path) in &docs_rows {
        if let Ok(sk) = sequence_key_for_doc_type(doc_type) {
            if let Some(n) = parse_seq_suffix(doc_no) {
                let entry = max_seq.entry(sk).or_insert(0);
                if n > *entry {
                    *entry = n;
                }
            }
        }

        if let Some(xp) = xlsx_path {
            tracked_xlsx.insert(xp.replace('\\', "/").to_lowercase());
            let abs_x = ssm_root.join(xp.replace('/', std::path::MAIN_SEPARATOR_STR));
            if !abs_x.is_file() {
                missing_xlsx += 1;
            } else {
                let sibling_pdf = abs_x.with_extension("pdf");
                if pdf_path.is_none() && sibling_pdf.is_file() {
                    if let Ok(rel) = sibling_pdf.strip_prefix(&ssm_root) {
                        let rel_s = rel.to_string_lossy().replace('\\', "/");
                        let _ = conn.execute(
                            "UPDATE documents SET pdf_path = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                            params![rel_s, id],
                        );
                        pdfs_discovered += 1;
                    }
                }
            }
        }
        if let Some(pp) = pdf_path {
            let abs_p = ssm_root.join(pp.replace('/', std::path::MAIN_SEPARATOR_STR));
            if !abs_p.is_file() {
                let _ = conn.execute(
                    "UPDATE documents SET pdf_path = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
                    params![id],
                );
            }
        }
    }

    // Count untracked .xlsx files across output folders
    let mut untracked_files = 0usize;
    for folder in ["Quatation", "Invoice", "Local Order", "Service Order"] {
        let dir = ssm_root.join(folder);
        if let Ok(entries) = fs::read_dir(&dir) {
            for e in entries.filter_map(Result::ok) {
                let p = e.path();
                if p.is_file()
                    && p.extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.eq_ignore_ascii_case("xlsx"))
                        .unwrap_or(false)
                {
                    if let Ok(rel) = p.strip_prefix(&ssm_root) {
                        let key = rel.to_string_lossy().replace('\\', "/").to_lowercase();
                        if !tracked_xlsx.contains(&key) {
                            untracked_files += 1;
                        }
                    }
                }
            }
        }
    }

    // Align document_sequences
    for (sk, max_n) in &max_seq {
        let _ = conn.execute(
            "UPDATE document_sequences SET last_number = MAX(last_number, ?1) WHERE doc_type = ?2",
            params![max_n, sk],
        );
    }

    // Verify receipts in cashflow_entries & fixed_assets
    let mut receipts_verified = 0usize;
    let mut receipts_missing = 0usize;
    let mut total_cf = 0usize;
    {
        let mut stmt = conn
            .prepare("SELECT receipt_path FROM cashflow_entries")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, Option<String>>(0))
            .map_err(|e| e.to_string())?;
        for r in rows.filter_map(Result::ok) {
            total_cf += 1;
            if let Some(rp) = r {
                if !rp.trim().is_empty() {
                    let abs = ssm_root.join(rp.replace('/', std::path::MAIN_SEPARATOR_STR));
                    if abs.is_file() {
                        receipts_verified += 1;
                    } else {
                        receipts_missing += 1;
                    }
                }
            }
        }
    }

    // Update RECEIPTS_7YR note dynamically
    if total_cf > 0 {
        let pct = (receipts_verified * 100) / total_cf;
        let note = format!("{receipts_verified}/{total_cf} cashflow entries have verified receipts ({pct}%)");
        let _ = conn.execute(
            "UPDATE tcc_compliance_records SET notes = ?1, updated_at = CURRENT_TIMESTAMP
             WHERE tax_year = 2026 AND checklist_code = 'RECEIPTS_7YR'",
            params![note],
        );
    }

    // Refresh active fixed asset Capital Allowance for current year
    let cur_year = Local::now().year();
    let mut active_assets = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT id, purchase_date, purchase_cost_sen, initial_allowance_pct, annual_allowance_pct
                 FROM fixed_assets WHERE status = 'ACTIVE'",
            )
            .map_err(|e| e.to_string())?;
        let iter = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, f64>(3)?,
                    r.get::<_, f64>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in iter.filter_map(Result::ok) {
            active_assets.push(row);
        }
    }
    for (aid, pdate, cost, ia, aa) in active_assets {
        let py = NaiveDate::parse_from_str(&pdate, "%Y-%m-%d")
            .map(|d| d.year())
            .unwrap_or(cur_year);
        let (acc_ca, res_exp) = calculate_capital_allowance(cost, ia, aa, py, cur_year);
        let _ = conn.execute(
            "UPDATE fixed_assets SET accumulated_ca_sen = ?1, residual_exp_sen = ?2, updated_at = CURRENT_TIMESTAMP WHERE id = ?3",
            params![acc_ca, res_exp, aid],
        );
    }

    let message = format!(
        "DB OK ({}) • {} docs checked • {} PDF(s) synced • {} missing XLSX • {} untracked • {} receipts OK",
        if integrity_ok { "healthy" } else { "check!" },
        docs_rows.len(),
        pdfs_discovered,
        missing_xlsx,
        untracked_files,
        receipts_verified
    );

    let _ = conn.execute(
        "UPDATE background_jobs SET status = 'SUCCEEDED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![message, job_id],
    );
    sleep(Duration::from_millis(200)).await;
    emit_job(&app, job_id, "DB_SYNC", "SUCCEEDED", 100, "SQLITE_WAL", &message);

    Ok(SyncReport {
        integrity_ok,
        documents_checked: docs_rows.len(),
        pdfs_discovered,
        missing_xlsx,
        untracked_files,
        receipts_verified,
        receipts_missing,
        sequences_synced: true,
        message,
    })
}

// ============================================================================
// Phase 3: Cashflow Ledger, Fixed Assets (Schedule 3 CA) & TCC Tax Pack Export
// ============================================================================

#[derive(Deserialize, Clone)]
pub struct CreateCashflowInput {
    pub entry_date: String,
    pub flow_type: String,
    pub tax_category_code: String,
    pub document_id: Option<i64>,
    pub contact_id: Option<i64>,
    pub description: String,
    pub amount_sen: i64,
    pub payment_method: String,
    pub bank_reference: Option<String>,
    pub receipt_filename: Option<String>,
    pub receipt_base64: Option<String>,
    pub notes: Option<String>,
}

#[tauri::command]
pub fn create_cashflow_entry(input: CreateCashflowInput) -> Result<CashflowEntryRecord, String> {
    let desc = input.description.trim();
    if desc.is_empty() {
        return Err("Description is required.".to_string());
    }
    if input.amount_sen <= 0 {
        return Err("Amount must be greater than RM 0.00.".to_string());
    }
    let date_parsed = NaiveDate::parse_from_str(input.entry_date.trim(), "%Y-%m-%d")
        .map_err(|e| format!("Invalid date format (expected YYYY-MM-DD): {e}"))?;
    let tax_year = date_parsed.year() as i64;
    let flow = match input.flow_type.trim().to_uppercase().as_str() {
        "INFLOW" | "OUTFLOW" => input.flow_type.trim().to_uppercase(),
        _ => return Err("Flow type must be INFLOW or OUTFLOW.".to_string()),
    };

    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;

    let receipt_path = match (&input.receipt_filename, &input.receipt_base64) {
        (Some(fname), Some(b64)) if !fname.trim().is_empty() && !b64.trim().is_empty() => {
            Some(save_receipt_file(&ssm_root, tax_year, fname, b64)?)
        }
        _ => None,
    };

    let bank_ref = opt_trim(input.bank_reference);
    let notes = opt_trim(input.notes);
    let pm = input.payment_method.trim().to_uppercase();

    conn.execute(
        "INSERT INTO cashflow_entries (
            entry_date, tax_year, flow_type, tax_category_code, document_id, contact_id,
            description, amount_sen, payment_method, bank_reference, receipt_path, notes
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            input.entry_date.trim(),
            tax_year,
            flow,
            input.tax_category_code.trim(),
            input.document_id,
            input.contact_id,
            desc,
            input.amount_sen,
            pm,
            bank_ref,
            receipt_path,
            notes
        ],
    )
    .map_err(|e| format!("Failed to save cashflow entry: {e}"))?;

    let id = conn.last_insert_rowid();
    conn.query_row(
        "SELECT c.id, c.entry_date, c.tax_year, c.flow_type, c.tax_category_code,
                t.name, t.is_tax_allowable, t.form_b_section, c.document_id, d.doc_no,
                c.contact_id, ct.name, c.asset_id, c.description, c.amount_sen,
                c.payment_method, c.bank_reference, c.receipt_path, c.is_reconciled, c.notes
         FROM cashflow_entries c
         JOIN tax_categories t ON t.code = c.tax_category_code
         LEFT JOIN documents d ON d.id = c.document_id
         LEFT JOIN contacts ct ON ct.id = c.contact_id
         WHERE c.id = ?1",
        params![id],
        |r| {
            Ok(CashflowEntryRecord {
                id: r.get(0)?,
                entry_date: r.get(1)?,
                tax_year: r.get(2)?,
                flow_type: r.get(3)?,
                tax_category_code: r.get(4)?,
                tax_category_name: r.get(5)?,
                is_tax_allowable: r.get::<_, i64>(6)? != 0,
                form_b_section: r.get(7)?,
                document_id: r.get(8)?,
                doc_no: r.get(9)?,
                contact_id: r.get(10)?,
                contact_name: r.get(11)?,
                asset_id: r.get(12)?,
                description: r.get(13)?,
                amount_sen: r.get(14)?,
                payment_method: r.get(15)?,
                bank_reference: r.get(16)?,
                receipt_path: r.get(17)?,
                is_reconciled: r.get::<_, i64>(18)? != 0,
                notes: r.get(19)?,
            })
        },
    )
    .map_err(|e| format!("Failed to fetch created cashflow entry: {e}"))
}

#[tauri::command]
pub fn attach_cashflow_receipt(
    entry_id: i64,
    filename: String,
    file_base64: String,
) -> Result<String, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let tax_year: i64 = conn
        .query_row(
            "SELECT tax_year FROM cashflow_entries WHERE id = ?1",
            params![entry_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Cashflow entry not found: {e}"))?;
    let rel = save_receipt_file(&ssm_root, tax_year, &filename, &file_base64)?;
    conn.execute(
        "UPDATE cashflow_entries SET receipt_path = ?1 WHERE id = ?2",
        params![rel, entry_id],
    )
    .map_err(|e| format!("Failed to link receipt path: {e}"))?;
    Ok(rel)
}

#[tauri::command]
pub fn toggle_cashflow_reconciled(entry_id: i64, is_reconciled: bool) -> Result<(), String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    conn.execute(
        "UPDATE cashflow_entries SET is_reconciled = ?1 WHERE id = ?2",
        params![if is_reconciled { 1_i64 } else { 0_i64 }, entry_id],
    )
    .map_err(|e| format!("Failed to update reconciled flag: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn delete_cashflow_entry(entry_id: i64) -> Result<(), String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let changed = conn
        .execute("DELETE FROM cashflow_entries WHERE id = ?1", params![entry_id])
        .map_err(|e| format!("Failed to delete cashflow entry: {e}"))?;
    if changed == 0 {
        return Err("Cashflow entry not found.".to_string());
    }
    Ok(())
}

#[derive(Deserialize, Clone)]
pub struct CreateFixedAssetInput {
    pub asset_name: String,
    pub asset_class: String,
    pub purchase_date: String,
    pub purchase_cost_sen: i64,
    pub supplier_id: Option<i64>,
    pub lo_document_id: Option<i64>,
    pub serial_no: Option<String>,
    pub location: Option<String>,
    pub receipt_filename: Option<String>,
    pub receipt_base64: Option<String>,
    pub record_capex_cashflow: bool,
    pub notes: Option<String>,
}

#[tauri::command]
pub fn create_fixed_asset(input: CreateFixedAssetInput) -> Result<FixedAssetRecord, String> {
    let name = input.asset_name.trim();
    if name.is_empty() {
        return Err("Asset name is required.".to_string());
    }
    if input.purchase_cost_sen <= 0 {
        return Err("Purchase cost must be greater than RM 0.00.".to_string());
    }
    let pd = NaiveDate::parse_from_str(input.purchase_date.trim(), "%Y-%m-%d")
        .map_err(|e| format!("Invalid purchase date: {e}"))?;
    let (ia_pct, aa_pct) = schedule3_rates(input.asset_class.trim())?;
    let as_of_year = Local::now().year().max(pd.year());
    let (acc_ca, res_exp) =
        calculate_capital_allowance(input.purchase_cost_sen, ia_pct, aa_pct, pd.year(), as_of_year);

    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;

    let receipt_path = match (&input.receipt_filename, &input.receipt_base64) {
        (Some(fname), Some(b64)) if !fname.trim().is_empty() && !b64.trim().is_empty() => {
            Some(save_receipt_file(&ssm_root, pd.year() as i64, fname, b64)?)
        }
        _ => None,
    };

    let next_idx: i64 = conn
        .query_row("SELECT COALESCE(MAX(id), 0) + 1 FROM fixed_assets", [], |r| r.get(0))
        .unwrap_or(1);
    let doc_prefix: String = conn
        .query_row(
            "SELECT COALESCE(NULLIF(TRIM(doc_prefix), ''), 'COMP') FROM company_profile WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| "COMP".to_string());
    let asset_code = format!("AST-{doc_prefix}-{next_idx:04}");
    let serial_no = opt_trim(input.serial_no);
    let location = opt_trim(input.location);
    let notes = opt_trim(input.notes);

    conn.execute(
        "INSERT INTO fixed_assets (
            asset_code, asset_name, asset_class, purchase_date, purchase_cost_sen,
            supplier_id, lo_document_id, serial_no, location, initial_allowance_pct,
            annual_allowance_pct, accumulated_ca_sen, residual_exp_sen, status, receipt_path, notes
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'ACTIVE', ?14, ?15)",
        params![
            asset_code,
            name,
            input.asset_class.trim(),
            input.purchase_date.trim(),
            input.purchase_cost_sen,
            input.supplier_id,
            input.lo_document_id,
            serial_no,
            location,
            ia_pct,
            aa_pct,
            acc_ca,
            res_exp,
            receipt_path,
            notes
        ],
    )
    .map_err(|e| format!("Failed to save fixed asset: {e}"))?;

    let asset_id = conn.last_insert_rowid();

    if input.record_capex_cashflow {
        let desc = format!("Asset Purchase: {asset_code} — {name}");
        let _ = conn.execute(
            "INSERT INTO cashflow_entries (
                entry_date, tax_year, flow_type, tax_category_code, document_id,
                contact_id, asset_id, description, amount_sen, payment_method, receipt_path
             ) VALUES (?1, ?2, 'OUTFLOW', 'EXP_ASSET_CAPEX', ?3, ?4, ?5, ?6, ?7, 'BANK_TRANSFER', ?8)",
            params![
                input.purchase_date.trim(),
                pd.year() as i64,
                input.lo_document_id,
                input.supplier_id,
                asset_id,
                desc,
                input.purchase_cost_sen,
                receipt_path
            ],
        );
    }

    Ok(FixedAssetRecord {
        id: asset_id,
        asset_code,
        asset_name: name.to_string(),
        asset_class: input.asset_class.trim().to_string(),
        purchase_date: input.purchase_date.trim().to_string(),
        purchase_cost_sen: input.purchase_cost_sen,
        serial_no,
        location,
        initial_allowance_pct: ia_pct,
        annual_allowance_pct: aa_pct,
        accumulated_ca_sen: acc_ca,
        residual_exp_sen: res_exp,
        status: "ACTIVE".to_string(),
        disposal_date: None,
        disposal_proceeds_sen: None,
        disposal_reason: None,
        balancing_adj_sen: None,
        receipt_path,
    })
}

#[derive(Deserialize, Clone)]
pub struct DisposeFixedAssetInput {
    pub asset_id: i64,
    pub disposal_date: String,
    pub disposal_status: String, // "DISPOSED" or "WRITTEN_OFF"
    pub disposal_proceeds_sen: i64,
    pub disposal_reason: Option<String>,
    pub record_proceeds_cashflow: bool,
}

#[tauri::command]
pub fn dispose_fixed_asset(input: DisposeFixedAssetInput) -> Result<FixedAssetRecord, String> {
    let dd = NaiveDate::parse_from_str(input.disposal_date.trim(), "%Y-%m-%d")
        .map_err(|e| format!("Invalid disposal date: {e}"))?;
    let status = match input.disposal_status.trim().to_uppercase().as_str() {
        "DISPOSED" | "WRITTEN_OFF" => input.disposal_status.trim().to_uppercase(),
        _ => return Err("Disposal status must be DISPOSED or WRITTEN_OFF.".to_string()),
    };

    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;

    let (asset_code, asset_name, asset_class, purchase_date, cost, ia, aa, serial_no, location, receipt_path): (
        String, String, String, String, i64, f64, f64, Option<String>, Option<String>, Option<String>
    ) = conn
        .query_row(
            "SELECT asset_code, asset_name, asset_class, purchase_date, purchase_cost_sen,
                    initial_allowance_pct, annual_allowance_pct, serial_no, location, receipt_path
             FROM fixed_assets WHERE id = ?1",
            params![input.asset_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)),
        )
        .map_err(|e| format!("Fixed asset not found: {e}"))?;

    let py = NaiveDate::parse_from_str(&purchase_date, "%Y-%m-%d")
        .map(|d| d.year())
        .unwrap_or(dd.year());
    let (acc_ca, res_exp) = calculate_capital_allowance(cost, ia, aa, py, dd.year());
    let proceeds = if status == "WRITTEN_OFF" { 0 } else { input.disposal_proceeds_sen.max(0) };
    let bal_adj = calculate_balancing_adjustment(proceeds, res_exp, acc_ca);
    let reason = opt_trim(input.disposal_reason);

    conn.execute(
        "UPDATE fixed_assets
         SET status = ?1, accumulated_ca_sen = ?2, residual_exp_sen = ?3,
             disposal_date = ?4, disposal_proceeds_sen = ?5, disposal_reason = ?6,
             balancing_adj_sen = ?7, updated_at = CURRENT_TIMESTAMP
         WHERE id = ?8",
        params![status, acc_ca, res_exp, input.disposal_date.trim(), proceeds, reason, bal_adj, input.asset_id],
    )
    .map_err(|e| format!("Failed to update disposed asset: {e}"))?;

    if input.record_proceeds_cashflow && proceeds > 0 {
        let desc = format!("Asset Disposal Proceeds: {asset_code} — {asset_name}");
        let _ = conn.execute(
            "INSERT INTO cashflow_entries (
                entry_date, tax_year, flow_type, tax_category_code, asset_id,
                description, amount_sen, payment_method
             ) VALUES (?1, ?2, 'INFLOW', 'INC_OTHER', ?3, ?4, ?5, 'BANK_TRANSFER')",
            params![input.disposal_date.trim(), dd.year() as i64, input.asset_id, desc, proceeds],
        );
    }

    Ok(FixedAssetRecord {
        id: input.asset_id,
        asset_code,
        asset_name,
        asset_class,
        purchase_date,
        purchase_cost_sen: cost,
        serial_no,
        location,
        initial_allowance_pct: ia,
        annual_allowance_pct: aa,
        accumulated_ca_sen: acc_ca,
        residual_exp_sen: res_exp,
        status,
        disposal_date: Some(input.disposal_date.trim().to_string()),
        disposal_proceeds_sen: Some(proceeds),
        disposal_reason: reason,
        balancing_adj_sen: Some(bal_adj),
        receipt_path,
    })
}

#[tauri::command]
pub fn delete_fixed_asset(asset_id: i64) -> Result<(), String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let _ = conn.execute(
        "UPDATE cashflow_entries SET asset_id = NULL WHERE asset_id = ?1",
        params![asset_id],
    );
    let changed = conn
        .execute("DELETE FROM fixed_assets WHERE id = ?1", params![asset_id])
        .map_err(|e| format!("Failed to delete fixed asset: {e}"))?;
    if changed == 0 {
        return Err("Fixed asset not found.".to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn update_tcc_checklist_status(
    id: i64,
    status: String,
    notes: Option<String>,
) -> Result<(), String> {
    let st = match status.trim().to_uppercase().as_str() {
        "PENDING" | "IN_PROGRESS" | "COMPLIANT" | "OVERDUE" => status.trim().to_uppercase(),
        _ => return Err("Invalid TCC status.".to_string()),
    };
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    match opt_trim(notes) {
        Some(n) => {
            conn.execute(
                "UPDATE tcc_compliance_records SET status = ?1, notes = ?2, updated_at = CURRENT_TIMESTAMP WHERE id = ?3",
                params![st, n, id],
            )
        }
        None => {
            conn.execute(
                "UPDATE tcc_compliance_records SET status = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![st, id],
            )
        }
    }
    .map_err(|e| format!("Failed to update TCC checklist: {e}"))?;
    Ok(())
}

#[tauri::command]
pub async fn export_tcc_tax_pack(app: AppHandle, tax_year: i64) -> Result<String, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;

    conn.execute(
        "INSERT INTO background_jobs (job_type, status, progress_pct, accelerator, message)
         VALUES ('TCC_EXPORT', 'RUNNING', 25, 'RUST_CPU', ?1)",
        params![format!("Building LHDN TCC Tax Pack for YA {tax_year}...")],
    )
    .map_err(|e| format!("Failed to log TCC export job: {e}"))?;
    let job_id = conn.last_insert_rowid();
    emit_job(
        &app,
        job_id,
        "TCC_EXPORT",
        "RUNNING",
        30,
        "RUST_CPU",
        &format!("Compiling Form B P&L, Ledger, Assets & receipts for YA {tax_year}..."),
    );

    match build_tcc_tax_pack_zip(&ssm_root, &conn, tax_year) {
        Ok(rel_zip) => {
            let msg = format!("Exported TCC Tax Pack: {rel_zip}");
            let _ = conn.execute(
                "UPDATE background_jobs SET status = 'SUCCEEDED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![msg, job_id],
            );
            emit_job(&app, job_id, "TCC_EXPORT", "SUCCEEDED", 100, "RUST_CPU", &msg);
            Ok(rel_zip)
        }
        Err(err) => {
            let _ = conn.execute(
                "UPDATE background_jobs SET status = 'FAILED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![err, job_id],
            );
            emit_job(&app, job_id, "TCC_EXPORT", "FAILED", 100, "RUST_CPU", &err);
            Err(err)
        }
    }
}

// ============================================================================
// Phase 4: AI Settings (Local Lemonade Server, Agent Rating & Masked Token Key)
// ============================================================================

#[tauri::command]
pub fn get_ai_settings() -> Result<AiSettingsView, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    load_ai_settings(&conn)
}

#[tauri::command]
pub fn save_ai_settings(input: SaveAiSettingsInput) -> Result<AiSettingsView, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    store_ai_settings(&conn, &input)
}

#[tauri::command]
pub async fn probe_lemonade_server(endpoint: String) -> Result<LemonadeProbeResult, String> {
    if is_cuda_framework_active() {
        return Ok(probe_cuda_server(&endpoint).await);
    }
    Ok(run_lemonade_probe(&endpoint))
}

#[tauri::command]
pub async fn list_lemonade_models(endpoint: String) -> Result<Vec<LemonadeModelStatus>, String> {
    if is_cuda_framework_active() {
        return Ok(list_cuda_models(&endpoint).await);
    }
    list_lemonade_catalog(&endpoint).await
}

#[tauri::command]
pub async fn pull_lemonade_model(app: AppHandle, model_id: String) -> Result<String, String> {
    if is_cuda_framework_active() {
        return pull_cuda_model(&app, &model_id).await;
    }

    let mid_for_job = model_id.clone();
    let app_for_emit = app.clone();
    let _ = app.emit(
        "lemonade-model-progress",
        LemonadeModelProgressEvent {
            model_id: model_id.clone(),
            status: "DOWNLOADING".to_string(),
            progress_pct: 1,
            detail: format!("Queued download for {model_id}..."),
        },
    );

    let res = tauri::async_runtime::spawn_blocking(move || {
        pull_lemonade_model_cli(&mid_for_job, |pct, detail| {
            let _ = app_for_emit.emit(
                "lemonade-model-progress",
                LemonadeModelProgressEvent {
                    model_id: mid_for_job.clone(),
                    status: "DOWNLOADING".to_string(),
                    progress_pct: pct,
                    detail,
                },
            );
        })
    })
    .await
    .map_err(|e| format!("Download worker error: {e}"))?;

    match &res {
        Ok(msg) => {
            let _ = app.emit(
                "lemonade-model-progress",
                LemonadeModelProgressEvent {
                    model_id,
                    status: "SUCCEEDED".to_string(),
                    progress_pct: 100,
                    detail: msg.clone(),
                },
            );
        }
        Err(err) => {
            let _ = app.emit(
                "lemonade-model-progress",
                LemonadeModelProgressEvent {
                    model_id,
                    status: "FAILED".to_string(),
                    progress_pct: 0,
                    detail: err.clone(),
                },
            );
        }
    }

    res
}

#[tauri::command]
pub async fn delete_lemonade_model(model_id: String) -> Result<String, String> {
    if is_cuda_framework_active() {
        return tauri::async_runtime::spawn_blocking(move || delete_cuda_model(&model_id))
            .await
            .map_err(|e| format!("Delete worker error: {e}"))?;
    }
    tauri::async_runtime::spawn_blocking(move || delete_lemonade_model_cli(&model_id))
        .await
        .map_err(|e| format!("Delete worker error: {e}"))?
}

#[tauri::command]
pub async fn get_npu_status() -> Result<NpuStatusInfo, String> {
    let ssm_root = resolve_ssm_root();
    if is_cuda_framework_active() {
        return Ok(get_cuda_worker_as_npu_status(&ssm_root).await);
    }
    Ok(fetch_npu_status(&ssm_root).await)
}

#[tauri::command]
pub async fn test_npu_benchmark() -> Result<NpuBenchmarkResult, String> {
    let ssm_root = resolve_ssm_root();
    if is_cuda_framework_active() {
        return exec_cuda_worker_benchmark(&ssm_root).await;
    }
    exec_npu_benchmark(&ssm_root).await
}

#[tauri::command]
pub async fn suggest_cashflow_category(
    description: String,
    flow_type: Option<String>,
) -> Result<NpuCategorySuggestion, String> {
    let ssm_root = resolve_ssm_root();
    if is_cuda_framework_active() {
        return suggest_cashflow_category_cuda(&ssm_root, &description, flow_type.as_deref()).await;
    }
    suggest_cashflow_category_npu(&ssm_root, &description, flow_type.as_deref()).await
}

// ============================================================================
// Phase 4B: Business Analytics AI ChatBot & Compressed Chat Logs
// ============================================================================

#[tauri::command]
pub fn get_chat_history(session_id: String) -> Result<Vec<ChatMessageRecord>, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    load_chat_history(&conn, session_id.trim())
}

#[tauri::command]
pub async fn send_chat_prompt(
    app: AppHandle,
    session_id: String,
    prompt: String,
    language: String,
    engine_override: Option<String>,
) -> Result<ChatReplyResult, String> {
    let user_text = prompt.trim().to_string();
    if user_text.is_empty() {
        return Err("Prompt cannot be empty.".to_string());
    }
    let sid = if session_id.trim().is_empty() {
        "default".to_string()
    } else {
        session_id.trim().to_string()
    };
    let lang = if language.trim() == "ms" { "ms" } else { "en" };

    let ssm_root = resolve_ssm_root();
    let (
        active_engine,
        local_endpoint,
        local_agent_id,
        cloud_provider,
        cloud_model,
        api_token,
        bank_acct,
        sys_prompt,
        history,
        compressed_archive_path,
        ctx_value,
        rolling_summary,
        job_id,
    ) = {
        let conn = init_database(&ssm_root)?;
        let (ae, le, la, cp, cm, tok): (String, String, String, String, String, Option<String>) = conn
            .query_row(
                "SELECT active_engine, local_endpoint, local_agent_id, cloud_provider, cloud_model, api_token
                 FROM ai_settings WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .map_err(|e| format!("Failed to read AI settings: {e}"))?;
        let bank: Option<String> = conn
            .query_row(
                "SELECT bank_account_no FROM company_profile WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .ok();

        let eng = opt_trim(engine_override).unwrap_or(ae);
        let ctx_mode = if eng.contains("CLOUD_GEMINI") {
            "CLOUD_GEMINI"
        } else {
            &eng
        };
        let (sys, hist, arch) = prepare_chat_prompt(&ssm_root, &conn, &sid, lang, ctx_mode)?;
        let ctx_val = build_rule_based_context(&conn, ctx_mode)?;
        let roll_sum = hist
            .iter()
            .filter(|m| m.role == "summary")
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        conn.execute(
            "INSERT INTO background_jobs (job_type, status, progress_pct, accelerator, message)
             VALUES ('AI_ANALYSIS', 'RUNNING', 20, ?1, ?2)",
            params![eng, format!("Thinking via {eng} ({lang})...")],
        )
        .map_err(|e| format!("Failed to log AI chat job: {e}"))?;
        let jid = conn.last_insert_rowid();
        (eng, le, la, cp, cm, tok, bank, sys, hist, arch, ctx_val, roll_sum, jid)
    };

    let chain: Vec<String> = active_engine
        .split('+')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let chain = if chain.is_empty() {
        vec!["IGPU_780M".to_string()]
    } else {
        chain
    };

    let cuda_active = is_cuda_framework_active();
    let needs_local_llm = chain
        .iter()
        .any(|e| e != "CLOUD_GEMINI" && e != "NPU_XDNA1");

    let local_endpoint = if cuda_active && needs_local_llm {
        emit_job(
            &app,
            job_id,
            "AI_ANALYSIS",
            "RUNNING",
            35,
            &active_engine,
            "Preparing local CUDA llama-server...",
        );
        match resolve_live_cuda_chat_endpoint(&app, &ssm_root, &local_endpoint, &local_agent_id)
            .await
        {
            Ok(ep) => ep,
            Err(err) => {
                if let Ok(c) = init_database(&ssm_root) {
                    let _ = c.execute(
                        "UPDATE background_jobs SET status = 'FAILED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
                        params![err, job_id],
                    );
                }
                emit_job(&app, job_id, "AI_ANALYSIS", "FAILED", 100, &active_engine, &err);
                return Err(err);
            }
        }
    } else {
        local_endpoint
    };

    emit_job(
        &app,
        job_id,
        "AI_ANALYSIS",
        "RUNNING",
        45,
        &active_engine,
        &format!("Running pipeline: {}...", chain.join(" → ")),
    );

    let llm_result: Result<(String, String), String> = if chain.len() == 1 {
        // Standalone single-runtime mode
        if chain[0] == "NPU_XDNA1" {
            if cuda_active {
                answer_via_cuda_worker_engine(&ssm_root, ctx_value, &user_text, lang).await
            } else if smollm2_model_ready(&ssm_root) {
                let delib_opt = deliberate_npu_only(&ssm_root, &user_text).await.ok();
                let filter_ms = delib_opt.as_ref().map(|d| d.latency_ms).unwrap_or(0.0);
                let activated_count = delib_opt
                    .as_ref()
                    .map(|d| d.activated_intents.len())
                    .unwrap_or(0);
                let is_deep = delib_opt
                    .as_ref()
                    .map(|d| d.mode == "deep")
                    .unwrap_or(false);

                if is_deep && delib_opt.is_some() {
                    let delib = delib_opt.as_ref().unwrap();
                    let reply = synthesize_deliberative_npu_reply(delib, &user_text, lang, &ctx_value);
                    Ok((reply, "VitisAI XDNA 1 NPU • Deterministic Deep Synthesis".to_string()))
                } else {
                    let fact_sheet = format_compact_sqlite_fact_sheet(&ctx_value);
                    let lang_rule = if lang == "ms" {
                        "Reply in Malay with English technical terms in brackets ( )."
                    } else {
                        "Reply directly in concise English."
                    };
                    let compact_sys = format!(
                        "You are FerroDesk's offline financial assistant. Use ONLY the exact RM numbers from LIVE SQLITE DATA below. Answer directly right away (NEVER say 'I am ready to assist' or ask follow-up questions). {lang_rule}\n\nLIVE SQLITE DATA:\n{fact_sheet}"
                    );
                    match generate_via_smollm2_npu(&ssm_root, &compact_sys, &user_text, 220).await {
                        Ok(gen) => {
                            let hw = if gen.npu_hardware_active {
                                "XDNA 1 NPU (VitisAI EP)"
                            } else {
                                "CPU Fallback (0% GPU)"
                            };
                            let thought = format!(
                                "<npu_thought>\nSmolLM2-135M-Instruct • {hw} • Grounded Quick Reply • {} tokens • {:.1} tok/s • {} NPU dispatches • 0% GPU\nFilter Pass: {:.1} ms ({} dims) | Gen Time: {:.0} ms | Provider: `{}`\n</npu_thought>",
                                gen.tokens_generated,
                                gen.tokens_per_sec,
                                gen.npu_dispatches,
                                filter_ms,
                                activated_count,
                                gen.latency_ms,
                                gen.provider
                            );
                            Ok((
                                format!("{thought}\n\n{}", gen.reply),
                                gen.model_id,
                            ))
                        }
                        Err(_err) => {
                            answer_via_npu_engine(&ssm_root, ctx_value, &user_text, lang).await
                        }
                    }
                }
            } else {
                answer_via_npu_engine(&ssm_root, ctx_value, &user_text, lang).await
            }
        } else {
            call_llm(
                &chain[0],
                &local_endpoint,
                &local_agent_id,
                &cloud_provider,
                &cloud_model,
                api_token.as_deref(),
                &sys_prompt,
                &history,
                &user_text,
            )
            .await
        }
    } else if chain.len() >= 3
        || (chain.iter().any(|e| e == "CLOUD_GEMINI")
            && chain.iter().any(|e| e == "NPU_XDNA1")
            && chain.iter().any(|e| e == "IGPU_780M"))
    {
        // Full 3-engine Hybrid: 1st NPU Filter → Main Cloud Internet → 2nd iGPU Decoder
        let mut trace_lines = Vec::new();
        let mut activated_intents: Vec<String> = Vec::new();
        let mut npu_ms = 0.0;

        let delib_res = if cuda_active {
            deliberate_cuda(&ssm_root, &user_text).await
        } else {
            deliberate_npu_only(&ssm_root, &user_text).await
        };
        match delib_res {
            Ok(delib) => {
                npu_ms = delib.latency_ms;
                activated_intents = delib.activated_intents.iter().map(|a| a.intent.clone()).collect();
                let hw = if cuda_active {
                    "NVIDIA CUDA Worker"
                } else if delib.npu_hardware_active {
                    "XDNA 1 NPU"
                } else {
                    "ONNX INT8 CPU"
                };
                trace_lines.push(format!(
                    "Stage 1 (Filter • {hw}): `{}` dims ({}) in {:.1} ms",
                    activated_intents.len(),
                    activated_intents.join(", "),
                    npu_ms
                ));
            }
            Err(e) => {
                trace_lines.push(format!("Stage 1 (Filter • NPU skipped): {e}"));
            }
        }

        let filtered_sys = build_filtered_system_prompt(
            &ssm_root,
            lang,
            &ctx_value,
            &rolling_summary,
            &activated_intents,
            Some("You are the MAIN internet-grounded researcher in a 3-engine pipeline. Answer accurately using live web search when needed and cite key numbers plainly so the local iGPU decoder can refine the presentation."),
        );

        let cloud_res = call_llm(
            "CLOUD_GEMINI",
            &local_endpoint,
            &local_agent_id,
            &cloud_provider,
            &cloud_model,
            api_token.as_deref(),
            &filtered_sys,
            &history,
            &user_text,
        )
        .await;

        match cloud_res {
            Ok((cloud_reply, cloud_used)) => {
                trace_lines.push(format!("Stage 2 (Main • Cloud Internet): `{cloud_used}` grounded answer ready"));
                let decoder_sys = if lang == "ms" {
                    "Anda ialah PENYAHKOD tempatan (local iGPU decoder). Perhalusi dan susun semula fakta yang disahkan daripada Cloud di bawah dalam Bahasa Melayu yang jelas (sertakan istilah teknikal Bahasa Inggeris dalam kurungan). JANGAN reka fakta atau ubah nombor."
                } else {
                    "You are the local iGPU DECODER in a 3-engine hybrid pipeline. Refine and present the verified Cloud facts below into clear, structured Markdown tailored to the user's exact request (e.g., respect YES/NO or formatting constraints). Do NOT invent new numbers or facts."
                };
                let decoder_prompt = format!(
                    "User question: {user_text}\n\nVerified Cloud research to decode:\n{}",
                    strip_npu_thought_block(&cloud_reply)
                );
                match call_llm(
                    "IGPU_780M",
                    &local_endpoint,
                    &local_agent_id,
                    &cloud_provider,
                    &cloud_model,
                    api_token.as_deref(),
                    decoder_sys,
                    &[],
                    &decoder_prompt,
                )
                .await
                {
                    Ok((decoded, igpu_used)) => {
                        trace_lines.push(format!("Stage 3 (Decoder • Local iGPU): `{igpu_used}` formatted final answer"));
                        let header = format!(
                            "Hybrid Pipeline: 1st NPU Filter ({npu_ms:.1} ms) → Main Cloud → 2nd iGPU Decoder"
                        );
                        let thought = format!("<npu_thought>\n{header}\n{}\n</npu_thought>", trace_lines.join("\n"));
                        Ok((
                            format!("{thought}\n\n{decoded}"),
                            format!("Cloud ({cloud_used}) + NPU + iGPU ({igpu_used})"),
                        ))
                    }
                    Err(igpu_err) => {
                        trace_lines.push(format!("Stage 3 (Decoder • iGPU offline, returning Cloud directly): {igpu_err}"));
                        let header = format!(
                            "Hybrid Pipeline: 1st NPU Filter ({npu_ms:.1} ms) → Main Cloud (iGPU unavailable)"
                        );
                        let thought = format!("<npu_thought>\n{header}\n{}\n</npu_thought>", trace_lines.join("\n"));
                        Ok((
                            format!("{thought}\n\n{cloud_reply}"),
                            format!("Cloud ({cloud_used}) + NPU Filter"),
                        ))
                    }
                }
            }
            Err(cloud_err) => {
                trace_lines.push(format!("Stage 2 (Main • Cloud failed, falling back to Local iGPU): {cloud_err}"));
                let igpu_fallback = call_llm(
                    "IGPU_780M",
                    &local_endpoint,
                    &local_agent_id,
                    &cloud_provider,
                    &cloud_model,
                    api_token.as_deref(),
                    &filtered_sys,
                    &history,
                    &user_text,
                )
                .await;
                igpu_fallback.map(|(reply, igpu_used)| {
                    let header = format!(
                        "Hybrid Pipeline: 1st NPU Filter ({npu_ms:.1} ms) → Cloud Fallback → iGPU ({igpu_used})"
                    );
                    let thought = format!("<npu_thought>\n{header}\n{}\n</npu_thought>", trace_lines.join("\n"));
                    (format!("{thought}\n\n{reply}"), format!("NPU Filter + iGPU ({igpu_used})"))
                })
            }
        }
    } else if chain[0] == "NPU_XDNA1" {
        // 2-Engine Hybrid: NPU (1st Filter) → Active Generative Agent (iGPU or Cloud)
        let target_engine = &chain[1];
        let mut trace_lines = Vec::new();
        let mut activated_intents: Vec<String> = Vec::new();
        let mut npu_ms = 0.0;

        let delib_res = if cuda_active {
            deliberate_cuda(&ssm_root, &user_text).await
        } else {
            deliberate_npu_only(&ssm_root, &user_text).await
        };
        match delib_res {
            Ok(delib) => {
                npu_ms = delib.latency_ms;
                activated_intents = delib.activated_intents.iter().map(|a| a.intent.clone()).collect();
                let hw = if cuda_active {
                    "NVIDIA CUDA Worker"
                } else if delib.npu_hardware_active {
                    "XDNA 1 NPU"
                } else {
                    "ONNX INT8 CPU"
                };
                trace_lines.push(format!(
                    "Stage 1 (Filter • {hw}): `{}` dims ({}) in {:.1} ms",
                    activated_intents.len(),
                    activated_intents.join(", "),
                    npu_ms
                ));
                for (idx, tr) in delib.clause_trace.iter().enumerate() {
                    trace_lines.push(format!(
                        "Clause {}: \"{}\" → `{}` ({}%)",
                        idx + 1,
                        tr.clause,
                        tr.intent,
                        (tr.confidence * 100.0).round() as i64
                    ));
                }
            }
            Err(e) => {
                trace_lines.push(format!("Stage 1 (Filter • NPU offline, using full brief): {e}"));
            }
        }

        let filtered_sys = build_filtered_system_prompt(
            &ssm_root,
            lang,
            &ctx_value,
            &rolling_summary,
            &activated_intents,
            Some("An NPU semantic filter pre-selected only the relevant SQLite business data above. ALWAYS answer the user's actual question directly in natural language (even if it is general knowledge, technical definitions, or YES/NO)."),
        );

        let gen_res = call_llm(
            target_engine,
            &local_endpoint,
            &local_agent_id,
            &cloud_provider,
            &cloud_model,
            api_token.as_deref(),
            &filtered_sys,
            &history,
            &user_text,
        )
        .await;

        gen_res.map(|(reply, model_used)| {
            trace_lines.push(format!("Stage 2 (Active Agent • {target_engine}): `{model_used}` generated final answer"));
            let header = format!(
                "Hybrid Pipeline: 1st NPU Filter ({npu_ms:.1} ms, {} dims) → 2nd {model_used}",
                activated_intents.len()
            );
            let thought = format!("<npu_thought>\n{header}\n{}\n</npu_thought>", trace_lines.join("\n"));
            (
                format!("{thought}\n\n{reply}"),
                format!("NPU Filter + {model_used}"),
            )
        })
    } else {
        // 2-Engine Priority Failover: chain[0] (1st Priority) → fallback chain[1] (2nd Priority)
        let first_eng = &chain[0];
        let second_eng = &chain[1];
        let first_res = call_llm(
            first_eng,
            &local_endpoint,
            &local_agent_id,
            &cloud_provider,
            &cloud_model,
            api_token.as_deref(),
            &sys_prompt,
            &history,
            &user_text,
        )
        .await;

        match first_res {
            Ok((reply, model_used)) => Ok((reply, format!("{model_used} (1st prio)"))),
            Err(first_err) => {
                let second_res = if second_eng == "NPU_XDNA1" {
                    if cuda_active {
                        answer_via_cuda_worker_engine(&ssm_root, ctx_value, &user_text, lang).await
                    } else {
                        answer_via_npu_engine(&ssm_root, ctx_value, &user_text, lang).await
                    }
                } else {
                    call_llm(
                        second_eng,
                        &local_endpoint,
                        &local_agent_id,
                        &cloud_provider,
                        &cloud_model,
                        api_token.as_deref(),
                        &sys_prompt,
                        &history,
                        &user_text,
                    )
                    .await
                };
                second_res.map(|(reply, model_used)| {
                    let thought = format!(
                        "<npu_thought>\nFailover Pipeline: 1st `{first_eng}` unavailable → 2nd `{second_eng}` answered\nReason: {first_err}\n</npu_thought>"
                    );
                    (
                        format!("{thought}\n\n{reply}"),
                        format!("{model_used} (2nd fallback)"),
                    )
                })
            }
        }
    };

    let (raw_reply, model_used) = match llm_result {
        Ok(res) => res,
        Err(err) => {
            if let Ok(c) = init_database(&ssm_root) {
                let _ = c.execute(
                    "UPDATE background_jobs SET status = 'FAILED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
                    params![err, job_id],
                );
            }
            emit_job(&app, job_id, "AI_ANALYSIS", "FAILED", 100, &active_engine, &err);
            return Err(err);
        }
    };

    let safe_reply = redact_sensitive_text(&raw_reply, api_token.as_deref(), bank_acct.as_deref());
    let conn = init_database(&ssm_root)?;

    conn.execute(
        "INSERT INTO chat_messages (session_id, role, language, content, engine_used)
         VALUES (?1, 'user', ?2, ?3, ?4)",
        params![sid, lang, user_text, active_engine],
    )
    .map_err(|e| e.to_string())?;
    let user_id = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO chat_messages (session_id, role, language, content, engine_used)
         VALUES (?1, 'assistant', ?2, ?3, ?4)",
        params![sid, lang, safe_reply, model_used],
    )
    .map_err(|e| e.to_string())?;
    let asst_id = conn.last_insert_rowid();

    let done_msg = format!("AI reply ready ({model_used})");
    let _ = conn.execute(
        "UPDATE background_jobs SET status = 'SUCCEEDED', progress_pct = 100, message = ?1, finished_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![done_msg, job_id],
    );
    emit_job(&app, job_id, "AI_ANALYSIS", "SUCCEEDED", 100, &active_engine, &done_msg);

    let fetch_one = |id: i64| -> Result<ChatMessageRecord, String> {
        conn.query_row(
            "SELECT id, session_id, role, language, content, engine_used, created_at
             FROM chat_messages WHERE id = ?1",
            params![id],
            |r| {
                Ok(ChatMessageRecord {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    role: r.get(2)?,
                    language: r.get(3)?,
                    content: r.get(4)?,
                    engine_used: r.get(5)?,
                    created_at: r.get(6)?,
                })
            },
        )
        .map_err(|e| e.to_string())
    };

    Ok(ChatReplyResult {
        user_message: fetch_one(user_id)?,
        assistant_message: fetch_one(asst_id)?,
        model_used,
        compressed_archive_path,
    })
}

#[tauri::command]
pub fn archive_and_reset_chat(session_id: String) -> Result<String, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let sid = if session_id.trim().is_empty() { "default" } else { session_id.trim() };
    archive_chat_session(&ssm_root, &conn, sid)
}

#[tauri::command]
pub fn list_chat_log_archives() -> Result<Vec<ChatArchiveInfo>, String> {
    let ssm_root = resolve_ssm_root();
    Ok(list_chat_archives(&ssm_root))
}

#[tauri::command]
pub fn clear_chat_history(session_id: String) -> Result<usize, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let sid = if session_id.trim().is_empty() {
        "default"
    } else {
        session_id.trim()
    };
    clear_chat_session(&conn, sid)
}

// ============================================================================
// Phase 2 — Workspace Bootstrap, Hardware/AI Probing, Company Setup & XLSX Studio
// ============================================================================

#[tauri::command]
pub fn get_bootstrap_status() -> Result<BootstrapStatus, String> {
    fetch_bootstrap_status()
}

#[tauri::command]
pub fn set_workspace_root(path: String) -> Result<BootstrapStatus, String> {
    update_workspace_root(path)
}

#[tauri::command]
pub fn set_active_ai_framework(framework: String) -> Result<BootstrapStatus, String> {
    update_active_ai_framework(framework)
}

#[tauri::command]
pub async fn get_cuda_runtime_status() -> Result<CudaRuntimeStatus, String> {
    let ssm_root = resolve_ssm_root();
    Ok(fetch_cuda_runtime_status(&ssm_root).await)
}

#[tauri::command]
pub async fn ensure_cuda_llama_server_binary(app: AppHandle) -> Result<String, String> {
    install_cuda_llama_server(&app).await
}

#[tauri::command]
pub async fn start_cuda_llama_server(
    app: AppHandle,
    model_id: String,
) -> Result<CudaRuntimeStatus, String> {
    let ssm_root = resolve_ssm_root();
    launch_cuda_llama_server(&app, &ssm_root, &model_id).await
}

#[tauri::command]
pub async fn stop_cuda_llama_server() -> Result<CudaRuntimeStatus, String> {
    let ssm_root = resolve_ssm_root();
    halt_cuda_llama_server(&ssm_root).await
}

#[tauri::command]
pub async fn run_cuda_worker_benchmark() -> Result<NpuBenchmarkResult, String> {
    let ssm_root = resolve_ssm_root();
    exec_cuda_worker_benchmark(&ssm_root).await
}

#[tauri::command]
pub fn restore_existing_workspace(source_path: String) -> Result<BootstrapStatus, String> {
    run_restore_workspace(source_path)
}

#[tauri::command]
pub async fn detect_system_hardware() -> Result<SystemHardwareReport, String> {
    tauri::async_runtime::spawn_blocking(probe_system_hardware)
        .await
        .map_err(|e| format!("Hardware probe task failed: {e}"))
}

#[tauri::command]
pub async fn detect_hardware_summary() -> Result<DetectedHardware, String> {
    tauri::async_runtime::spawn_blocking(probe_detected_hardware)
        .await
        .map_err(|e| format!("Hardware summary probe task failed: {e}"))
}

#[tauri::command]
pub fn get_compiled_ai_frameworks() -> Vec<String> {
    compiled_frameworks()
        .into_iter()
        .map(|s| s.to_string())
        .collect()
}

#[tauri::command]
pub async fn probe_ai_framework(
    framework: String,
    endpoint: Option<String>,
) -> Result<FrameworkProbeResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run_ai_framework_probe(&framework, endpoint.as_deref())
    })
    .await
    .map_err(|e| format!("AI framework probe task failed: {e}"))
}

#[tauri::command]
pub fn get_company_profile() -> Result<CompanyProfileDto, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    get_company_profile_inner(&conn)
}

#[tauri::command]
pub fn save_company_setup(input: SaveCompanySetupInput) -> Result<CompanyProfileDto, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    save_company_setup_inner(&ssm_root, &conn, &input)
}

#[tauri::command]
pub fn upload_company_logo(
    filename: String,
    base64_data: Option<String>,
    base64_bytes: Option<String>,
    slot: Option<String>,
) -> Result<CompanyLogoResult, String> {
    let payload = base64_data
        .or(base64_bytes)
        .ok_or_else(|| "Missing base64 logo payload.".to_string())?;
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    upload_company_logo_variant_inner(&ssm_root, &conn, &filename, &payload, slot.as_deref())
}

#[tauri::command]
pub fn remove_company_logo(slot: Option<String>) -> Result<CompanyLogoResult, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    remove_company_logo_variant_inner(&ssm_root, &conn, slot.as_deref())
}

#[tauri::command]
pub fn get_company_logos() -> Result<CompanyLogoResult, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    get_company_logos_inner(&ssm_root, &conn)
}

#[tauri::command]
pub fn get_company_logo_data_url() -> Result<Option<String>, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    get_company_logo_data_url_inner(&ssm_root, &conn)
}

#[tauri::command]
pub fn list_xlsx_files() -> Result<Vec<XlsxFileEntry>, String> {
    let ssm_root = resolve_ssm_root();
    list_xlsx_files_inner(&ssm_root)
}

#[tauri::command]
pub fn read_xlsx_workbook(rel_path: String) -> Result<XlsxWorkbookData, String> {
    let ssm_root = resolve_ssm_root();
    read_xlsx_workbook_inner(&ssm_root, &rel_path)
}

#[tauri::command]
pub fn save_xlsx_edits(
    rel_path: String,
    edits: Vec<XlsxCellEdit>,
) -> Result<XlsxSaveResult, String> {
    let ssm_root = resolve_ssm_root();
    save_xlsx_edits_inner(&ssm_root, &rel_path, &edits)
}

#[tauri::command]
pub fn create_xlsx_file(
    folder: String,
    filename: String,
    copy_from_rel_path: Option<String>,
) -> Result<XlsxFileEntry, String> {
    let ssm_root = resolve_ssm_root();
    create_xlsx_file_inner(&ssm_root, &folder, &filename, copy_from_rel_path.as_deref())
}

#[tauri::command]
pub fn import_xlsx_file(
    folder: String,
    filename: String,
    base64_data: Option<String>,
    base64_bytes: Option<String>,
) -> Result<XlsxFileEntry, String> {
    let payload = base64_data
        .or(base64_bytes)
        .ok_or_else(|| "Missing base64 workbook payload.".to_string())?;
    let ssm_root = resolve_ssm_root();
    import_xlsx_file_inner(&ssm_root, &folder, &filename, &payload)
}

#[tauri::command]
pub fn sync_xlsx_to_database(rel_path: String) -> Result<XlsxSyncResult, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    sync_xlsx_to_database_inner(&ssm_root, &conn, &rel_path)
}

#[tauri::command]
pub fn add_xlsx_sheet(
    rel_path: String,
    sheet_name: Option<String>,
) -> Result<XlsxWorkbookData, String> {
    let ssm_root = resolve_ssm_root();
    add_xlsx_sheet_inner(&ssm_root, &rel_path, sheet_name.as_deref())
}

#[tauri::command]
pub fn save_xlsx_images(
    rel_path: String,
    images: Vec<crate::xlsx_studio::XlsxImageSaveItem>,
) -> Result<XlsxSaveResult, String> {
    let ssm_root = resolve_ssm_root();
    crate::xlsx_studio::save_xlsx_images_inner(&ssm_root, &rel_path, &images)
}

/* ============================================================================
   External URL Opener (Strict https:// Allowlist)
   ============================================================================ */

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("Only http/https external URLs are permitted.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", trimmed])
            .spawn()
            .map_err(|e| format!("Failed to open URL in browser: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = trimmed;
        Err("Opening external URLs is configured for Windows desktop.".to_string())
    }
}

/* ============================================================================
   GridCraft Calculation Engine Commands
   ============================================================================ */

#[tauri::command]
pub fn gridcraft_get_meta() -> GridCraftMeta {
    gridcraft_meta_inner()
}

#[tauri::command]
pub fn gridcraft_evaluate_workbook(
    workbook: crate::xlsx_studio::XlsxWorkbookData,
    edits: Vec<XlsxCellEdit>,
) -> EvaluatedWorkbookResult {
    gridcraft_eval_inner(&workbook, &edits)
}

#[tauri::command]
pub fn gridcraft_fill_down(req: FillRangeRequest) -> Vec<XlsxCellEdit> {
    gridcraft_fill_inner(&req)
}

/* ============================================================================
   Expense Claims & Auto claim_form.pdf Tally Commands
   ============================================================================ */

#[tauri::command]
pub fn ensure_claim_template() -> Result<String, String> {
    let ssm_root = resolve_ssm_root();
    let path = ensure_claim_template_exists(&ssm_root)?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn list_expense_claims() -> Result<Vec<ExpenseClaimRecord>, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    list_claims_inner(&conn)
}

#[tauri::command]
pub fn get_expense_claim_detail(claim_id: i64) -> Result<ExpenseClaimDetail, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    get_claim_detail_inner(&conn, claim_id)
}

#[tauri::command]
pub fn scan_claim_pdfs() -> Result<ClaimScanSummary, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    scan_submitted_claim_pdfs(&ssm_root, &conn)
}

#[tauri::command]
pub fn submit_claim_pdf(
    filename: String,
    base64_data: String,
) -> Result<ExpenseClaimDetail, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    submit_claim_pdf_bytes(&ssm_root, &conn, &filename, &base64_data)
}

#[tauri::command]
pub fn create_expense_claim(input: CreateClaimInput) -> Result<ExpenseClaimDetail, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    let detail = create_claim_inner(&conn, &input)?;
    sync_claim_to_documents(&conn, &ssm_root, detail.claim.id, true)?;
    get_claim_detail_inner(&conn, detail.claim.id)
}

#[tauri::command]
pub fn approve_expense_claim(
    claim_id: i64,
    approved_by: String,
    payment_method: String,
    bank_reference: Option<String>,
) -> Result<ExpenseClaimDetail, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    approve_and_reimburse_claim(
        &conn,
        claim_id,
        &approved_by,
        &payment_method,
        bank_reference.as_deref(),
    )
}

#[tauri::command]
pub fn delete_expense_claim(claim_id: i64) -> Result<(), String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    delete_claim_inner(&conn, claim_id)
}

/* ============================================================================
   Warehouse / Stock Inventory Commands
   ============================================================================ */

#[tauri::command]
pub fn list_inventory_items() -> Result<Vec<InventoryItemRecord>, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    list_inv_inner(&conn)
}

#[tauri::command]
pub fn get_warehouse_summary() -> Result<WarehouseSummary, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    get_warehouse_summary_inner(&conn)
}

#[tauri::command]
pub fn get_inventory_item_detail(item_id: i64) -> Result<InventoryItemDetail, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    get_inv_detail_inner(&conn, item_id)
}

#[tauri::command]
pub fn save_inventory_item(input: SaveInventoryItemInput) -> Result<InventoryItemDetail, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    save_inv_inner(&ssm_root, &conn, &input)
}

#[tauri::command]
pub fn record_stock_movement(input: StockMovementInput) -> Result<InventoryItemDetail, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    record_mov_inner(&conn, &input)
}

#[tauri::command]
pub fn upload_inventory_image(
    item_id: i64,
    filename: String,
    base64_data: String,
) -> Result<InventoryItemRecord, String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    upload_inv_img_inner(&ssm_root, &conn, item_id, &filename, &base64_data)
}

#[tauri::command]
pub fn get_inventory_image_data_url(rel_path: String) -> Result<Option<String>, String> {
    let ssm_root = resolve_ssm_root();
    get_inv_img_inner(&ssm_root, &rel_path)
}

#[tauri::command]
pub fn delete_inventory_item(item_id: i64) -> Result<(), String> {
    let ssm_root = resolve_ssm_root();
    let conn = init_database(&ssm_root)?;
    delete_inv_inner(&conn, item_id)
}

#[tauri::command]
pub fn restore_missing_templates() -> Result<Vec<String>, String> {
    let ssm_root = resolve_ssm_root();
    let restored = crate::workspace::ensure_all_master_templates(&ssm_root)?;
    let conn = init_database(&ssm_root)?;
    if crate::company::is_setup_completed(&conn) {
        let _ = crate::company::sync_all_templates_company_and_logos(&ssm_root, &conn, false);
    }
    Ok(restored)
}
