export type ReleaseCategory = "frameworks" | "ui_ux" | "fixes_qos";

export type ReleaseStatus = "released" | "roadmap";

export interface VersionSchemeDigit {
  position: string;
  key: ReleaseCategory;
  label: string;
  shortLabel: string;
  description: string;
}

export interface ReleaseEntry {
  version: string;
  date: string;
  title: string;
  stage: string;
  status: ReleaseStatus;
  summary: string;
  frameworks: string[];
  ui_ux: string[];
  fixes_qos: string[];
}

export const CURRENT_APP_VERSION = "1.3.2";

export const VERSION_SCHEME_FORMULA = "v[Framework].[MajorUI].[FixQoS]";

export const VERSION_SCHEME_LEGEND: VersionSchemeDigit[] = [
  {
    position: "1st Digit",
    key: "frameworks",
    label: "Frameworks / Integrations",
    shortLabel: "Frameworks",
    description:
      "AI runtime backends (OpenVINO, CUDA, Lemonade), installer architecture, and major platform integrations.",
  },
  {
    position: "2nd Digit",
    key: "ui_ux",
    label: "Major UI / UX Changes",
    shortLabel: "UI & UX",
    description:
      "New workspaces, editors, setup flows, visual layouts, and major workflow upgrades.",
  },
  {
    position: "3rd Digit",
    key: "fixes_qos",
    label: "Minor Bug Fixes & QoS",
    shortLabel: "QoS & Fixes",
    description:
      "Performance tuning, GPU/CPU efficiency, polish, stability fixes, and non-IT usability improvements.",
  },
];

export const APP_RELEASES: ReleaseEntry[] = [
  {
    version: "1.3.2",
    date: "2027-01-01",
    title:
      "FerroDesk v1.3.2 — All-6 Template Logo Auto-Placement & Standardized COMPANY LOGO Boxes",
    stage:
      "Patch Release — All-6 Template Logo Auto-Placement (Dual-Framework AMD + NVIDIA)",
    status: "released",
    summary:
      "Fixes Invoice and Local Order templates skipping automatic logo placement when their merged D3:E6 box was blank, adds structural fallback detection for empty D3:E6 and A1:B4/A1:B3 logo boxes in excel.rs, and standardizes all 6 clean, zero-PII master templates (including embedded portable templates) to use uniform COMPANY LOGO boxes.",
    frameworks: [
      "Structural fallback detection in excel::find_company_logo_cell_in_sheet for empty merged D3:E6 and A1:B4/A1:B3 header logo boxes (alongside expanded placeholder text matching) so both fresh and existing user templates receive native Excel 365 \"Place in Cell\" RichData logos",
      "Standardized D3:E6 to \"COMPANY LOGO\" across all 5 clean, zero-PII business templates (Invoice, Local Order, Quotation, Service Order Itemized, Service Order Package) matching Claim_Form_Template.xlsx — automatically re-embedded into standalone Ferrodesk-temporary.exe",
      "Always writes \"COMPANY LOGO\" into detected logo boxes when clearing or normalizing templates via sync_template_logos_smart, verified by new all-6 & empty-D3:E6 regression tests (65/65 Rust tests)",
    ],
    ui_ux: [
      "Consistent \"COMPANY LOGO\" placeholder across all 6 master templates (Quotation, Invoice, Local Order, Service Order Itemized, Service Order Package, and Expense Claim) when no company logo is uploaded",
    ],
    fixes_qos: [
      "Resolves Invoice_Template.xlsx and Local_Order_Template.xlsx silently skipping logo placement when D3:E6 had no placeholder text",
      "Resolves inconsistent casing (\"Logo Pasted here\" / \"Logo pasted here\") across Quotation and Service Order templates",
      "All 6 master templates remain 100% zero-PII with 0 embedded media/drawings/RichData",
    ],
  },
  {
    version: "1.3.1",
    date: "2027-01-01",
    title:
      "FerroDesk v1.3.1 — Embedded Blank Templates for Standalone Portable EXE & 1-Click Template Restore",
    stage:
      "Patch Release — Standalone Portable Template Fix (Dual-Framework AMD + NVIDIA)",
    status: "released",
    summary:
      "Fixes missing master Excel templates (1/6 → 6/6 Linked) when running standalone Ferrodesk-temporary.exe on a fresh PC by embedding all 5 clean, zero-PII blank QT/INV/LO/SO templates (~71 KB) directly into the Rust binary, adding upgrade auto-sync for existing Company Setup & logos, and adding a 1-click Restore Missing Templates button in Business Filings.",
    frameworks: [
      "Compile-time embedded blank master templates (EMBEDDED_MASTER_TEMPLATES via include_bytes!) in workspace.rs (~71 KB total) so standalone Ferrodesk-temporary.exe seeds all 6/6 templates offline without an adjacent NSIS templates/ folder",
      "Automatic Company Setup & dual Place-in-Cell logo re-sync on startup when missing templates are restored on an already-configured PC",
      "New restore_missing_templates Tauri IPC command and compile-time zero-PII / zero-asset ZIP guard unit test",
    ],
    ui_ux: [
      "Added 1-click amber Restore Missing Templates button in Business Filings whenever any master template is missing",
    ],
    fixes_qos: [
      "Resolves fresh-device standalone Ferrodesk-temporary.exe showing 1/6 Linked (only Claim_Form_Template.xlsx) instead of 6/6 Linked",
      "Non-destructive seeding invariant preserved: existing customized user templates are never overwritten",
    ],
  },
  {
    version: "1.3.0",
    date: "2027-01-01",
    title:
      "FerroDesk v1.3.0 — GridCraft 90% Excel Parity, Native Excel 365 Place-in-Cell Logos & Hybrid A4 Overflow Claims",
    stage:
      "Dual-Framework Release — AMD Lemonade + NVIDIA CUDA (Ferrodesk_installation.exe & Ferrodesk-temporary.exe)",
    status: "released",
    summary:
      "Major GridCraft & Claims upgrade delivering 90%+ Excel parity (9-tab Ribbon, 55+ formulas, native 50–200% zoom, image paste & Place-in-Cell/over-Cells toggle), native Excel 365 RichData Place-in-Cell Smart Dual-Logo auto-placement, and the 6-sheet Hybrid A4 Claim Form with live Filing sync — shipping both Ferrodesk_installation.exe and Ferrodesk-temporary.exe.",
    frameworks: [
      "Dual-Framework Windows binaries (--no-default-features --features ai-lemonade,ai-cuda): Ferrodesk_installation.exe (NSIS perMachine installer + Claims/ dir + embedded 2-mode Uninstall.exe) and Ferrodesk-temporary.exe (portable/direct-run)",
      "6-sheet Hybrid A4 Templete/Claim_Form_Template.xlsx (Portrait Claim Summary & Company Setup, Landscape Travel & Mileage + auto-hiding/duplicating Cont., Allowances & Lodging, Misc & Purchases), configurable Mileage Rate (default RM 0.60/km), and two-way live sync of SUBMITTED claims into Document Filing Records (.xlsx + A4 PDF export)",
      "Native Excel 365 \"Place in Cell\" RichData OOXML auto-placement (xl/metadata.xml, xl/richData/*, HasRichDataType=True, Shapes=0) paired with Smart Dual-Logo aspect-ratio engine (Landscape >1.15:1, Square/Portrait ≤1.15:1, SVG/WebP→PNG rasterization, per-sheet log-ratio matcher)",
      "Upgraded GridCraft-compatible pure-Rust formula engine (55+ Excel functions, live cross-sheet recalc, cycle detection, Fill-Down shifter) crediting GridCraft by ArtCraft (storytold/gridcraft, MIT OR Apache-2.0)",
    ],
    ui_ux: [
      "GridCraft Spreadsheet Studio (90%+ Excel parity): Light Excel-paper default + 1-click Dark/Light toggle, full 9-tab Ribbon (0 dead buttons), native 50–200% zoom scaling with glued sticky headers & Freeze Panes, Excel right-click context menu, Formula Bar Tab/Enter commit-and-move, Find & Replace, Format Painter, and Data Validation",
      "GridCraft image rendering & Excel-style toggle: renders both \"Place in Cell\" RichData (with Formula Bar [img] chip) and \"Place over Cells\" DrawingML images (drag-to-move + resize handles), Ctrl+V clipboard image paste, Insert → Picture, and floating \"Place in Cell\" ↔ \"Place over Cells\" button",
      "Smart Dual-Logo upload slots inside Company Setup & Onboarding with automatic aspect-ratio detection, instant template auto-sync, and clean logo removal restoring \"COMPANY LOGO\" boxes",
    ],
    fixes_qos: [
      "0 Formula Audit errors on RichData \"Place in Cell\" image cells (vm attribute + #VALUE! properly recognized as embedded pictures)",
      "All 6 master templates in Templete/ verified clean, blank, zero-PII, and empty of media/drawings/RichData",
      "NSIS installer creates Claims/ directory; gitignored /temp/, Claims/, Database/inventory_images/, Database/claims_archive/, and compiled Uninstall.exe",
      "0% idle GPU overhead preserved across all views",
    ],
  },
  {
    version: "1.2.0",
    date: "2026-12-30",
    title:
      "FerroDesk v1.2.0 — Expense Claims PDF Auto-Tally, Initial Built-In GridCraft & Full Warehouse Suite",
    stage:
      "Internal Milestone — Claims, GridCraft & Warehouse Foundation (Dual AI AMD + NVIDIA)",
    status: "released",
    summary:
      "Introduced Expense Claims PDF auto-tally verification & LHDN TCC posting, the initial pure-Rust GridCraft spreadsheet studio (MIT/Apache-2.0 attribution), and the full Warehouse & Stock Inventory suite with Batch, Perishable Mfg/Exp FEFO, and Serialized S/N tracking.",
    frameworks: [
      "Initial GridCraft-compatible pure-Rust formula evaluator, cross-sheet recalculator & fill-down shifter (crediting ArtCraft storytold/gridcraft, MIT OR Apache-2.0)",
      "Pure-Rust FlateDecode PDF content-stream parser & deterministic integer-sen tally verifier for submitted claim_form.pdf files",
      "6th linked workspace template: Templete/Claim_Form_Template.xlsx with automatic Company Setup sync",
      "New SQLite tables: app_sequences, expense_claims, expense_claim_items, inventory_items, inventory_serials, and inventory_movements",
    ],
    ui_ux: [
      "Hybrid A + B + C GridCraft Studio with multi-tab Ribbon, Name Box, Formula Bar, bottom Excel sheet tabs & visible/hover attribution links",
      "Expense Claims view with Claims/ folder watcher, drag-and-drop PDF dropzone, KPI strip & live right-hand PDF Auto-Tally Inspector",
      "Warehouse & Stock Inventory with Card/Table toggle, manual photo upload, Batch/Perishable/Serialized S/N flags, S/N registry, Stock In/Out history & Pick from Warehouse inside FilingBuilderModal",
    ],
    fixes_qos: [
      "Fixed legacy claim workbook formula/range defects (no skipped first row, automatic mileage/toll columns, advance subtracted properly)",
      "Added /temp/, Claims/, Database/inventory_images/, and Database/claims_archive/ to .gitignore",
      "0% idle GPU overhead preserved across GridCraft, Expense Claims, and Warehouse views",
    ],
  },
  {
    version: "1.1.1",
    date: "2026-12-26",
    title:
      "FerroDesk v1.1.1 — Dual-Framework Edition (AMD + NVIDIA) & Full Non-IT Clean Mode",
    stage:
      "Dual-Framework Release — AMD Lemonade + NVIDIA CUDA (--features ai-lemonade,ai-cuda); Intel OpenVINO upcoming",
    status: "released",
    summary:
      "Ships a unified Dual-Framework Windows release supporting both AMD Lemonade / Ryzen AI NPU and managed NVIDIA CUDA local inference, paired with a completely jargon-free Non-IT Clean Mode.",
    frameworks: [
      "Dual-Framework Windows FerroDesk.exe & Setup.exe compiled with --features ai-lemonade,ai-cuda supporting both AMD Lemonade / Ryzen AI XDNA 1 NPU and NVIDIA CUDA",
      "Managed NVIDIA CUDA runtime with 1-click llama-server auto-downloader into %LOCALAPPDATA%\\FerroDesk\\bin\\llama-cuda and streaming Hugging Face GGUF downloads into %LOCALAPPDATA%\\FerroDesk\\models\\gguf",
      "Dedicated Python cuda_worker (PyTorch CUDA + ONNX Runtime GPU) for sub-millisecond bilingual LHDN categorization, deliberation, and GPU benchmarking with clean VRAM release on exit",
    ],
    ui_ux: [
      "Full Non-IT Clean Mode when Developer Mode is OFF: plain-English Recommended / Available / Not supported model badges, unified friendly Local AI Engine card, and zero CUDA/Lemonade/VRAM/CLI jargon",
      "Developer Mode ON preserves full technical telemetry: multi-GPU ? hover tooltip (GPU0 Dedicated / GPU1 Integrated APU), Multi-Vendor AI Framework switcher, live VRAM headroom, and GPU/NPU benchmarks",
      "Hardware-adaptive Settings & Analytics views with live GGUF download progress bars and instant SQLite-persisted model selection synced across tabs",
    ],
    fixes_qos: [
      "Fixed Windows NPU detection false-positive (USB Input Device) and virtual display adapter priority filtering (Meta Virtual Monitor / extension Graphics Adapter)",
      "Cleaned dedicated GPU accelerator tag to concise RTX3080 (removing misleading IGPU_ prefix on dedicated GPUs)",
      "Eliminated rapid-click and pre-mount IPC race conditions on model switching with serialized save queues and monotonic sequence guards",
    ],
  },
  {
    version: "0.1.0",
    date: "2026-12-24",
    title:
      "FerroDesk First Public Baseline — Modular AI, Onboarding, Hybrid XLSX Studio & Ethical Installer",
    stage:
      "Modular AI Baseline (OpenVINO • CUDA • Lemonade • Cloud-Only)",
    status: "released",
    summary:
      "Neutral, local-first desktop business automation suite built on Rust + Tauri v2 + React 19 with SQLite WAL ledger, pure-Rust OOXML engine, and modular hardware-aware AI.",
    frameworks: [
      "Live Windows Hardware Probe detecting CPU cores, GPU/VRAM, NPU, system RAM, and installed AI runtimes with automatic framework recommendation",
      "Pluggable AiBackendAdapter with Cargo feature-flag isolation: Intel OpenVINO, NVIDIA CUDA, AMD Lemonade / Ryzen AI, and Cloud-Only modes",
      "Pure-Rust zero-COM OOXML spreadsheet engine preserving workbook styles, formulas, merged cells, sharedStrings parity, and calcChain integrity",
      "Ethical Windows Setup.exe (Admin UAC, custom Templates directory + Workspace ACL) and two-mode Uninstall.exe (Keep Data vs Wipe All with 1-click ZIP backup)",
    ],
    ui_ux: [
      "Refined glassmorphic Startup Splash Screen with live boot stages, progress indicator, and smooth fade-out",
      "4-Step First-Timer Company Setup & optional Logo Wizard (empty logo by default) with 1-click Restore Existing Database / Backup support",
      "Hybrid XLSX Studio featuring an in-app multi-sheet grid editor alongside one-click Open in Excel / LibreOffice and Reload & Sync",
      "FerroDesk neutral branding across Sidebar, TopBar, and workspace shell with dynamic company monogram or uploaded logo",
      "In-app What's New & Release Notes timeline with systematic v[Framework].[MajorUI].[FixQoS] category filtering",
    ],
    fixes_qos: [
      "Event-driven calm-weather canvas idle pause eliminating ~40% idle iGPU compositing overhead behind frosted glass",
      "Reduced-motion & QoS-aware transitions across Splash, Onboarding, and modal overlays for both Dark and Light modes",
      "Clean Non-IT Mode hiding low-level hardware/kernel telemetry unless Developer Mode is enabled",
      "Zero-flicker real-time curtain scrubbing and deterministic integer-sen SQLite accounting integrity checks",
    ],
  },
  {
    version: "2.0.0",
    date: "Roadmap Preview",
    title:
      "Unified 3-Vendor Distribution (OpenVINO + CUDA + Lemonade) & Online Modular Resource Manifest",
    stage:
      "Planned Major Milestone — Merging Intel OpenVINO + NVIDIA CUDA + AMD Lemonade Online",
    status: "roadmap",
    summary:
      "Consolidates all three hardware AI backends into a single FerroDesk installer with on-demand runtime downloads, direct Malaysia LHDN MyInvois integration, and optional encrypted sync.",
    frameworks: [
      "Unified online modular resource manifest allowing one-click in-app installation of Intel OpenVINO, NVIDIA CUDA, or AMD Lemonade runtimes without separate builds",
      "Direct Malaysia LHDN MyInvois e-Invoice API submission, validation, and QR receipt archival",
      "Optional end-to-end encrypted workspace snapshot sync for multi-device disaster recovery",
    ],
    ui_ux: [
      "Full bilingual English (EN) & Bahasa Malaysia (BM) interface translation across all views and generated documents",
      "Interactive AI Runtime Manager with live model download progress, VRAM budget meter, and benchmark verification",
      "Custom invoice & quotation template designer with live PDF preview",
    ],
    fixes_qos: [
      "Automated delta backups on schema migration with one-click rollback",
      "Signed auto-updater channel with staged rollout verification",
    ],
  },
];
