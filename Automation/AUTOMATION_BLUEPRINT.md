# FerroDesk — Master Architecture & Blueprint

> **Product**: FerroDesk (`ferro-desk`, `v1.3.0`) — Published by **ADMNZ**
> **Workspace Root**: `<WORKSPACE_ROOT>` (resolved dynamically via `workspace::resolve_ssm_root()`)
> **Status**: Active `v1.3.0` Dual-Framework Release (`Ferrodesk_installation.exe` & `Ferrodesk-temporary.exe`)

---

## 1. Multi-Vendor Hardware & Toolchain Profile

FerroDesk probes hardware dynamically at install time and startup (`hardware::detect_hardware()`):

| Component | Detection / Supported Profile | Role in FerroDesk |
|---|---|---|
| **CPU** | Modern x64 multi-core CPU | Rust Tauri backend, pure-Rust OOXML `.xlsx` generation, SQLite WAL |
| **GPU / iGPU** | Intel Arc / NVIDIA CUDA / AMD Radeon iGPU | Local LLM acceleration (OpenVINO / CUDA / Lemonade) + GPU-composited UI |
| **NPU** | Intel AI Boost / AMD Ryzen AI (XDNA) | Ultra-low-power ONNX background ML (embeddings, tagging, classification) |
| **Rust** | Rust 2021 Edition (`rustc` / `cargo`) | Native Tauri v2 backend (zero Electron RAM/CPU bloat) |
| **Node.js** | Node.js LTS (`npm`) | React 19 + TypeScript + Tailwind v4 UI |
| **Python** | Python 3.11+ (optional) | Optional local ONNX embedding worker |

---

## 2. System Architecture (Tauri v2: Rust + React 19)

FerroDesk uses **Tauri v2** instead of Electron:
- **Frontend (React 19 + TypeScript + Tailwind CSS v4 + Recharts)** rendered via Windows native WebView2 (~12 MB footprint, near-zero idle CPU/GPU when calm weather settles).
- **Backend (Rust + Tokio async worker pool)** handles database queries, pure-Rust OOXML `.xlsx` template injection, PDF export, TCC tax calculations, hardware probing, and AI routing off the UI thread.

```mermaid
flowchart TB
    subgraph UI["Tauri v2 Frontend — React 19 + TypeScript + Tailwind (Dark Default / Light Toggle)"]
        Nav["Sidebar: Filings | XLSX Studio | Cashflow & TCC | Assets | Customers | Analytics & AI"]
        Anim["Background Activity Bar: Aurora Glow / Orbital Spinner / Pulse Halo"]
        Charts["Detailed Business Statistics & Interactive Charts"]
    end

    subgraph Rust["Rust Backend (Tokio Async Runtime — Low CPU Footprint)"]
        FilingEng["Pure-Rust OOXML Engine (zip + XML parity)"]
        PdfExp["Optional PDF Exporter (Excel COM / LibreOffice)"]
        TaxEng["Malaysia LHDN Form B, Schedule 3 CA & TCC Engine"]
        DBLayer["SQLite WAL Repository Layer (Integer sen math)"]
        AIRouter["Pluggable AiBackendAdapter (Cargo Feature Flags)"]
    end

    subgraph Storage["Workspace Folders (<WORKSPACE_ROOT>)"]
        Tmpl["Templete/*.xlsx (5 Normalized Master Templates)"]
        OutDocs["Quatation/, Invoice/, Local Order/, Service Order/"]
        DB["Database/workspace.db (SQLite WAL -> Cloud PostgreSQL)"]
        Receipts["Database/receipts/ (7-Year TCC Proofs)"]
    end

    subgraph AI["Modular Multi-Vendor Edge & Cloud AI"]
        OVN["Intel OpenVINO (AUTO:NPU,GPU,CPU)"]
        CUDA["NVIDIA CUDA (nvidia-smi / local server)"]
        LEM["AMD Lemonade / Ryzen AI (13305 / 13306)"]
        CloudAI["Pluggable Cloud AI API (Gemini / OpenAI-compat)"]
    end

    UI <-->|"Tauri v2 IPC Commands & Event Streams"| Rust
    FilingEng --> Tmpl
    FilingEng --> OutDocs
    PdfExp --> OutDocs
    DBLayer <--> DB
    TaxEng <--> DBLayer
    TaxEng --> Receipts
    AIRouter --> OVN
    AIRouter --> CUDA
    AIRouter --> LEM
    AIRouter --> CloudAI
```

---

## 3. Workspace & Template Linking Contract

Machine-readable defaults live in [workspace.config.json](config/workspace.config.json).

```text
<WORKSPACE_ROOT>/
├── Automation/                          <-- Tauri v2 app (React 19 + Rust)
│   ├── AUTOMATION_BLUEPRINT.md          <-- Master architecture & spec (this file)
│   ├── config/workspace.config.json     <-- Paths, 5 template cell maps, DB & AI config
│   └── design/UI_DESIGN_TOKENS.json     <-- Dark/Light palette & GPU animation tokens
├── Database/                            <-- Local DB, migrations, backups, TCC proofs
│   ├── README.md                        <-- Local SQLite & server PostgreSQL guide
│   ├── migrations/001_initial_schema.sql
│   ├── backups/                         <-- Auto-snapshots before filings/migrations
│   └── receipts/                        <-- 7-year LHDN TCC receipts & payment slips
├── Templete/                            <-- 5 Blank Master Templates (logo-free by default)
│   ├── Quotation_Template.xlsx
│   ├── Invoice_Template.xlsx
│   ├── Local_Order_Template.xlsx
│   ├── Service_Order_Itemized_Template.xlsx
│   └── Service_Order_Package_Template.xlsx
├── Quatation/                           <-- Generated QT-COMP-XXXX_Quotation.xlsx/.pdf
├── Invoice/                             <-- Generated INV-COMP-XXXX_Invoice.xlsx/.pdf
├── Local Order/                         <-- Generated LO-COMP-XXXX_Local_Order.xlsx/.pdf
└── Service Order/                       <-- Generated SO-COMP-XXXX_Service_Order.xlsx/.pdf
```

### Key Filing Automation Workflows
1. **Quick Fill-in-the-Blank Form**: Pick document type (`QT`, `INV`, `LO`, `SO Itemized`, `SO Package`) → select Customer/Supplier → auto-assign next sequence number (`QT-COMP-0001`, `INV-COMP-0001`, etc.) → Rust clones the normalized `.xlsx` template from `Templete/` preserving styles, print area, `sharedStrings.xml`/`calcChain.xml` parity, and optional embedded logo.
2. **Hybrid XLSX Studio**: Edit multi-sheet values and raw OOXML formulas directly in-app, or launch natively in Excel/LibreOffice and click **Reload & Sync**.
3. **1-Click Document Conversion**:
   - `Quotation` → **Convert to Invoice** (auto-fills `Quotation Ref.` in `E12` and links `source_doc_id`).
   - `Quotation` → **Convert to Service Order (Itemized or Package)**.
4. **Automatic Cashflow Sync**:
   - Marking an **Invoice** as `Paid` inserts a verified `INFLOW` entry in `cashflow_entries`.
   - Marking a **Local Order** as `Delivered / Completed` prompts 1-click recording as `OUTFLOW` (`EXP_COGS` or `EXP_ASSET_CAPEX`).

---

## 4. Database Portability Strategy (Local → Server)

Schema file: [001_initial_schema.sql](../Database/migrations/001_initial_schema.sql)

- **Exact Integer `sen` Math:** All monetary values (`subtotal_sen`, `amount_sen`, `purchase_cost_sen`, `residual_exp_sen`) are stored as `INTEGER` sen (`RM 185.61` = `18561`), eliminating floating-point rounding drift.
- **Zero-Daemon Local Default:** SQLite 3 in WAL mode (`Database/workspace.db`, with automatic backward-compatible detection of legacy `Database/admnz_ssm.db`).
- **Cloud-Ready ANSI Schema:** Standard SQL types and constraints allow straightforward migration to PostgreSQL (Supabase / Neon / self-hosted VPS) in future releases.

---

## 5. Malaysia LHDN TCC, Cashflow & Fixed Asset Specification

Tailored for **Malaysian SSM Sole Proprietorships / SMEs (`Form B`)** and **Tax Compliance Certificate (TCC)** eligibility:

- **Form B Profit & Loss:** Separates gross business income, COGS, Section 33 allowable expenses, and non-allowable expenses (automatically added back for Adjusted Business Income).
- **7-Year Audit Trail:** Receipts saved under `Database/receipts/<year>/` with coverage indicators.
- **LHDN MyInvois Readiness:** `company_profile` and `contacts` store `lhdn_tin`, `msic_code`, `ssm_or_ic_no`, `sst_registered`, and `sst_reg_no`.
- **Schedule 3 Capital Allowances:** Tracks `ICT_COMPUTER` (20% IA / 40% AA), `GENERAL_PLANT` (20% / 14%), `OFFICE_EQUIPMENT` (20% / 10%), `MOTOR_VEHICLE` (20% / 20%), and `SMALL_VALUE_ASSET` (100% immediate claim subject to statutory caps).
- **TCC Readiness Score & Export:** Live checklist tracking Form B filing, CP500 status, tax arrears, SSM renewal, receipt coverage, and 1-click **TCC Tax Pack Export**.

---

## 6. Modular Multi-Vendor AI Architecture

Behind Cargo feature flags in `Automation/src-tauri/Cargo.toml`:
- `ai-openvino` — Intel OpenVINO (`AUTO:NPU,GPU,CPU`)
- `ai-cuda` — NVIDIA CUDA (`nvidia-smi` + local server endpoint)
- `ai-lemonade` — AMD Lemonade / Ryzen AI (`13305` / `13306`, routing 4B+ chat LLMs to iGPU/Cloud and small INT8/ONNX embeddings to XDNA 1 via `VitisAIExecutionProvider`)
- `ai-all` (default) — enables all three backends

---

## 7. UI/UX & GPU-Composited QoS

Design tokens live in [UI_DESIGN_TOKENS.json](design/UI_DESIGN_TOKENS.json).

- **Dark Mode (Default) & Light Mode Toggle** with frosted glass shell.
- **Event-Driven GPU Idle Pause:** Ambient canvas runs at `dpr = 1` capped at ~30 FPS only during active rain/thunder/transitions and pauses completely when calm weather settles.
- **Static Ceiling Studio Downlights:** Pure CSS optical stack costing zero idle GPU cycles.
- **Offscreen Curtain Frame Buffer:** Smooth zero-flicker cloth curtain scrubbing.

---

## 8. Operations, GridCraft, Dual-Logo & Warehouse Suite (`v1.3.0` / `v1.2.0`)

- **Hybrid A4 Expense Claims & Live Filing Sync (`src-tauri/src/claims.rs`, `src/views/ExpenseClaimsView.tsx`):** Clean 6-sheet `Templete/Claim_Form_Template.xlsx` (Portrait A4 `Claim Summary` & `Company Setup`, Landscape A4 `Travel & Mileage`, auto-hiding / auto-duplicating `Travel & Mileage (Cont.)`, `Allowances & Lodging`, and `Misc & Purchases`), configurable Mileage Rate (default RM 0.60/km), merged empty `COMPANY LOGO` boxes, pure-Rust `FlateDecode` PDF parser scanning `<Workspace>/Claims/*.pdf` and drag-and-drop uploads, integer-`sen` auto-tally (`VERIFIED_MATCH` vs `MISMATCH_FLAGGED`), archiving in `Database/claims_archive/`, and two-way live sync of `SUBMITTED` claims into Document Filing Records (`.xlsx` + A4 PDF export).
- **GridCraft Spreadsheet Studio (`src-tauri/src/gridcraft_engine.rs`, `src/views/GridCraftView.tsx`):** 90%+ Excel parity with Light Excel-paper default + Dark/Light toggle, full 9-tab Ribbon (0 dead buttons), 55+ Excel formulas, live cross-sheet recalc, relative-reference Fill-Down shifting, native 50–200% zoom with glued sticky headers & Freeze Panes, right-click context menu, Formula Bar `Tab`/`Enter` commit-and-move, Find & Replace, Format Painter, Data Validation, **`Place in Cell` RichData + `Place over Cells` DrawingML image rendering, `Ctrl+V` paste, `Insert → Picture`, and floating toggle button**. Prominently credits **[GridCraft by ArtCraft](https://getartcraft.com/apps/gridcraft)** ([Wiki](https://craft.wiki/apps/gridcraft/overview/), `storytold/gridcraft`, MIT OR Apache-2.0).
- **Smart Dual-Logo Aspect-Ratio Engine & Native Excel 365 "Place in Cell" (`excel.rs`, `company.rs`):** Landscape (`>1.15:1`) + Square/Portrait (`≤1.15:1`) upload slots, SVG/WebP→PNG rasterization, per-sheet log-ratio matcher, and native Excel 365 RichData embedding (`xl/metadata.xml`, `xl/richData/*`, `HasRichDataType=True`, `Shapes=0`).
- **Full Warehouse & Stock Inventory (`src-tauri/src/inventory.rs`, `src/views/WarehouseView.tsx`):** Tracks SKUs, quantity, min reorder alerts, Cost vs Sell price (integer `sen`), Bin/Rack, Supplier link, manual photo upload (`Database/inventory_images/`), conditional **`Batch`**, **`Perishable`** (`manufacture_date` + `expired_date` FEFO 30-day alerts), and **`Serialized (S/N)`** tracking (`inventory_serials`), immutable `inventory_movements` ledger, Filing & Claim restock hooks, and **Pick from Warehouse** inside `FilingBuilderModal.tsx`.
