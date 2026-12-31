export type ThemeMode = "dark" | "light";

export type FontSizeScale = "sm" | "md" | "lg" | "xl";

export type AccentPalette = "sky" | "emerald" | "indigo" | "amber";

export type QosMode = "full" | "balanced" | "eco";

export type WindowTint = "clear" | "cool-blue" | "smoke" | "emerald" | "warm-amber";
export type CurtainColor = "charcoal" | "ivory" | "navy" | "sage" | "taupe";
export type OfficeLighting = "warm-desk" | "cool-daylight" | "sunset-ambient" | "dim-focus" | "off";
export type SceneTimeMode = "auto" | "morning" | "day" | "evening" | "night";
export type SceneWeatherMode = "auto" | "clear" | "hot" | "cloudy" | "rain" | "thunder";

export interface WindowSceneryPrefs {
  city: string;
  latitude: number;
  longitude: number;
  timeMode: SceneTimeMode;
  weatherMode: SceneWeatherMode;
  windowTint: WindowTint;
  curtainClosedPct: number;
  curtainColor: CurtainColor;
  officeLighting: OfficeLighting;
}

export interface AppPreferences {
  theme: ThemeMode;
  fontSize: FontSizeScale;
  accent: AccentPalette;
  highContrast: boolean;
  reducedMotion: boolean;
  qosMode: QosMode;
  testingMode: boolean;
  windowScenery: WindowSceneryPrefs;
}

export type NavSection =
  | "overview"
  | "filings"
  | "claims"
  | "warehouse"
  | "xlsx_studio"
  | "xlsx-studio"
  | "cashflow"
  | "assets"
  | "customers"
  | "analytics"
  | "settings";

export type ActivityState =
  | "idle"
  | "aiRunningLocal"
  | "aiRunningCloud"
  | "documentGenerating"
  | "databaseSyncOrBackup";

export interface CompanyProfile {
  id: number;
  company_name: string;
  ssm_reg_no: string;
  lhdn_tin: string | null;
  msic_code: string | null;
  sst_registered: boolean;
  sst_reg_no: string | null;
  address_line1: string;
  address_line2: string;
  address_line3: string;
  correspondence_address: string | null;
  phone: string;
  email: string;
  signatory_name: string;
  signatory_title: string;
  bank_name: string;
  bank_account_no: string;
  bank_account_name: string;
  default_qt_days: number;
  default_inv_days: number;
  default_lo_days: number;
  default_so_days: number;
  setup_completed?: boolean;
  doc_prefix?: string;
  logo_path?: string | null;
  logo_landscape_path?: string | null;
  logo_portrait_path?: string | null;
  preferred_ai_framework?: string | null;
}

export interface TemplateStatus {
  code: string;
  label: string;
  filename: string;
  prefix: string;
  default_offset_days: number;
  exists: boolean;
  size_bytes: number;
  output_dir: string;
}

export interface OutputFolderStatus {
  label: string;
  relative_path: string;
  exists: boolean;
  file_count: number;
}

export interface HardwareProfile {
  cpu: string;
  igpu: string;
  npu: string;
  os: string;
  rust_backend: string;
}

export interface WorkspaceStatus {
  ssm_root: string;
  database_path: string;
  database_exists: boolean;
  database_size_bytes: number;
  database_mode: string;
  templates_linked_count: number;
  templates_total_count: number;
  templates: TemplateStatus[];
  output_folders: OutputFolderStatus[];
  hardware: HardwareProfile;
}

export interface ContactRecord {
  id: number;
  contact_type: "CUSTOMER" | "SUPPLIER" | "BOTH";
  name: string;
  organization_branch: string | null;
  phone: string | null;
  email: string | null;
  ssm_or_ic_no: string | null;
  lhdn_tin: string | null;
  payment_terms_days: number;
  tags: string | null;
  is_active: boolean;
}

export interface DocumentSummary {
  id: number;
  doc_type: string;
  doc_no: string;
  contact_name: string | null;
  reference_no: string | null;
  issue_date: string;
  due_or_target_date: string | null;
  project_summary: string | null;
  subtotal_sen: number;
  discount_sen: number;
  total_sen: number;
  status: string;
  xlsx_path: string | null;
  pdf_path: string | null;
}

export interface TaxCategoryRecord {
  code: string;
  name: string;
  flow_type: "INFLOW" | "OUTFLOW";
  is_tax_allowable: boolean;
  form_b_section: string;
  description: string | null;
}

export interface TccChecklistItem {
  id: number;
  tax_year: number;
  checklist_code: string;
  title: string;
  due_date: string | null;
  status: "PENDING" | "IN_PROGRESS" | "COMPLIANT" | "OVERDUE";
  notes: string | null;
}

export interface FixedAssetRecord {
  id: number;
  asset_code: string;
  asset_name: string;
  asset_class: string;
  purchase_date: string;
  purchase_cost_sen: number;
  serial_no: string | null;
  location: string | null;
  initial_allowance_pct: number;
  annual_allowance_pct: number;
  accumulated_ca_sen: number;
  residual_exp_sen: number;
  status: string;
  disposal_date: string | null;
  disposal_proceeds_sen: number | null;
  disposal_reason: string | null;
  balancing_adj_sen: number | null;
  receipt_path: string | null;
}

export interface CashflowEntryRecord {
  id: number;
  entry_date: string;
  tax_year: number;
  flow_type: "INFLOW" | "OUTFLOW";
  tax_category_code: string;
  tax_category_name: string;
  is_tax_allowable: boolean;
  form_b_section: string;
  document_id: number | null;
  doc_no: string | null;
  contact_id: number | null;
  contact_name: string | null;
  asset_id: number | null;
  description: string;
  amount_sen: number;
  payment_method: string;
  bank_reference: string | null;
  receipt_path: string | null;
  is_reconciled: boolean;
  notes: string | null;
}

export interface MonthlyCashflowPoint {
  month: string;
  revenue: number;
  expenses: number;
}

export interface HumanVerificationTelemetry {
  hold_duration_ms: number;
  reaction_ms: number;
  pointer_samples: number;
  path_distance_px: number;
}

export interface SyncReport {
  integrity_ok: boolean;
  documents_checked: number;
  pdfs_discovered: number;
  missing_xlsx: number;
  untracked_files: number;
  receipts_verified: number;
  receipts_missing: number;
  sequences_synced: boolean;
  message: string;
}

export interface StatusUpdateResult {
  status: string;
  auto_cashflow_message: string | null;
}

export interface CreateCashflowInput {
  entry_date: string;
  flow_type: "INFLOW" | "OUTFLOW";
  tax_category_code: string;
  document_id?: number | null;
  contact_id?: number | null;
  description: string;
  amount_sen: number;
  payment_method: string;
  bank_reference?: string | null;
  receipt_filename?: string | null;
  receipt_base64?: string | null;
  notes?: string | null;
}

export interface CreateFixedAssetInput {
  asset_name: string;
  asset_class: string;
  purchase_date: string;
  purchase_cost_sen: number;
  supplier_id?: number | null;
  lo_document_id?: number | null;
  serial_no?: string | null;
  location?: string | null;
  receipt_filename?: string | null;
  receipt_base64?: string | null;
  record_capex_cashflow: boolean;
  notes?: string | null;
}

export interface DisposeFixedAssetInput {
  asset_id: number;
  disposal_date: string;
  disposal_status: "DISPOSED" | "WRITTEN_OFF";
  disposal_proceeds_sen: number;
  disposal_reason?: string | null;
  record_proceeds_cashflow: boolean;
}

export interface CashflowSummary {
  gross_income_sen: number;
  cogs_sen: number;
  allowable_expenses_sen: number;
  non_allowable_sen: number;
  adjusted_income_sen: number;
  entry_count: number;
  receipt_attached_count: number;
}

export interface BackgroundJobRecord {
  id: number;
  job_type: string;
  status: "QUEUED" | "RUNNING" | "SUCCEEDED" | "FAILED";
  progress_pct: number;
  accelerator: string;
  message: string | null;
  started_at: string;
  finished_at: string | null;
}

export interface DashboardSnapshot {
  company: CompanyProfile;
  contacts: ContactRecord[];
  documents: DocumentSummary[];
  tax_categories: TaxCategoryRecord[];
  tcc_checklist: TccChecklistItem[];
  fixed_assets: FixedAssetRecord[];
  cashflow_entries: CashflowEntryRecord[];
  monthly_cashflow: MonthlyCashflowPoint[];
  cashflow_summary: CashflowSummary;
  recent_jobs: BackgroundJobRecord[];
  total_invoiced_sen: number;
  active_quotations_count: number;
  unpaid_invoices_count: number;
  tcc_readiness_pct: number;
}

export type DocType = "QT" | "INV" | "LO" | "SO_ITEMIZED" | "SO_PACKAGE";

export interface ContactInput {
  contact_type: "CUSTOMER" | "SUPPLIER" | "BOTH";
  name: string;
  organization_branch?: string | null;
  phone?: string | null;
  email?: string | null;
  billing_address?: string | null;
  ssm_or_ic_no?: string | null;
  lhdn_tin?: string | null;
  payment_terms_days?: number;
  tags?: string | null;
  notes?: string | null;
}

export interface DocumentItemRecord {
  id: number;
  line_order: number;
  is_checked: boolean;
  qty: number;
  description: string;
  unit_price_sen: number;
  amount_sen: number;
}

export interface DocumentDetail {
  document: DocumentSummary;
  contact_id: number | null;
  notes: string | null;
  items: DocumentItemRecord[];
}

export interface CreateFilingItemInput {
  is_checked: boolean;
  qty: number;
  description: string;
  unit_price_sen: number;
  amount_sen: number;
  inventory_item_id?: number | null;
  serial_no?: string | null;
}

export interface CreateFilingInput {
  doc_type: DocType;
  doc_no?: string | null;
  contact_id?: number | null;
  party_name: string;
  party_org?: string | null;
  party_phone?: string | null;
  source_doc_id?: number | null;
  reference_no?: string | null;
  issue_date: string;
  due_or_target_date: string;
  project_summary?: string | null;
  status?: string | null;
  notes?: string | null;
  items: CreateFilingItemInput[];
  package_fee_sen?: number | null;
  discount_sen: number;
  export_pdf: boolean;
}

export interface DocNoAvailability {
  available: boolean;
  is_backfill: boolean;
  reason: string;
}

export interface AiSettingsView {
  active_engine: string;
  local_endpoint: string;
  local_agent_id: string;
  cloud_provider: string;
  cloud_model: string;
  has_api_token: boolean;
  masked_token_dots: string;
  updated_at: string;
}

export interface SaveAiSettingsInput {
  active_engine: string;
  local_endpoint: string;
  local_agent_id: string;
  cloud_provider: string;
  cloud_model: string;
  new_api_token?: string | null;
  clear_api_token: boolean;
}

export interface LemonadeProbeResult {
  online: boolean;
  endpoint: string;
  models: string[];
  message: string;
}

export interface LocalAgentProfile {
  id: string;
  name: string;
  family: string;
  sizeLabel: string;
  overallRating: number;
  backend: string;
  pullCommand: string;
  summary: string;
  ratings: {
    speed: number;
    reasoning: number;
    finance: number;
    efficiency: number;
    tools: number;
    malayEn: number;
  };
}

export interface ChatMessageRecord {
  id: number;
  session_id: string;
  role: "user" | "assistant" | "summary";
  language: string;
  content: string;
  engine_used: string | null;
  created_at: string;
}

export interface ChatReplyResult {
  user_message: ChatMessageRecord;
  assistant_message: ChatMessageRecord;
  model_used: string;
  compressed_archive_path: string | null;
}

export interface ChatArchiveInfo {
  filename: string;
  relative_path: string;
  size_bytes: number;
}

export interface LemonadeModelStatus {
  id: string;
  downloaded: boolean;
  size_gb: number;
}

export interface LemonadeModelProgressEvent {
  model_id: string;
  status: "DOWNLOADING" | "SUCCEEDED" | "FAILED";
  progress_pct: number;
  detail: string;
}

export interface NpuStatusInfo {
  online: boolean;
  model_ready: boolean;
  provider: string;
  npu_hardware_active: boolean;
  available_providers: string[];
  model_id: string;
  model_size_mb: number;
  ryzen_ai_detected: boolean;
  python_path: string;
  message: string;
}

export interface NpuBenchmarkResult {
  provider: string;
  npu_hardware_active: boolean;
  iterations: number;
  total_ms: number;
  avg_ms_per_query: number;
  message: string;
}

export interface NpuCategorySuggestion {
  code: string;
  flow_type: "INFLOW" | "OUTFLOW";
  confidence: number;
  provider: string;
  latency_ms: number;
}

export interface CudaRuntimeStatus {
  llama_server_installed: boolean;
  llama_server_path: string;
  llama_server_running: boolean;
  running_model_id: string | null;
  endpoint: string;
  models_dir: string;
  cuda_worker_venv_ready: boolean;
  cuda_worker_online: boolean;
  cuda_worker_provider: string;
  gpu_name: string;
  vram_total_mb: number;
  vram_free_mb: number;
  message: string;
}

export interface JobProgressEvent {
  job_id: number;
  job_type: string;
  status: "RUNNING" | "SUCCEEDED" | "FAILED";
  progress_pct: number;
  accelerator: string;
  message: string;
  activity_state: ActivityState;
}

// --- v0.1.0 Bootstrap, Hardware, Modular AI, Company Setup & XLSX Studio ---

export interface BootstrapStatus {
  workspace_root: string;
  templates_dir: string;
  database_path?: string;
  database_exists: boolean;
  setup_completed: boolean;
  has_company_logo: boolean;
  existing_data_detected: boolean;
  app_version: string;
  active_ai_framework: string;
  company_name?: string;
  doc_prefix?: string;
}

export interface GpuDeviceInfo {
  name: string;
  vendor: string;
  vram_mb: number;
}

export interface SystemHardwareReport {
  cpu_name: string;
  cpu_vendor: string;
  cpu_cores: number;
  ram_gb: number;
  gpus: GpuDeviceInfo[];
  npu_name: string | null;
  npu_vendor: string | null;
  os_version: string;
  detected_runtimes: string[];
  recommended_framework: string;
  recommended_model_tier: string;
  enabled_compile_features: string[];
}

export type DetectedHardware = SystemHardwareReport;

export interface FrameworkProbeResult {
  framework: string;
  compiled?: boolean;
  online: boolean;
  endpoint: string;
  active_device: string;
  models: string[];
  message: string;
}

export type AiFrameworkStatus = FrameworkProbeResult;

export interface SaveCompanySetupInput {
  company_name: string;
  doc_prefix: string;
  ssm_reg_no: string;
  lhdn_tin: string | null;
  msic_code: string | null;
  sst_registered: boolean;
  sst_reg_no: string | null;
  address_line1: string;
  address_line2: string;
  address_line3: string;
  correspondence_address: string | null;
  phone: string;
  email: string;
  signatory_name: string;
  signatory_title: string;
  bank_name: string;
  bank_account_no: string;
  bank_account_name: string;
  start_qt_no: number;
  start_inv_no: number;
  start_lo_no: number;
  start_so_no: number;
  seed_demo_data: boolean;
  ai_framework: string | null;
  preferred_ai_framework?: string | null;
  logo_base64?: string | null;
  remove_logo?: boolean;
}

export interface LogoSlotInfo {
  variant: "landscape" | "portrait" | string;
  path: string;
  data_url: string;
  width: number;
  height: number;
  aspect_ratio: number;
}

export interface SheetLogoSyncEntry {
  sheet_name: string;
  logo_box_ref: string;
  box_width_pt: number;
  box_height_pt: number;
  box_ratio: number;
  chosen_variant: "landscape" | "portrait" | "none" | string;
  logo_ratio: number | null;
}

export interface TemplateLogoSyncEntry {
  filename: string;
  box_ratio: number;
  chosen_variant: "landscape" | "portrait" | "mixed" | "none" | string;
  logo_ratio: number | null;
  sheets: SheetLogoSyncEntry[];
}

export interface CompanyLogoResult {
  has_logo: boolean;
  logo_path: string | null;
  data_url: string | null;
  landscape?: LogoSlotInfo | null;
  portrait?: LogoSlotInfo | null;
  uploaded_variant?: "landscape" | "portrait" | string | null;
  templates_synced?: number;
  template_sync_details?: TemplateLogoSyncEntry[];
}

export interface XlsxFileEntry {
  rel_path: string;
  folder: string;
  filename: string;
  category?: "template" | "filing";
  size_bytes: number;
  modified_at: string;
  sheet_count: number;
  sheet_names?: string[];
  is_template: boolean;
}

export interface XlsxBorderEdge {
  style: string;
  color?: string | null;
}

export interface XlsxBorders {
  top?: XlsxBorderEdge | null;
  right?: XlsxBorderEdge | null;
  bottom?: XlsxBorderEdge | null;
  left?: XlsxBorderEdge | null;
}

export interface XlsxCellStyle {
  style_index?: number | null;
  font_name?: string | null;
  font_size?: number | null;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  strike?: boolean;
  font_color?: string | null;
  bg_color?: string | null;
  h_align?: string | null;
  v_align?: string | null;
  wrap_text?: boolean;
  num_fmt_id?: number | null;
  num_fmt?: string | null;
  borders?: XlsxBorders | null;
}

export interface XlsxCellStyleOverride {
  font_name?: string | null;
  font_size?: number | null;
  bold?: boolean | null;
  italic?: boolean | null;
  underline?: boolean | null;
  strike?: boolean | null;
  font_color?: string | null;
  bg_color?: string | null;
  h_align?: string | null;
  v_align?: string | null;
  wrap_text?: boolean | null;
  num_fmt?: string | null;
  border_preset?: "none" | "thin" | "medium" | "double_bottom" | null;
}

export interface XlsxMergeRange {
  ref_str: string;
  start_row: number;
  start_col: number;
  end_row: number;
  end_col: number;
}

export interface XlsxPageSetup {
  orientation?: string | null;
  paper_size?: number | null;
  scale?: number | null;
  fit_to_width?: number | null;
  fit_to_height?: number | null;
  fit_to_page?: boolean;
}

export interface XlsxCellData {
  cell_ref: string;
  row: number;
  col: number;
  value: string;
  formula: string | null;
  cell_type: string;
  style?: XlsxCellStyle | null;
}

export interface XlsxSheetImage {
  id: string;
  placement: "in_cell" | "over_cells";
  cell_ref: string;
  from_row: number;
  from_col: number;
  to_row: number;
  to_col: number;
  alt_text: string;
  data_url: string;
  width_px: number;
  height_px: number;
}

export interface XlsxSheetData {
  index?: number;
  name: string;
  sheet_index: number;
  max_row: number;
  max_col: number;
  cells: XlsxCellData[];
  merges?: XlsxMergeRange[];
  col_widths?: Record<string, number>;
  row_heights?: Record<string, number>;
  page_setup?: XlsxPageSetup | null;
  hidden?: boolean;
  images?: XlsxSheetImage[];
}

export interface XlsxImageSaveItem {
  sheet_index: number;
  placement: "in_cell" | "over_cells";
  cell_ref: string;
  from_row: number;
  from_col: number;
  to_row: number;
  to_col: number;
  alt_text: string;
  data_url: string;
}

export interface XlsxWorkbookData {
  rel_path: string;
  filename?: string;
  sheets: XlsxSheetData[];
}

export interface XlsxCellEdit {
  sheet_name?: string;
  sheet_index?: number;
  cell_ref: string;
  value: string;
  formula?: string | null;
  is_formula?: boolean;
  style_override?: XlsxCellStyleOverride | null;
  merge_range?: string | null;
}

export interface XlsxSaveResult {
  rel_path: string;
  cells_updated: number;
  message: string;
}

export interface XlsxSyncResult {
  rel_path: string;
  synced_target: string;
  message: string;
}

// --- v1.2.0 GridCraft Engine, Expense Claims & Warehouse Inventory ---

export interface GridCraftMeta {
  engine_name: string;
  license: string;
  app_url: string;
  wiki_url: string;
  repo_url: string;
  supported_functions: string[];
}

export interface EvaluatedWorkbookResult {
  values: Record<string, string>;
  evaluated_formulas: number;
  error_count: number;
}

export interface ExpenseClaimItemRecord {
  id: number;
  claim_id: number;
  line_order: number;
  category: "TRAVEL" | "SUBSISTENCE_LODGING" | "ENTERTAINMENT" | "MISC_STOCK" | string;
  item_date: string | null;
  vendor_or_route: string | null;
  purpose: string;
  distance_km: number | null;
  trip_multiplier: number;
  rate_sen_per_km: number;
  toll_sen: number;
  parking_sen: number;
  allowance_sen: number;
  receipt_no: string | null;
  inventory_item_id: number | null;
  restock_qty: number;
  amount_sen: number;
}

export interface ExpenseClaimRecord {
  id: number;
  claim_no: string;
  claimant_name: string;
  staff_id_or_position: string | null;
  department: string | null;
  claim_period: string;
  submission_date: string;
  payout_bank: string | null;
  payout_account_no: string | null;
  travel_sen: number;
  subsistence_lodging_sen: number;
  entertainment_sen: number;
  misc_stock_sen: number;
  gross_total_sen: number;
  advance_deduction_sen: number;
  stated_net_sen: number;
  computed_net_sen: number;
  tally_status: "VERIFIED_MATCH" | "MISMATCH_FLAGGED" | "MANUAL_ENTRY" | string;
  tally_diff_sen: number;
  tally_notes: string | null;
  status: string;
  source_pdf_path: string | null;
  xlsx_path: string | null;
  cashflow_synced: boolean;
  approved_by: string | null;
  approved_at: string | null;
  notes: string | null;
  created_at: string;
}

export interface ExpenseClaimDetail {
  claim: ExpenseClaimRecord;
  items: ExpenseClaimItemRecord[];
}

export interface ClaimScanSummary {
  scanned_files: number;
  newly_imported: number;
  skipped_duplicates: number;
  matched_count: number;
  mismatched_count: number;
  errors: string[];
  imported_claims: ExpenseClaimRecord[];
}

export interface CreateClaimItemInput {
  category: string;
  item_date?: string | null;
  vendor_or_route?: string | null;
  purpose: string;
  distance_km?: number | null;
  trip_multiplier?: number | null;
  rate_sen_per_km?: number | null;
  toll_sen?: number | null;
  parking_sen?: number | null;
  allowance_sen?: number | null;
  receipt_no?: string | null;
  inventory_item_id?: number | null;
  restock_qty?: number | null;
  amount_sen: number;
}

export interface CreateClaimInput {
  claim_no?: string | null;
  claimant_name: string;
  staff_id_or_position?: string | null;
  department?: string | null;
  claim_period: string;
  submission_date: string;
  payout_bank?: string | null;
  payout_account_no?: string | null;
  advance_deduction_sen: number;
  stated_net_sen?: number | null;
  notes?: string | null;
  items: CreateClaimItemInput[];
}

export interface InventorySerialRecord {
  id: number;
  item_id: number;
  serial_no: string;
  batch_number: string | null;
  status: string;
  linked_document_id: number | null;
  in_stock_date: string;
  out_date: string | null;
  notes: string | null;
}

export interface InventoryMovementRecord {
  id: number;
  item_id: number;
  movement_type: string;
  qty_delta: number;
  balance_after: number;
  unit_cost_sen: number;
  serial_nos_json: string | null;
  reference_label: string | null;
  document_id: number | null;
  claim_id: number | null;
  notes: string | null;
  created_at: string;
}

export interface InventoryItemRecord {
  id: number;
  sku: string;
  name: string;
  category: string;
  unit: string;
  quantity: number;
  min_stock_qty: number;
  cost_price_sen: number;
  sell_price_sen: number;
  image_path: string | null;
  in_stock_date: string;
  bin_location: string | null;
  supplier_contact_id: number | null;
  supplier_name: string | null;
  is_batch_tracked: boolean;
  batch_number: string | null;
  is_perishable: boolean;
  manufacture_date: string | null;
  expired_date: string | null;
  is_serialized: boolean;
  notes: string | null;
  is_active: boolean;
  low_stock: boolean;
  expiry_status: "NONE" | "OK" | "EXPIRING_SOON" | "EXPIRED" | string;
  days_until_expiry: number | null;
  active_serial_count: number;
}

export interface InventoryItemDetail {
  item: InventoryItemRecord;
  serials: InventorySerialRecord[];
  movements: InventoryMovementRecord[];
}

export interface WarehouseSummary {
  total_items: number;
  total_units: number;
  total_cost_value_sen: number;
  total_retail_value_sen: number;
  low_stock_count: number;
  expiring_soon_count: number;
  expired_count: number;
}

export interface SaveInventoryItemInput {
  id?: number | null;
  sku?: string | null;
  name: string;
  category: string;
  unit: string;
  quantity: number;
  min_stock_qty: number;
  cost_price_sen: number;
  sell_price_sen: number;
  in_stock_date: string;
  bin_location?: string | null;
  supplier_contact_id?: number | null;
  is_batch_tracked: boolean;
  batch_number?: string | null;
  is_perishable: boolean;
  manufacture_date?: string | null;
  expired_date?: string | null;
  is_serialized: boolean;
  initial_serials?: string[] | null;
  image_base64?: string | null;
  image_filename?: string | null;
  remove_image: boolean;
  notes?: string | null;
}

export interface StockMovementInput {
  item_id: number;
  movement_type: string;
  qty_delta: number;
  unit_cost_sen?: number | null;
  serial_nos?: string[] | null;
  reference_label?: string | null;
  record_cogs_cashflow: boolean;
  notes?: string | null;
}
