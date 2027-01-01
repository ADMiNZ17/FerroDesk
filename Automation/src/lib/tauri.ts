import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ActivityState,
  AiSettingsView,
  BackgroundJobRecord,
  BootstrapStatus,
  CashflowEntryRecord,
  ChatArchiveInfo,
  ChatMessageRecord,
  ChatReplyResult,
  CompanyLogoResult,
  CompanyProfile,
  ContactInput,
  ContactRecord,
  CreateCashflowInput,
  CreateFilingInput,
  CreateFixedAssetInput,
  CudaRuntimeStatus,
  DashboardSnapshot,
  DisposeFixedAssetInput,
  DocNoAvailability,
  DocType,
  DocumentDetail,
  DocumentSummary,
  FixedAssetRecord,
  FrameworkProbeResult,
  HumanVerificationTelemetry,
  JobProgressEvent,
  LemonadeModelProgressEvent,
  LemonadeModelStatus,
  LemonadeProbeResult,
  LocalAgentProfile,
  NpuBenchmarkResult,
  NpuCategorySuggestion,
  NpuStatusInfo,
  SaveAiSettingsInput,
  SaveCompanySetupInput,
  StatusUpdateResult,
  SyncReport,
  SystemHardwareReport,
  WorkspaceStatus,
  XlsxCellEdit,
  XlsxFileEntry,
  XlsxImageSaveItem,
  XlsxSaveResult,
  XlsxSyncResult,
  XlsxWorkbookData,
} from "../types/app";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function formatRM(sen: number): string {
  const rm = sen / 100;
  return `RM ${rm.toLocaleString("en-MY", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })}`;
}

export function mapJobToActivityState(
  jobType: string,
  accelerator: string
): ActivityState {
  if (jobType === "EXCEL_GEN" || jobType === "PDF_EXPORT" || jobType === "TCC_EXPORT") {
    return "documentGenerating";
  }
  if (jobType === "DB_BACKUP" || jobType === "DB_SYNC") {
    return "databaseSyncOrBackup";
  }
  if (accelerator.toUpperCase().includes("CLOUD")) {
    return "aiRunningCloud";
  }
  return "aiRunningLocal";
}

const MOCK_WORKSPACE_STATUS: WorkspaceStatus = {
  ssm_root: "C:\\Program Files\\FerroDesk\\Workspace",
  database_path: "C:\\Program Files\\FerroDesk\\Workspace\\Database\\workspace.db",
  database_exists: true,
  database_size_bytes: 98304,
  database_mode: "SQLite WAL • Local (Browser Preview)",
  templates_linked_count: 5,
  templates_total_count: 5,
  templates: [
    {
      code: "QT",
      label: "Quotation",
      filename: "Quotation_Template.xlsx",
      prefix: "QT-COMP-",
      default_offset_days: 30,
      exists: true,
      size_bytes: 48200,
      output_dir: "../Quatation",
    },
    {
      code: "INV",
      label: "Invoice",
      filename: "Invoice_Template.xlsx",
      prefix: "INV-COMP-",
      default_offset_days: 30,
      exists: true,
      size_bytes: 48400,
      output_dir: "../Invoice",
    },
    {
      code: "LO",
      label: "Local Order",
      filename: "Local_Order_Template.xlsx",
      prefix: "LO-COMP-",
      default_offset_days: 14,
      exists: true,
      size_bytes: 48100,
      output_dir: "../Local Order",
    },
    {
      code: "SO_ITEMIZED",
      label: "Service Order — Itemized",
      filename: "Service_Order_Itemized_Template.xlsx",
      prefix: "SO-COMP-",
      default_offset_days: 7,
      exists: true,
      size_bytes: 48600,
      output_dir: "../Service Order",
    },
    {
      code: "SO_PACKAGE",
      label: "Service Order — Package",
      filename: "Service_Order_Package_Template.xlsx",
      prefix: "SO-COMP-",
      default_offset_days: 7,
      exists: true,
      size_bytes: 48550,
      output_dir: "../Service Order",
    },
  ],
  output_folders: [
    { label: "Quatation", relative_path: "../Quatation", exists: true, file_count: 1 },
    { label: "Invoice", relative_path: "../Invoice", exists: true, file_count: 1 },
    { label: "Local Order", relative_path: "../Local Order", exists: true, file_count: 0 },
    { label: "Service Order", relative_path: "../Service Order", exists: true, file_count: 0 },
  ],
  hardware: {
    cpu: "Multi-Core x64 Processor (Preview)",
    igpu: "Integrated Graphics Adapter (Preview)",
    npu: "Optional NPU Accelerator",
    os: "Windows 11 x64",
    rust_backend: "FerroDesk • Tauri v2 • Rust SQLite WAL",
  },
};

const MOCK_DASHBOARD: DashboardSnapshot = {
  company: {
    id: 1,
    company_name: "Acme Tech Sdn Bhd",
    ssm_reg_no: "202501012345 (1234567-A)",
    lhdn_tin: null,
    msic_code: "62099",
    sst_registered: false,
    sst_reg_no: null,
    address_line1: "Suite 10-01, Menara Tech,",
    address_line2: "Jalan Persiaran Business,",
    address_line3: "40000 Shah Alam, Selangor",
    correspondence_address: null,
    phone: "012-345 6789",
    email: "admin@company.com",
    signatory_name: "Alex Tan",
    signatory_title: "Managing Director",
    bank_name: "Maybank",
    bank_account_no: "512345678901",
    bank_account_name: "Acme Tech Sdn Bhd",
    default_qt_days: 30,
    default_inv_days: 30,
    default_lo_days: 14,
    default_so_days: 7,
    setup_completed: true,
    doc_prefix: "COMP",
    logo_path: null,
    preferred_ai_framework: "AUTO",
  },
  contacts: [
    {
      id: 1,
      contact_type: "CUSTOMER",
      name: "Sample Client Sdn Bhd",
      organization_branch: "HQ Branch",
      phone: "012-987 6543",
      email: "client@example.com",
      ssm_or_ic_no: null,
      lhdn_tin: null,
      payment_terms_days: 30,
      tags: '["Sample","IT Services"]',
      is_active: true,
    },
  ],
  documents: [
    {
      id: 2,
      doc_type: "INV",
      doc_no: "INV-COMP-0001",
      contact_name: "Sample Client Sdn Bhd",
      reference_no: "QT-COMP-0001",
      issue_date: "2026-12-18",
      due_or_target_date: "2027-01-17",
      project_summary: "Hardware Maintenance & System Setup",
      subtotal_sen: 150000,
      discount_sen: 0,
      total_sen: 150000,
      status: "Unpaid",
      xlsx_path: "Invoice/INV-COMP-0001_Invoice.xlsx",
      pdf_path: "Invoice/INV-COMP-0001_Invoice.pdf",
    },
    {
      id: 1,
      doc_type: "QT",
      doc_no: "QT-COMP-0001",
      contact_name: "Sample Client Sdn Bhd",
      reference_no: null,
      issue_date: "2026-12-18",
      due_or_target_date: "2027-01-17",
      project_summary: "Workstation Diagnostics, Parts & Configuration",
      subtotal_sen: 150000,
      discount_sen: 0,
      total_sen: 150000,
      status: "Approved",
      xlsx_path: "Quatation/QT-COMP-0001_Quotation.xlsx",
      pdf_path: null,
    },
  ],
  tax_categories: [
    { code: "INC_HARDWARE", name: "Hardware & Components Sales", flow_type: "INFLOW", is_tax_allowable: true, form_b_section: "Gross Business Income", description: "Hardware parts, electronics, and equipment sales" },
    { code: "INC_SERVICE", name: "IT & Repair Service Fees", flow_type: "INFLOW", is_tax_allowable: true, form_b_section: "Gross Business Income", description: "Diagnostics, installation, maintenance, software services" },
    { code: "INC_OTHER", name: "Other Business Income", flow_type: "INFLOW", is_tax_allowable: true, form_b_section: "Other Business Income", description: "Grants, rebates, miscellaneous business revenue" },
    { code: "EXP_COGS", name: "Direct Parts & Inventory (COGS)", flow_type: "OUTFLOW", is_tax_allowable: true, form_b_section: "Cost of Goods Sold", description: "Components and replacement parts purchased for client orders" },
    { code: "EXP_SUBCON", name: "Subcontractor / Outsourced Tech", flow_type: "OUTFLOW", is_tax_allowable: true, form_b_section: "Allowable Expenses", description: "External technical labor directly tied to jobs" },
    { code: "EXP_RENT_UTIL", name: "Premises, Internet & Utilities", flow_type: "OUTFLOW", is_tax_allowable: true, form_b_section: "Allowable Expenses", description: "Office rent, electricity, internet, business phone" },
    { code: "EXP_SOFTWARE", name: "Software, Cloud & AI APIs", flow_type: "OUTFLOW", is_tax_allowable: true, form_b_section: "Allowable Expenses", description: "Business software subscriptions, hosting, API usage" },
    { code: "EXP_TRANSPORT", name: "Business Travel & Delivery", flow_type: "OUTFLOW", is_tax_allowable: true, form_b_section: "Allowable Expenses", description: "Fuel, toll, courier/postage for business operations" },
    { code: "EXP_MARKETING", name: "Marketing & Advertising", flow_type: "OUTFLOW", is_tax_allowable: true, form_b_section: "Allowable Expenses", description: "Ads, website domain, promotional materials" },
    { code: "EXP_PROF_FEE", name: "SSM, Accounting & Legal Fees", flow_type: "OUTFLOW", is_tax_allowable: true, form_b_section: "Allowable Expenses", description: "SSM renewal, tax agent, audit, secretarial fees" },
    { code: "EXP_ASSET_CAPEX", name: "Fixed Asset Purchase (CapEx)", flow_type: "OUTFLOW", is_tax_allowable: false, form_b_section: "Capital Allowance (Sch. 3)", description: "Capitalized in fixed_assets; claimed via IA/AA" },
    { code: "EXP_DRAWINGS", name: "Owner Drawings (Non-Allowable)", flow_type: "OUTFLOW", is_tax_allowable: false, form_b_section: "Non-Allowable Expenses", description: "Personal withdrawals by sole proprietor" },
    { code: "EXP_PENALTY", name: "Fines & Penalties (Non-Allowable)", flow_type: "OUTFLOW", is_tax_allowable: false, form_b_section: "Non-Allowable Expenses", description: "LHDN/SSM penalties (non-allowable Sec. 39)" },
  ],
  tcc_checklist: [
    { id: 1, tax_year: 2026, checklist_code: "SSM_ACTIVE", title: "SSM Business Registration Active & Renewed", due_date: "2027-09-18", status: "COMPLIANT", notes: "Verify Form D renewal in Company Setup" },
    { id: 2, tax_year: 2026, checklist_code: "FORM_B_FILED", title: "LHDN Form B e-Filing (Business Income)", due_date: "2027-06-30", status: "PENDING", notes: "Annual submission via MyTax" },
    { id: 3, tax_year: 2026, checklist_code: "CP500_PAID", title: "CP500 Bi-Monthly Installments (if applicable)", due_date: "2026-12-31", status: "IN_PROGRESS", notes: "Verify notice in MyTax portal" },
    { id: 4, tax_year: 2026, checklist_code: "RECEIPTS_7YR", title: "7-Year Receipt & Proof Attachment Archive", due_date: null, status: "IN_PROGRESS", notes: "Store proofs inside Workspace/Database/receipts/" },
    { id: 5, tax_year: 2026, checklist_code: "MYINVOIS_READY", title: "LHDN MyInvois TIN & MSIC Profile Ready", due_date: null, status: "PENDING", notes: "Add TIN in Company Setup before e-Invoice submission" },
  ],
  fixed_assets: [],
  cashflow_entries: [],
  monthly_cashflow: [
    { month: "Jul", revenue: 0, expenses: 0 },
    { month: "Aug", revenue: 0, expenses: 0 },
    { month: "Sep", revenue: 0, expenses: 0 },
    { month: "Oct", revenue: 0, expenses: 0 },
    { month: "Nov", revenue: 0, expenses: 0 },
    { month: "Dec", revenue: 0, expenses: 0 },
  ],
  cashflow_summary: {
    gross_income_sen: 0,
    cogs_sen: 0,
    allowable_expenses_sen: 0,
    non_allowable_sen: 0,
    adjusted_income_sen: 0,
    entry_count: 0,
    receipt_attached_count: 0,
  },
  recent_jobs: [],
  total_invoiced_sen: 150000,
  active_quotations_count: 1,
  unpaid_invoices_count: 1,
  tcc_readiness_pct: 40,
};

let browserJobCounter = 1;

export async function fetchWorkspaceStatus(): Promise<WorkspaceStatus> {
  if (isTauriRuntime()) {
    return invoke<WorkspaceStatus>("get_workspace_status");
  }
  return MOCK_WORKSPACE_STATUS;
}

export async function fetchDashboardSnapshot(): Promise<DashboardSnapshot> {
  if (isTauriRuntime()) {
    return invoke<DashboardSnapshot>("get_dashboard_snapshot");
  }
  return MOCK_DASHBOARD;
}

export async function triggerBackgroundJob(
  jobType: string,
  accelerator: string,
  onBrowserProgress?: (ev: JobProgressEvent) => void
): Promise<BackgroundJobRecord> {
  if (isTauriRuntime()) {
    return invoke<BackgroundJobRecord>("simulate_background_job", {
      jobType,
      accelerator,
    });
  }

  const jobId = browserJobCounter++;
  const startedAt = new Date().toISOString();
  const state = mapJobToActivityState(jobType, accelerator);
  const steps = [
    { pct: 15, msg: `Initializing ${jobType} pipeline on ${accelerator}...` },
    { pct: 45, msg: `Processing FerroDesk records off UI thread...` },
    { pct: 78, msg: `Finalizing output & verifying checksums...` },
    { pct: 100, msg: `${jobType} completed cleanly.` },
  ];

  steps.forEach((step, idx) => {
    window.setTimeout(() => {
      onBrowserProgress?.({
        job_id: jobId,
        job_type: jobType,
        status: step.pct === 100 ? "SUCCEEDED" : "RUNNING",
        progress_pct: step.pct,
        accelerator,
        message: step.msg,
        activity_state: step.pct === 100 ? "idle" : state,
      });
    }, (idx + 1) * 580);
  });

  return {
    id: jobId,
    job_type: jobType,
    status: "RUNNING",
    progress_pct: 5,
    accelerator,
    message: `Queued ${jobType} on ${accelerator}`,
    started_at: startedAt,
    finished_at: null,
  };
}

export async function subscribeJobProgress(
  handler: (event: JobProgressEvent) => void
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<JobProgressEvent>("job-progress", (e) => handler(e.payload));
  }
  return () => {};
}

// --- Phase 2: Contacts & Quick Business Filing Commands ---

export async function createContact(input: ContactInput): Promise<ContactRecord> {
  if (isTauriRuntime()) {
    return invoke<ContactRecord>("create_contact", { input });
  }
  const newContact: ContactRecord = {
    id: Date.now(),
    contact_type: input.contact_type,
    name: input.name,
    organization_branch: input.organization_branch ?? null,
    phone: input.phone ?? null,
    email: input.email ?? null,
    ssm_or_ic_no: input.ssm_or_ic_no ?? null,
    lhdn_tin: input.lhdn_tin ?? null,
    payment_terms_days: input.payment_terms_days ?? 30,
    tags: input.tags ?? null,
    is_active: true,
  };
  MOCK_DASHBOARD.contacts.push(newContact);
  return newContact;
}

export async function updateContact(
  id: number,
  input: ContactInput
): Promise<ContactRecord> {
  if (isTauriRuntime()) {
    return invoke<ContactRecord>("update_contact", { id, input });
  }
  const updated: ContactRecord = {
    id,
    contact_type: input.contact_type,
    name: input.name,
    organization_branch: input.organization_branch ?? null,
    phone: input.phone ?? null,
    email: input.email ?? null,
    ssm_or_ic_no: input.ssm_or_ic_no ?? null,
    lhdn_tin: input.lhdn_tin ?? null,
    payment_terms_days: input.payment_terms_days ?? 30,
    tags: input.tags ?? null,
    is_active: true,
  };
  MOCK_DASHBOARD.contacts = MOCK_DASHBOARD.contacts.map((c) =>
    c.id === id ? updated : c
  );
  return updated;
}

export async function deleteContact(id: number): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("delete_contact", { id });
  }
  MOCK_DASHBOARD.contacts = MOCK_DASHBOARD.contacts.filter((c) => c.id !== id);
}

export async function getNextDocNo(
  docType: DocType,
  convertFromDocNo?: string | null
): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("get_next_doc_no", {
      docType,
      convertFromDocNo: convertFromDocNo ?? null,
    });
  }
  const docPrefix = MOCK_DASHBOARD.company.doc_prefix || "COMP";
  const prefix =
    docType === "QT"
      ? `QT-${docPrefix}-`
      : docType === "INV"
        ? `INV-${docPrefix}-`
        : docType === "LO"
          ? `LO-${docPrefix}-`
          : `SO-${docPrefix}-`;
  if (convertFromDocNo && docType !== "QT") {
    const suffix = convertFromDocNo.split("-").pop();
    if (suffix && /^\d+$/.test(suffix)) {
      return `${prefix}${suffix.padStart(4, "0")}`;
    }
  }
  const seq = docType === "QT" || docType === "INV" ? 22 : 1;
  return `${prefix}${String(seq).padStart(4, "0")}`;
}

export async function checkDocNoAvailability(
  docType: DocType,
  docNo: string,
  sourceDocId?: number | null
): Promise<DocNoAvailability> {
  if (isTauriRuntime()) {
    return invoke<DocNoAvailability>("check_doc_no_availability", {
      docType,
      docNo,
      sourceDocId: sourceDocId ?? null,
    });
  }
  const trimmed = docNo.trim();
  if (!trimmed) {
    return { available: false, is_backfill: false, reason: "Document number cannot be empty." };
  }
  const exists = MOCK_DASHBOARD.documents.some(
    (d) => d.doc_no.toLowerCase() === trimmed.toLowerCase()
  );
  if (exists) {
    return {
      available: false,
      is_backfill: false,
      reason: `Document number '${trimmed}' already exists.`,
    };
  }
  return { available: true, is_backfill: false, reason: "Available (sequential)." };
}

export async function getDocumentDetail(
  documentId: number
): Promise<DocumentDetail> {
  if (isTauriRuntime()) {
    return invoke<DocumentDetail>("get_document_detail", { documentId });
  }
  const doc = MOCK_DASHBOARD.documents.find((d) => d.id === documentId);
  if (!doc) throw new Error("Document not found");
  return {
    document: doc,
    contact_id: 1,
    notes: "Browser preview document detail",
    items: [
      { id: 1, line_order: 1, is_checked: false, qty: 1, description: "ASUS Laptop Battery B31N1726", unit_price_sen: 10791, amount_sen: 10791 },
      { id: 2, line_order: 2, is_checked: false, qty: 1, description: "Asus TUF Gaming FX506 FA506 Laptop Speaker", unit_price_sen: 4770, amount_sen: 4770 },
      { id: 3, line_order: 3, is_checked: false, qty: 1, description: "Labor / Diagnostic / Installation Fee", unit_price_sen: 3000, amount_sen: 3000 },
    ],
  };
}

export async function createFiling(
  input: CreateFilingInput
): Promise<DocumentSummary> {
  if (isTauriRuntime()) {
    return invoke<DocumentSummary>("create_filing", { input });
  }
  const docNo = input.doc_no || (await getNextDocNo(input.doc_type));
  const subtotal =
    input.doc_type === "SO_PACKAGE"
      ? input.package_fee_sen ?? 0
      : input.items.reduce((acc, it) => acc + it.amount_sen, 0);
  const total = Math.max(0, subtotal - input.discount_sen);
  const created: DocumentSummary = {
    id: Date.now(),
    doc_type: input.doc_type,
    doc_no: docNo,
    contact_name: input.party_name,
    reference_no: input.reference_no ?? null,
    issue_date: input.issue_date,
    due_or_target_date: input.due_or_target_date,
    project_summary: input.project_summary ?? null,
    subtotal_sen: subtotal,
    discount_sen: input.discount_sen,
    total_sen: total,
    status: input.status ?? "Draft",
    xlsx_path: `Preview/${docNo}.xlsx`,
    pdf_path: input.export_pdf ? `Preview/${docNo}.pdf` : null,
  };
  MOCK_DASHBOARD.documents.unshift(created);
  return created;
}

export async function updateDocumentStatus(
  documentId: number,
  status: string
): Promise<StatusUpdateResult> {
  if (isTauriRuntime()) {
    return invoke<StatusUpdateResult>("update_document_status", {
      documentId,
      status,
    });
  }
  MOCK_DASHBOARD.documents = MOCK_DASHBOARD.documents.map((d) =>
    d.id === documentId ? { ...d, status } : d
  );
  return { status, auto_cashflow_message: null };
}

export async function exportDocumentPdf(documentId: number): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("export_document_pdf", { documentId });
  }
  return "Preview/exported.pdf";
}

export async function openWorkspaceFile(relativePath: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("open_workspace_file", { relativePath });
  }
  window.alert(`Browser preview mode: would open SSM/${relativePath}`);
}

// --- Phase 3: Anti-Bot Discard, DB Sync, Cashflow, Assets & TCC Export ---

export function readFileAsBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = String(reader.result ?? "");
      const idx = result.indexOf(",");
      resolve(idx >= 0 ? result.slice(idx + 1) : result);
    };
    reader.onerror = () => reject(new Error("Failed to read selected file."));
    reader.readAsDataURL(file);
  });
}

export async function discardDraftDocument(
  documentId: number,
  confirmationText: string,
  telemetry: HumanVerificationTelemetry
): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("discard_draft_document", {
      documentId,
      confirmationText,
      telemetry,
    });
  }
  MOCK_DASHBOARD.documents = MOCK_DASHBOARD.documents.filter(
    (d) => d.id !== documentId
  );
  return `Preview: Discarded draft (${telemetry.hold_duration_ms}ms hold)`;
}

export async function syncWorkspaceDatabase(): Promise<SyncReport> {
  if (isTauriRuntime()) {
    return invoke<SyncReport>("sync_workspace_database");
  }
  return {
    integrity_ok: true,
    documents_checked: MOCK_DASHBOARD.documents.length,
    pdfs_discovered: 0,
    missing_xlsx: 0,
    untracked_files: 0,
    receipts_verified: 0,
    receipts_missing: 0,
    sequences_synced: true,
    message: "Browser preview: DB healthy & synced",
  };
}

export async function createCashflowEntry(
  input: CreateCashflowInput
): Promise<CashflowEntryRecord> {
  if (isTauriRuntime()) {
    return invoke<CashflowEntryRecord>("create_cashflow_entry", { input });
  }
  const cat = MOCK_DASHBOARD.tax_categories.find(
    (c) => c.code === input.tax_category_code
  );
  const entry: CashflowEntryRecord = {
    id: Date.now(),
    entry_date: input.entry_date,
    tax_year: Number(input.entry_date.slice(0, 4)) || 2026,
    flow_type: input.flow_type,
    tax_category_code: input.tax_category_code,
    tax_category_name: cat?.name ?? input.tax_category_code,
    is_tax_allowable: cat?.is_tax_allowable ?? true,
    form_b_section: cat?.form_b_section ?? "Allowable Expenses",
    document_id: input.document_id ?? null,
    doc_no: null,
    contact_id: input.contact_id ?? null,
    contact_name: null,
    asset_id: null,
    description: input.description,
    amount_sen: input.amount_sen,
    payment_method: input.payment_method,
    bank_reference: input.bank_reference ?? null,
    receipt_path: input.receipt_filename ? `Database/receipts/${input.receipt_filename}` : null,
    is_reconciled: false,
    notes: input.notes ?? null,
  };
  MOCK_DASHBOARD.cashflow_entries.unshift(entry);
  return entry;
}

export async function attachCashflowReceipt(
  entryId: number,
  filename: string,
  fileBase64: string
): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("attach_cashflow_receipt", {
      entryId,
      filename,
      fileBase64,
    });
  }
  return `Database/receipts/2026/${filename}`;
}

export async function toggleCashflowReconciled(
  entryId: number,
  isReconciled: boolean
): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("toggle_cashflow_reconciled", {
      entryId,
      isReconciled,
    });
  }
  MOCK_DASHBOARD.cashflow_entries = MOCK_DASHBOARD.cashflow_entries.map((e) =>
    e.id === entryId ? { ...e, is_reconciled: isReconciled } : e
  );
}

export async function deleteCashflowEntry(entryId: number): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("delete_cashflow_entry", { entryId });
  }
  MOCK_DASHBOARD.cashflow_entries = MOCK_DASHBOARD.cashflow_entries.filter(
    (e) => e.id !== entryId
  );
}

export async function createFixedAsset(
  input: CreateFixedAssetInput
): Promise<FixedAssetRecord> {
  if (isTauriRuntime()) {
    return invoke<FixedAssetRecord>("create_fixed_asset", { input });
  }
  const asset: FixedAssetRecord = {
    id: Date.now(),
    asset_code: `AST-${MOCK_DASHBOARD.company.doc_prefix || "COMP"}-${String(MOCK_DASHBOARD.fixed_assets.length + 1).padStart(4, "0")}`,
    asset_name: input.asset_name,
    asset_class: input.asset_class,
    purchase_date: input.purchase_date,
    purchase_cost_sen: input.purchase_cost_sen,
    serial_no: input.serial_no ?? null,
    location: input.location ?? null,
    initial_allowance_pct: 20,
    annual_allowance_pct: 40,
    accumulated_ca_sen: Math.round(input.purchase_cost_sen * 0.6),
    residual_exp_sen: Math.round(input.purchase_cost_sen * 0.4),
    status: "ACTIVE",
    disposal_date: null,
    disposal_proceeds_sen: null,
    disposal_reason: null,
    balancing_adj_sen: null,
    receipt_path: null,
  };
  MOCK_DASHBOARD.fixed_assets.unshift(asset);
  return asset;
}

export async function disposeFixedAsset(
  input: DisposeFixedAssetInput
): Promise<FixedAssetRecord> {
  if (isTauriRuntime()) {
    return invoke<FixedAssetRecord>("dispose_fixed_asset", { input });
  }
  const existing = MOCK_DASHBOARD.fixed_assets.find((a) => a.id === input.asset_id);
  if (!existing) throw new Error("Asset not found");
  existing.status = input.disposal_status;
  existing.disposal_date = input.disposal_date;
  existing.disposal_proceeds_sen = input.disposal_proceeds_sen;
  existing.disposal_reason = input.disposal_reason ?? null;
  existing.balancing_adj_sen = input.disposal_proceeds_sen - existing.residual_exp_sen;
  return existing;
}

export async function deleteFixedAsset(assetId: number): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("delete_fixed_asset", { assetId });
  }
  MOCK_DASHBOARD.fixed_assets = MOCK_DASHBOARD.fixed_assets.filter(
    (a) => a.id !== assetId
  );
}

export async function updateTccChecklistStatus(
  id: number,
  status: string,
  notes?: string | null
): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("update_tcc_checklist_status", {
      id,
      status,
      notes: notes ?? null,
    });
  }
  MOCK_DASHBOARD.tcc_checklist = MOCK_DASHBOARD.tcc_checklist.map((item) =>
    item.id === id ? { ...item, status: status as typeof item.status } : item
  );
}

export async function exportTccTaxPack(taxYear: number): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("export_tcc_tax_pack", { taxYear });
  }
  return `Database/backups/FerroDesk_TCC_TaxPack_YA${taxYear}.zip`;
}

// --- Phase 4: AI Settings, Local Agent Profiles & Lemonade Probe ---

export const LOCAL_AGENT_PROFILES: LocalAgentProfile[] = [
  {
    id: "Qwen3-4B-Instruct-2507-GGUF",
    name: "Qwen3 4B Instruct (2507)",
    family: "Alibaba Qwen3",
    sizeLabel: "2.5 GB (Q4_K_M)",
    overallRating: 9.0,
    backend: "Local GPU / Vulkan",
    pullCommand: "lemonade pull Qwen3-4B-Instruct-2507-GGUF",
    summary: "Best all-rounder for fast low-RAM SSM drafting, Malay/English text & JSON extraction.",
    ratings: { speed: 9.1, reasoning: 8.7, finance: 8.8, efficiency: 9.3, tools: 9.1, malayEn: 9.2 },
  },
  {
    id: "Qwen3-8B-GGUF",
    name: "Qwen3 8B",
    family: "Alibaba Qwen3",
    sizeLabel: "5.25 GB (Q4_1)",
    overallRating: 9.2,
    backend: "Local GPU / Vulkan",
    pullCommand: "lemonade pull Qwen3-8B-GGUF",
    summary: "Top community rating for Form B analysis, structured accounting JSON & bilingual fluency.",
    ratings: { speed: 7.4, reasoning: 9.2, finance: 9.3, efficiency: 7.2, tools: 9.4, malayEn: 9.4 },
  },
  {
    id: "Llama-3.2-3B-Instruct-GGUF",
    name: "Llama 3.2 3B Instruct",
    family: "Meta Llama",
    sizeLabel: "2.06 GB (Q4_K_XL)",
    overallRating: 8.4,
    backend: "Lemonade / ONNX NPU",
    pullCommand: "lemonade pull Llama-3.2-3B-Instruct-GGUF",
    summary: "Snappy lightweight responder ideal for quick summaries & low background power draw.",
    ratings: { speed: 9.5, reasoning: 7.8, finance: 7.6, efficiency: 9.6, tools: 8.2, malayEn: 7.8 },
  },
  {
    id: "Phi-4-mini-instruct-GGUF",
    name: "Phi-4 Mini Instruct",
    family: "Microsoft Phi",
    sizeLabel: "2.49 GB (Q4_K_M)",
    overallRating: 8.9,
    backend: "Local GPU / Vulkan",
    pullCommand: "lemonade pull Phi-4-mini-instruct-GGUF",
    summary: "Punches above its weight in math, tax calculation checks & structured reasoning.",
    ratings: { speed: 8.8, reasoning: 9.0, finance: 9.2, efficiency: 9.1, tools: 8.7, malayEn: 8.1 },
  },
  {
    id: "Gemma-3-4b-it-GGUF",
    name: "Gemma 3 4B IT",
    family: "Google Gemma",
    sizeLabel: "3.34 GB (Q4_K_M)",
    overallRating: 8.7,
    backend: "Local GPU / Vulkan",
    pullCommand: "lemonade pull Gemma-3-4b-it-GGUF",
    summary: "Strong multilingual polish and clean natural-language executive summaries.",
    ratings: { speed: 8.5, reasoning: 8.6, finance: 8.3, efficiency: 8.8, tools: 8.4, malayEn: 9.1 },
  },
  {
    id: "DeepSeek-Qwen3-8B-GGUF",
    name: "DeepSeek-R1 Qwen3 8B",
    family: "DeepSeek",
    sizeLabel: "5.25 GB (Q4_1)",
    overallRating: 9.0,
    backend: "Local GPU / Vulkan",
    pullCommand: "lemonade pull DeepSeek-Qwen3-8B-GGUF",
    summary: "Deep step-by-step chain-of-thought reasoning for margin audits & complex tax scenarios.",
    ratings: { speed: 6.5, reasoning: 9.7, finance: 9.5, efficiency: 6.8, tools: 8.0, malayEn: 8.4 },
  },
];

let previewAiSettings: AiSettingsView = {
  active_engine: "IGPU_780M",
  local_endpoint: "http://localhost:13305/v1",
  local_agent_id: "Qwen3-4B-Instruct-2507-GGUF",
  cloud_provider: "gemini",
  cloud_model: "gemini-2.5-flash",
  has_api_token: false,
  masked_token_dots: "",
  updated_at: new Date().toISOString(),
};

export async function fetchAiSettings(): Promise<AiSettingsView> {
  if (isTauriRuntime()) {
    return invoke<AiSettingsView>("get_ai_settings");
  }
  return previewAiSettings;
}

export async function saveAiSettings(
  input: SaveAiSettingsInput
): Promise<AiSettingsView> {
  if (isTauriRuntime()) {
    return invoke<AiSettingsView>("save_ai_settings", { input });
  }
  const hasToken = input.clear_api_token
    ? false
    : input.new_api_token && input.new_api_token.trim().length > 0
      ? true
      : previewAiSettings.has_api_token;
  previewAiSettings = {
    active_engine: input.active_engine,
    local_endpoint: input.local_endpoint,
    local_agent_id: input.local_agent_id,
    cloud_provider: input.cloud_provider,
    cloud_model: input.cloud_model,
    has_api_token: hasToken,
    masked_token_dots: hasToken ? "••••••••••••" : "",
    updated_at: new Date().toISOString(),
  };
  return previewAiSettings;
}

export async function probeLemonadeServer(
  endpoint: string
): Promise<LemonadeProbeResult> {
  if (isTauriRuntime()) {
    return invoke<LemonadeProbeResult>("probe_lemonade_server", { endpoint });
  }
  return {
    online: false,
    endpoint,
    models: [],
    message: "Browser preview: open desktop app to probe localhost:13305.",
  };
}

export async function listLemonadeModels(
  endpoint: string
): Promise<LemonadeModelStatus[]> {
  if (isTauriRuntime()) {
    return invoke<LemonadeModelStatus[]>("list_lemonade_models", { endpoint });
  }
  return [
    { id: "Qwen3-4B-Instruct-2507-GGUF", downloaded: true, size_gb: 2.33 },
    { id: "Qwen3-8B-GGUF", downloaded: false, size_gb: 5.25 },
    { id: "Llama-3.2-3B-Instruct-GGUF", downloaded: false, size_gb: 2.06 },
    { id: "Phi-4-mini-instruct-GGUF", downloaded: false, size_gb: 2.49 },
    { id: "Gemma-3-4b-it-GGUF", downloaded: false, size_gb: 3.34 },
    { id: "DeepSeek-Qwen3-8B-GGUF", downloaded: false, size_gb: 5.25 },
  ];
}

export async function pullLemonadeModel(modelId: string): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("pull_lemonade_model", { modelId });
  }
  return `Browser preview: would download ${modelId}.`;
}

export async function deleteLemonadeModel(modelId: string): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("delete_lemonade_model", { modelId });
  }
  return `Browser preview: would delete ${modelId}.`;
}

export async function subscribeLemonadeModelProgress(
  handler: (event: LemonadeModelProgressEvent) => void
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<LemonadeModelProgressEvent>("lemonade-model-progress", (e) =>
      handler(e.payload)
    );
  }
  return () => {};
}

// --- Phase 4C: AMD Ryzen AI XDNA 1 NPU ONNX Engine ---

export async function fetchNpuStatus(): Promise<NpuStatusInfo> {
  if (isTauriRuntime()) {
    return invoke<NpuStatusInfo>("get_npu_status");
  }
  return {
    online: false,
    model_ready: false,
    provider: "Offline",
    npu_hardware_active: false,
    available_providers: [],
    model_id: "Xenova/multilingual-e5-small (INT8 ONNX)",
    model_size_mb: 118,
    ryzen_ai_detected: false,
    python_path: "python",
    message: "Browser preview: open desktop app for live XDNA 1 NPU / ONNX status.",
  };
}

export async function runNpuBenchmark(): Promise<NpuBenchmarkResult> {
  if (isTauriRuntime()) {
    return invoke<NpuBenchmarkResult>("test_npu_benchmark");
  }
  return {
    provider: "CPUExecutionProvider",
    npu_hardware_active: false,
    iterations: 12,
    total_ms: 140,
    avg_ms_per_query: 11.7,
    message: "Browser preview simulated benchmark.",
  };
}

export async function suggestCashflowCategory(
  description: string,
  flowType?: "INFLOW" | "OUTFLOW" | null
): Promise<NpuCategorySuggestion> {
  if (isTauriRuntime()) {
    return invoke<NpuCategorySuggestion>("suggest_cashflow_category", {
      description,
      flowType: flowType ?? null,
    });
  }
  return {
    code: "EXP_COGS",
    flow_type: flowType ?? "OUTFLOW",
    confidence: 0.85,
    provider: "CPUExecutionProvider",
    latency_ms: 12.1,
  };
}

// --- Phase 4B: Business Analytics AI ChatBot & Compressed Logs ---

export async function clearChatHistory(
  sessionId = "default"
): Promise<number> {
  if (isTauriRuntime()) {
    return invoke<number>("clear_chat_history", { sessionId });
  }
  return 0;
}

export async function fetchChatHistory(
  sessionId = "default"
): Promise<ChatMessageRecord[]> {
  if (isTauriRuntime()) {
    return invoke<ChatMessageRecord[]>("get_chat_history", { sessionId });
  }
  return [];
}

export async function sendChatPrompt(
  sessionId: string,
  prompt: string,
  language: "en" | "ms",
  engineOverride?: string | null
): Promise<ChatReplyResult> {
  if (isTauriRuntime()) {
    return invoke<ChatReplyResult>("send_chat_prompt", {
      sessionId,
      prompt,
      language,
      engineOverride: engineOverride ?? null,
    });
  }
  const now = new Date().toISOString();
  return {
    user_message: {
      id: Date.now(),
      session_id: sessionId,
      role: "user",
      language,
      content: prompt,
      engine_used: engineOverride ?? "CLOUD_GEMINI",
      created_at: now,
    },
    assistant_message: {
      id: Date.now() + 1,
      session_id: sessionId,
      role: "assistant",
      language,
      content:
        language === "ms"
          ? "Mod pratonton pelayar (browser preview): Sila buka aplikasi desktop Tauri untuk berbual menggunakan token API Gemini anda."
          : "Browser preview mode: open the Tauri desktop app to chat using your saved Gemini API token and live SQLite context.",
      engine_used: "preview",
      created_at: now,
    },
    model_used: "preview",
    compressed_archive_path: null,
  };
}

export async function archiveAndResetChat(
  sessionId = "default"
): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("archive_and_reset_chat", { sessionId });
  }
  return "Database/chat_logs/chat_preview.zip";
}

export async function fetchChatArchives(): Promise<ChatArchiveInfo[]> {
  if (isTauriRuntime()) {
    return invoke<ChatArchiveInfo[]>("list_chat_log_archives");
  }
  return [];
}

// --- v0.1.0 Workspace Bootstrap, Hardware Check, Modular AI, Company Setup & XLSX Studio ---

let previewBootstrapStatus: BootstrapStatus = {
  workspace_root: "Workspace",
  templates_dir: "Workspace\\Templete",
  database_exists: true,
  setup_completed: true,
  has_company_logo: false,
  existing_data_detected: true,
  app_version: "0.1.0",
  active_ai_framework: "CLOUD_ONLY",
};

let previewLogoDataUrl: string | null = null;

const PREVIEW_XLSX_FILES: XlsxFileEntry[] = [
  {
    rel_path: "Templete/Quotation_Template.xlsx",
    folder: "Templete",
    filename: "Quotation_Template.xlsx",
    size_bytes: 48120,
    modified_at: "2026-12-23T09:00:00Z",
    sheet_count: 2,
    is_template: true,
  },
  {
    rel_path: "Templete/Invoice_Template.xlsx",
    folder: "Templete",
    filename: "Invoice_Template.xlsx",
    size_bytes: 48510,
    modified_at: "2026-12-23T09:00:00Z",
    sheet_count: 2,
    is_template: true,
  },
];

export async function getBootstrapStatus(): Promise<BootstrapStatus> {
  if (isTauriRuntime()) {
    return invoke<BootstrapStatus>("get_bootstrap_status");
  }
  return { ...previewBootstrapStatus };
}

export async function setWorkspaceRoot(path: string): Promise<BootstrapStatus> {
  if (isTauriRuntime()) {
    return invoke<BootstrapStatus>("set_workspace_root", { path });
  }
  previewBootstrapStatus = {
    ...previewBootstrapStatus,
    workspace_root: path,
    templates_dir: `${path}\\Templete`,
  };
  return { ...previewBootstrapStatus };
}

export async function setActiveAiFramework(
  framework: string
): Promise<BootstrapStatus> {
  if (isTauriRuntime()) {
    return invoke<BootstrapStatus>("set_active_ai_framework", { framework });
  }
  previewBootstrapStatus = {
    ...previewBootstrapStatus,
    active_ai_framework: framework,
  };
  return { ...previewBootstrapStatus };
}

// --- Phase 2: Managed NVIDIA CUDA Runtime (llama-server + cuda_worker) ---

let previewCudaRuntime: CudaRuntimeStatus = {
  llama_server_installed: false,
  llama_server_path: "",
  llama_server_running: false,
  running_model_id: null,
  endpoint: "http://127.0.0.1:13305/v1",
  models_dir: "%LOCALAPPDATA%\\FerroDesk\\models\\gguf",
  cuda_worker_venv_ready: false,
  cuda_worker_online: false,
  cuda_worker_provider: "CUDAExecutionProvider (Preview)",
  gpu_name: "NVIDIA GeForce RTX 3080 (Preview)",
  vram_total_mb: 10240,
  vram_free_mb: 9120,
  message: "Browser preview: open desktop app for live NVIDIA CUDA runtime.",
};

export async function getCudaRuntimeStatus(): Promise<CudaRuntimeStatus> {
  if (isTauriRuntime()) {
    return invoke<CudaRuntimeStatus>("get_cuda_runtime_status");
  }
  return { ...previewCudaRuntime };
}

export async function ensureCudaLlamaServerBinary(): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("ensure_cuda_llama_server_binary");
  }
  previewCudaRuntime = {
    ...previewCudaRuntime,
    llama_server_installed: true,
    llama_server_path: "%LOCALAPPDATA%\\FerroDesk\\bin\\llama-cuda\\llama-server.exe",
    message: "Browser preview: llama-server CUDA engine installed.",
  };
  return previewCudaRuntime.message;
}

export async function startCudaLlamaServer(
  modelId: string
): Promise<CudaRuntimeStatus> {
  if (isTauriRuntime()) {
    return invoke<CudaRuntimeStatus>("start_cuda_llama_server", { modelId });
  }
  previewCudaRuntime = {
    ...previewCudaRuntime,
    llama_server_installed: true,
    llama_server_running: true,
    running_model_id: modelId,
    message: `Browser preview: llama-server running ${modelId} on :13305.`,
  };
  return { ...previewCudaRuntime };
}

export async function stopCudaLlamaServer(): Promise<CudaRuntimeStatus> {
  if (isTauriRuntime()) {
    return invoke<CudaRuntimeStatus>("stop_cuda_llama_server");
  }
  previewCudaRuntime = {
    ...previewCudaRuntime,
    llama_server_running: false,
    running_model_id: null,
    message: "Browser preview: llama-server stopped.",
  };
  return { ...previewCudaRuntime };
}

export async function runCudaWorkerBenchmark(): Promise<NpuBenchmarkResult> {
  if (isTauriRuntime()) {
    return invoke<NpuBenchmarkResult>("run_cuda_worker_benchmark");
  }
  return {
    provider: "CUDAExecutionProvider (Preview)",
    npu_hardware_active: false,
    iterations: 12,
    total_ms: 42.0,
    avg_ms_per_query: 3.5,
    message: "Browser preview simulated NVIDIA CUDA GPU benchmark.",
  };
}

export async function restoreExistingWorkspace(
  sourcePath: string
): Promise<BootstrapStatus> {
  if (isTauriRuntime()) {
    return invoke<BootstrapStatus>("restore_existing_workspace", {
      sourcePath,
    });
  }
  previewBootstrapStatus = {
    ...previewBootstrapStatus,
    database_exists: true,
    setup_completed: true,
    existing_data_detected: true,
  };
  return { ...previewBootstrapStatus };
}

export async function detectSystemHardware(): Promise<SystemHardwareReport> {
  if (isTauriRuntime()) {
    return invoke<SystemHardwareReport>("detect_system_hardware");
  }
  return {
    cpu_name: "Preview Multi-Core Processor",
    cpu_vendor: "Generic",
    cpu_cores: 8,
    ram_gb: 16.0,
    gpus: [
      {
        name: "Integrated Graphics Adapter (Preview)",
        vendor: "Generic",
        vram_mb: 2048,
      },
    ],
    npu_name: null,
    npu_vendor: null,
    os_version: "Windows 11 x64 (Browser Preview)",
    detected_runtimes: [],
    recommended_framework: "CLOUD_ONLY",
    recommended_model_tier: "4B",
    enabled_compile_features: ["ai-lemonade", "ai-cuda", "ai-openvino"],
  };
}

export async function getCompiledAiFrameworks(): Promise<string[]> {
  if (isTauriRuntime()) {
    try {
      return await invoke<string[]>("get_compiled_ai_frameworks");
    } catch {
      return ["LEMONADE_AMD", "CUDA_NVIDIA", "OPENVINO_INTEL", "CLOUD_ONLY"];
    }
  }
  return ["LEMONADE_AMD", "CUDA_NVIDIA", "OPENVINO_INTEL", "CLOUD_ONLY"];
}

export async function probeAiFramework(
  framework: string,
  endpoint?: string | null
): Promise<FrameworkProbeResult> {
  if (isTauriRuntime()) {
    return invoke<FrameworkProbeResult>("probe_ai_framework", {
      framework,
      endpoint: endpoint ?? null,
    });
  }
  return {
    framework,
    online: false,
    endpoint: endpoint ?? "",
    active_device: "Browser Preview",
    models: [],
    message: `Browser preview: open desktop app to probe ${framework}.`,
  };
}

export async function getCompanyProfile(): Promise<CompanyProfile> {
  if (isTauriRuntime()) {
    return invoke<CompanyProfile>("get_company_profile");
  }
  return { ...MOCK_DASHBOARD.company };
}

export async function saveCompanySetup(
  input: SaveCompanySetupInput
): Promise<CompanyProfile> {
  if (isTauriRuntime()) {
    return invoke<CompanyProfile>("save_company_setup", { input });
  }
  MOCK_DASHBOARD.company = {
    ...MOCK_DASHBOARD.company,
    company_name: input.company_name,
    doc_prefix: input.doc_prefix || "COMP",
    ssm_reg_no: input.ssm_reg_no,
    lhdn_tin: input.lhdn_tin,
    msic_code: input.msic_code,
    sst_registered: input.sst_registered,
    sst_reg_no: input.sst_reg_no,
    address_line1: input.address_line1,
    address_line2: input.address_line2,
    address_line3: input.address_line3,
    correspondence_address: input.correspondence_address,
    phone: input.phone,
    email: input.email,
    signatory_name: input.signatory_name,
    signatory_title: input.signatory_title,
    bank_name: input.bank_name,
    bank_account_no: input.bank_account_no,
    bank_account_name: input.bank_account_name,
    setup_completed: true,
    preferred_ai_framework: input.ai_framework ?? input.preferred_ai_framework ?? "AUTO",
  };
  previewBootstrapStatus = {
    ...previewBootstrapStatus,
    setup_completed: true,
    active_ai_framework: input.ai_framework ?? previewBootstrapStatus.active_ai_framework,
  };
  return { ...MOCK_DASHBOARD.company };
}

export async function uploadCompanyLogo(
  filename: string,
  base64Data: string,
  slot?: "landscape" | "portrait" | "auto"
): Promise<CompanyLogoResult> {
  if (isTauriRuntime()) {
    return invoke<CompanyLogoResult>("upload_company_logo", {
      filename,
      base64Data,
      slot: slot && slot !== "auto" ? slot : null,
    });
  }
  const normalized = base64Data.startsWith("data:")
    ? base64Data
    : `data:image/png;base64,${base64Data}`;
  const chosenSlot = slot === "portrait" ? "portrait" : "landscape";
  previewLogoDataUrl = normalized;
  previewBootstrapStatus = { ...previewBootstrapStatus, has_company_logo: true };
  MOCK_DASHBOARD.company.logo_path = `Database/branding/${filename}`;
  const info = {
    variant: chosenSlot,
    path: `Database/branding/${filename}`,
    data_url: normalized,
    width: chosenSlot === "portrait" ? 1024 : 1600,
    height: chosenSlot === "portrait" ? 1024 : 420,
    aspect_ratio: chosenSlot === "portrait" ? 1.0 : 3.81,
  };
  return {
    has_logo: true,
    logo_path: info.path,
    data_url: normalized,
    landscape: chosenSlot === "landscape" ? info : null,
    portrait: chosenSlot === "portrait" ? info : null,
    uploaded_variant: chosenSlot,
    templates_synced: 6,
    template_sync_details: [],
  };
}

export async function removeCompanyLogo(
  slot?: "landscape" | "portrait" | "all"
): Promise<CompanyLogoResult> {
  if (isTauriRuntime()) {
    return invoke<CompanyLogoResult>("remove_company_logo", {
      slot: slot && slot !== "all" ? slot : null,
    });
  }
  previewLogoDataUrl = null;
  previewBootstrapStatus = { ...previewBootstrapStatus, has_company_logo: false };
  MOCK_DASHBOARD.company.logo_path = null;
  return {
    has_logo: false,
    logo_path: null,
    data_url: null,
    landscape: null,
    portrait: null,
    uploaded_variant: null,
    templates_synced: 6,
    template_sync_details: [],
  };
}

export async function getCompanyLogos(): Promise<CompanyLogoResult> {
  if (isTauriRuntime()) {
    return invoke<CompanyLogoResult>("get_company_logos");
  }
  return {
    has_logo: Boolean(previewLogoDataUrl),
    logo_path: MOCK_DASHBOARD.company.logo_path ?? null,
    data_url: previewLogoDataUrl,
    landscape: null,
    portrait: null,
    uploaded_variant: null,
    templates_synced: 0,
    template_sync_details: [],
  };
}

export async function getCompanyLogoDataUrl(): Promise<string | null> {
  if (isTauriRuntime()) {
    const res = await invoke<string | CompanyLogoResult | null>(
      "get_company_logo_data_url"
    );
    if (res === null || res === undefined) return null;
    if (typeof res === "string") return res;
    return res.data_url ?? null;
  }
  return previewLogoDataUrl;
}

export async function listXlsxFiles(): Promise<XlsxFileEntry[]> {
  if (isTauriRuntime()) {
    return invoke<XlsxFileEntry[]>("list_xlsx_files");
  }
  return [...PREVIEW_XLSX_FILES];
}

export async function readXlsxWorkbook(
  relPath: string
): Promise<XlsxWorkbookData> {
  if (isTauriRuntime()) {
    return invoke<XlsxWorkbookData>("read_xlsx_workbook", { relPath });
  }
  return {
    rel_path: relPath,
    sheets: [
      {
        name: "Document",
        sheet_index: 0,
        max_row: 5,
        max_col: 4,
        cells: [
          { cell_ref: "A1", row: 1, col: 1, value: "Preview Sheet", formula: null, cell_type: "s" },
          { cell_ref: "B2", row: 2, col: 2, value: "100.00", formula: null, cell_type: "n" },
          { cell_ref: "B3", row: 3, col: 2, value: "100.00", formula: "SUM(B2:B2)", cell_type: "n" },
        ],
      },
    ],
  };
}

export async function saveXlsxEdits(
  relPath: string,
  edits: XlsxCellEdit[]
): Promise<XlsxSaveResult> {
  if (isTauriRuntime()) {
    return invoke<XlsxSaveResult>("save_xlsx_edits", { relPath, edits });
  }
  return {
    rel_path: relPath,
    cells_updated: edits.length,
    message: `Browser preview: saved ${edits.length} cell edit(s) to ${relPath}.`,
  };
}

export async function saveXlsxImages(
  relPath: string,
  images: XlsxImageSaveItem[]
): Promise<XlsxSaveResult> {
  if (isTauriRuntime()) {
    return invoke<XlsxSaveResult>("save_xlsx_images", { relPath, images });
  }
  return {
    rel_path: relPath,
    cells_updated: images.length,
    message: `Browser preview: saved ${images.length} image(s) to ${relPath}.`,
  };
}

export async function createXlsxFile(
  folder: string,
  filename: string,
  copyFromRelPath: string | null
): Promise<XlsxFileEntry> {
  if (isTauriRuntime()) {
    return invoke<XlsxFileEntry>("create_xlsx_file", {
      folder,
      filename,
      copyFromRelPath: copyFromRelPath ?? null,
    });
  }
  const safeName = filename.endsWith(".xlsx") ? filename : `${filename}.xlsx`;
  const entry: XlsxFileEntry = {
    rel_path: `${folder}/${safeName}`,
    folder,
    filename: safeName,
    size_bytes: 8192,
    modified_at: new Date().toISOString(),
    sheet_count: 1,
    is_template: folder === "Templete",
  };
  PREVIEW_XLSX_FILES.push(entry);
  return entry;
}

export async function importXlsxFile(
  folder: string,
  filename: string,
  base64Data: string
): Promise<XlsxFileEntry> {
  if (isTauriRuntime()) {
    return invoke<XlsxFileEntry>("import_xlsx_file", {
      folder,
      filename,
      base64Data,
    });
  }
  const safeName = filename.endsWith(".xlsx") ? filename : `${filename}.xlsx`;
  const entry: XlsxFileEntry = {
    rel_path: `${folder}/${safeName}`,
    folder,
    filename: safeName,
    size_bytes: Math.max(4096, Math.floor((base64Data.length * 3) / 4)),
    modified_at: new Date().toISOString(),
    sheet_count: 1,
    is_template: folder === "Templete",
  };
  PREVIEW_XLSX_FILES.push(entry);
  return entry;
}

export async function syncXlsxToDatabase(
  relPath: string
): Promise<XlsxSyncResult> {
  if (isTauriRuntime()) {
    return invoke<XlsxSyncResult>("sync_xlsx_to_database", { relPath });
  }
  return {
    rel_path: relPath,
    synced_target: "preview",
    message: `Browser preview: synced ${relPath} with SQLite.`,
  };
}

export async function addXlsxSheet(
  relPath: string,
  sheetName?: string | null
): Promise<XlsxWorkbookData> {
  if (isTauriRuntime()) {
    return invoke<XlsxWorkbookData>("add_xlsx_sheet", {
      relPath,
      sheetName: sheetName ?? null,
    });
  }
  const wb = await readXlsxWorkbook(relPath);
  const idx = wb.sheets.length;
  const nextName = sheetName?.trim() || `Sheet${idx + 1}`;
  wb.sheets.push({
    index: idx,
    sheet_index: idx,
    name: nextName,
    max_row: 20,
    max_col: 10,
    cells: [],
    merges: [],
    col_widths: {},
    row_heights: {},
  });
  return wb;
}

// --- v1.2.0 Safe External URL, GridCraft, Expense Claims & Warehouse IPC ---

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauriRuntime()) {
    await invoke<void>("open_external_url", { url });
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

export async function gridcraftGetMeta() {
  if (isTauriRuntime()) {
    return invoke<{
      engine_name: string;
      license: string;
      app_url: string;
      wiki_url: string;
      repo_url: string;
      supported_functions: string[];
    }>("gridcraft_get_meta");
  }
  return {
    engine_name: "GridCraft-Compatible Pure-Rust Engine (Preview)",
    license: "MIT OR Apache-2.0 (ArtCraft / storytold/gridcraft)",
    app_url: "https://getartcraft.com/apps/gridcraft",
    wiki_url: "https://craft.wiki/apps/gridcraft/overview/",
    repo_url: "https://github.com/storytold/gridcraft",
    supported_functions: ["SUM", "AVERAGE", "MIN", "MAX", "COUNT", "IF", "ROUND", "SUMIF", "CONCAT"],
  };
}

export async function gridcraftEvaluateWorkbook(
  workbook: XlsxWorkbookData,
  edits: XlsxCellEdit[]
) {
  if (isTauriRuntime()) {
    return invoke<{
      values: Record<string, string>;
      evaluated_formulas: number;
      error_count: number;
    }>("gridcraft_evaluate_workbook", { workbook, edits });
  }
  return { values: {}, evaluated_formulas: 0, error_count: 0 };
}

export async function gridcraftFillDown(req: {
  sheet_index: number;
  source_cell_ref: string;
  source_value: string;
  is_formula: boolean;
  target_start_row: number;
  target_end_row: number;
  col: number;
}): Promise<XlsxCellEdit[]> {
  if (isTauriRuntime()) {
    return invoke<XlsxCellEdit[]>("gridcraft_fill_down", { req });
  }
  return [];
}

export async function ensureClaimTemplate(): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("ensure_claim_template");
  }
  return "Templete/Claim_Form_Template.xlsx";
}

export async function listExpenseClaims() {
  if (isTauriRuntime()) {
    return invoke<import("../types/app").ExpenseClaimRecord[]>("list_expense_claims");
  }
  return [] as import("../types/app").ExpenseClaimRecord[];
}

export async function getExpenseClaimDetail(claimId: number) {
  return invoke<import("../types/app").ExpenseClaimDetail>("get_expense_claim_detail", { claimId });
}

export async function scanClaimPdfs() {
  if (isTauriRuntime()) {
    return invoke<import("../types/app").ClaimScanSummary>("scan_claim_pdfs");
  }
  return {
    scanned_files: 0,
    newly_imported: 0,
    skipped_duplicates: 0,
    matched_count: 0,
    mismatched_count: 0,
    errors: [],
    imported_claims: [],
  };
}

export async function submitClaimPdf(filename: string, base64Data: string) {
  return invoke<import("../types/app").ExpenseClaimDetail>("submit_claim_pdf", {
    filename,
    base64Data,
  });
}

export async function createExpenseClaim(input: import("../types/app").CreateClaimInput) {
  return invoke<import("../types/app").ExpenseClaimDetail>("create_expense_claim", { input });
}

export async function approveExpenseClaim(
  claimId: number,
  approvedBy: string,
  paymentMethod: string,
  bankReference?: string | null
) {
  return invoke<import("../types/app").ExpenseClaimDetail>("approve_expense_claim", {
    claimId,
    approvedBy,
    paymentMethod,
    bankReference: bankReference ?? null,
  });
}

export async function deleteExpenseClaim(claimId: number): Promise<void> {
  await invoke<void>("delete_expense_claim", { claimId });
}

export async function listInventoryItems() {
  if (isTauriRuntime()) {
    return invoke<import("../types/app").InventoryItemRecord[]>("list_inventory_items");
  }
  return [] as import("../types/app").InventoryItemRecord[];
}

export async function getWarehouseSummary() {
  if (isTauriRuntime()) {
    return invoke<import("../types/app").WarehouseSummary>("get_warehouse_summary");
  }
  return {
    total_items: 0,
    total_units: 0,
    total_cost_value_sen: 0,
    total_retail_value_sen: 0,
    low_stock_count: 0,
    expiring_soon_count: 0,
    expired_count: 0,
  };
}

export async function getInventoryItemDetail(itemId: number) {
  return invoke<import("../types/app").InventoryItemDetail>("get_inventory_item_detail", { itemId });
}

export async function saveInventoryItem(input: import("../types/app").SaveInventoryItemInput) {
  return invoke<import("../types/app").InventoryItemDetail>("save_inventory_item", { input });
}

export async function recordStockMovement(input: import("../types/app").StockMovementInput) {
  return invoke<import("../types/app").InventoryItemDetail>("record_stock_movement", { input });
}

export async function uploadInventoryImage(
  itemId: number,
  filename: string,
  base64Data: string
) {
  return invoke<import("../types/app").InventoryItemRecord>("upload_inventory_image", {
    itemId,
    filename,
    base64Data,
  });
}

export async function getInventoryImageDataUrl(relPath: string): Promise<string | null> {
  if (isTauriRuntime()) {
    return invoke<string | null>("get_inventory_image_data_url", { relPath });
  }
  return null;
}

export async function deleteInventoryItem(itemId: number): Promise<void> {
  await invoke<void>("delete_inventory_item", { itemId });
}

export async function restoreMissingTemplates(): Promise<string[]> {
  if (isTauriRuntime()) {
    return invoke<string[]>("restore_missing_templates");
  }
  return [];
}
