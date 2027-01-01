# Changelog

All notable changes to **FerroDesk** (`ferro-desk`) are documented in this file.

## Systematic Versioning Scheme

Releases follow a strict 3-bucket scheme:

**`v<Frameworks/Integrations>.<Major UI/UX>.<Minor Fix & QoS>`**

| Bucket | Position | Meaning | Examples |
| :--- | :--- | :--- | :--- |
| **Frameworks / Integrations** | `MAJOR` (`vX.0.0`) | Modular AI runtime integrations, hardware backends, installer distribution merges, or major external protocol integrations. | `v0.x.x` = standalone single-vendor preview stage; `v1.x.x` = Dual-Framework AMD Lemonade + NVIDIA CUDA distribution. |
| **Major UI / UX** | `MINOR` (`vX.Y.0`) | New user-facing workflows, redesigns, major views, or onboarding/editor suites. | `v0.1.0` = baseline suite (Onboarding, Hybrid XLSX Studio, City Window Glass UI); `v1.1.x` = Full Non-IT Clean Mode & hardware-adaptive AI UI. |
| **Minor Fix & QoS** | `PATCH` (`vX.Y.Z`) | Bug fixes, GPU/CPU efficiency tuning, OOXML edge cases, accessibility, and Quality-of-Service polish. | `v1.1.1` = NPU regex fix, virtual GPU filtering, concise GPU tags & serialized IPC race fixes. |

Machine-readable release metadata is maintained in [docs/releases/versions.json](docs/releases/versions.json) and mirrored in `Automation/src/data/versions.ts` (which powers the in-app **What's New** modal).

---

## [1.3.2] - 2027-01-01

**Edition:** **All-6 Template Logo Auto-Placement & Standardized `COMPANY LOGO` Boxes** (`--no-default-features --features ai-lemonade,ai-cuda`)  
**Download:** [FerroDesk v1.3.2 Release](https://github.com/ADMiNZ17/FerroDesk/releases/tag/v1.3.2) — **`Ferrodesk_installation.exe`** • **`Ferrodesk-temporary.exe`** • **`SHA256SUMS.txt`**

### Frameworks / Integrations
- Added structural fallback detection in `excel::find_company_logo_cell_in_sheet` (`src-tauri/src/excel.rs`) for empty merged `D3:E6` and `A1:B4`/`A1:B3` header logo boxes (alongside expanded placeholder text matching) so both fresh and existing user templates reliably receive native Excel 365 **"Place in Cell"** RichData logos.
- Standardized `D3:E6` to `"COMPANY LOGO"` across all 5 clean, zero-PII business templates (`Invoice`, `Local Order`, `Quotation`, `Service Order Itemized`, `Service Order Package`) matching `Claim_Form_Template.xlsx`, automatically re-embedded into standalone `Ferrodesk-temporary.exe`.
- Updated `sync_template_logos_smart` to always write `"COMPANY LOGO"` into detected logo boxes when clearing or normalizing templates, verified by new all-6 and empty-`D3:E6` regression tests (**65/65** Rust tests).

### Major UI / UX
- Uniform **`COMPANY LOGO`** placeholder across all 6 master templates when no company logo is uploaded.

### Minor Fixes & QoS
- Resolves `Invoice_Template.xlsx` and `Local_Order_Template.xlsx` skipping automatic logo placement when their merged `D3:E6` cell had no placeholder text.
- Eliminates inconsistent placeholder casing (`"Logo Pasted here"` / `"Logo pasted here"`) while keeping all 6 master templates 100% zero-PII with 0 embedded media/drawings/RichData.

---

## [1.3.1] - 2027-01-01

**Edition:** **Embedded Blank Templates Patch (Portable 6/6 Fix)** (`--no-default-features --features ai-lemonade,ai-cuda`)  
**Download:** [FerroDesk v1.3.1 Release](https://github.com/ADMiNZ17/FerroDesk/releases/tag/v1.3.1) — **`Ferrodesk_installation.exe`** • **`Ferrodesk-temporary.exe`** • **`SHA256SUMS.txt`**

### Frameworks / Integrations
- Embedded all 5 clean, blank, zero-PII master Excel templates (`Quotation`, `Invoice`, `Local Order`, `Service Order Itemized`, `Service Order Package` — ~71 KB total) directly into the Rust binary via `include_bytes!` (`EMBEDDED_MASTER_TEMPLATES` in `workspace.rs`), fixing standalone **`Ferrodesk-temporary.exe`** showing `1/6 Linked` on fresh PCs.
- Added `workspace::ensure_all_master_templates()` and startup auto-sync in `lib.rs`: if any missing templates are newly seeded on an already-configured PC (`setup_completed == true`), `company::sync_all_templates_company_and_logos()` runs automatically to populate `Company Setup` and dual `"Place in Cell"` logos.
- Added `restore_missing_templates` Tauri IPC command and compile-time zero-PII / zero-asset ZIP guard unit tests.

### Major UI / UX
- Added a 1-click amber **`Restore Missing Templates`** button in **Business Filings** (`FilingsView.tsx`) whenever any master template is missing.

### Minor Fixes & QoS
- Resolves fresh-device standalone `Ferrodesk-temporary.exe` missing 5 of 6 master templates (`1/6` → **`6/6 Linked`**).
- Strictly non-destructive: existing customized user templates are never overwritten.

---

## [1.3.0] - 2027-01-01

**Edition:** **GridCraft 90% Excel Parity, Native Excel 365 Place-in-Cell Logos & Hybrid A4 Overflow Claims** (`--no-default-features --features ai-lemonade,ai-cuda`)  
**Download:** [FerroDesk v1.3.0 Release](https://github.com/ADMiNZ17/FerroDesk/releases/tag/v1.3.0) — **`Ferrodesk_installation.exe`** • **`Ferrodesk-temporary.exe`** • **`SHA256SUMS.txt`**

### Frameworks / Integrations
- Ships **Dual-Framework Windows binaries** (`--no-default-features --features ai-lemonade,ai-cuda`): **`Ferrodesk_installation.exe`** (ethical `perMachine` NSIS installer with Admin UAC, template folder picker, narrow ACLs, `Claims/` creation & embedded 2-mode `Uninstall.exe`) and **`Ferrodesk-temporary.exe`** (standalone portable / direct-run binary).
- **6-Sheet Hybrid A4 Claim Form & Live Filing Sync** (`src-tauri/src/claims.rs`): Clean blank `Templete/Claim_Form_Template.xlsx` (Portrait A4 `Claim Summary` & `Company Setup`, Landscape A4 `Travel & Mileage`, auto-hiding / auto-duplicating `Travel & Mileage (Cont.)`, `Allowances & Lodging`, and `Misc & Purchases`), merged empty `COMPANY LOGO` boxes, configurable Mileage Rate (default **RM 0.60/km**), pure-Rust `FlateDecode` `claim_form.pdf` auto-tally, and **two-way live sync** of `SUBMITTED` claims into **Document Filing Records** with generated `.xlsx` + A4 PDF export.
- **Smart Dual-Logo Aspect-Ratio Engine & Native Excel 365 "Place in Cell" Auto-Placement** (`excel.rs`, `company.rs`): Landscape (`>1.15:1`) + Square/Portrait (`≤1.15:1`) upload slots with automatic aspect-ratio detection, SVG/WebP→PNG rasterization, per-sheet log-ratio matcher, and native Excel 365 RichData `"Place in Cell"` embedding (`xl/metadata.xml`, `xl/richData/*`, `HasRichDataType=True`, `Shapes=0`), keeping `embed_over_cells_drawing` for GridCraft `"over_cells"` toggling.
- Upgraded **GridCraft-compatible pure-Rust formula engine** (`src-tauri/src/gridcraft_engine.rs`) to **55+ Excel formulas**, live cross-sheet recalculation, cycle detection, and relative-reference Fill-Down shifting — crediting open-source **[GridCraft by ArtCraft](https://getartcraft.com/apps/gridcraft)** ([Wiki](https://craft.wiki/apps/gridcraft/overview/), `storytold/gridcraft`, dual-licensed **MIT OR Apache-2.0**).

### Major UI / UX
- **GridCraft Spreadsheet Studio (`src/views/GridCraftView.tsx`) — 90%+ Excel Parity**: Light Excel-paper default + 1-click Dark/Light toggle, full 9-tab Ribbon (0 dead buttons), native 50–200% zoom scaling with glued sticky headers & Freeze Panes, Excel right-click context menu, Formula Bar `Tab`/`Enter` commit-and-move, Find & Replace, Format Painter, Data Validation, and always-visible **`Powered by GridCraft`** pill with hover attribution card & clickable links.
- **GridCraft Image Rendering, Paste & Toggle**: Renders both **`Place in Cell`** RichData (with Formula Bar `[img]` chip) and **`Place over Cells`** DrawingML images (drag-to-move + resize handles), **`Ctrl+V`** clipboard image paste, **`Insert → Picture`**, and the floating **`Place in Cell` ↔ `Place over Cells`** button.
- **Smart Dual-Logo Upload Slots** in Company Setup & Onboarding with clean removal restoring `"COMPANY LOGO"` boxes.

### Minor Fixes & QoS
- **0 Formula Audit errors** on RichData `"Place in Cell"` image cells (`vm` attribute + `#VALUE!` properly recognized as embedded pictures).
- All 6 master templates in `Templete/` sanitized as clean blank zero-PII workbooks (`xl/media/`, `xl/drawings/`, `xl/richData/` empty).
- NSIS installer (`hooks.nsh`) now creates `Claims/` alongside `Quatation/`, `Invoice/`, `Local Order/`, and `Service Order/`.
- `.gitignore` excludes `/temp/`, `temp/`, `Automation/temp/`, `Claims/`, `Database/inventory_images/`, `Database/claims_archive/`, and compiled `Uninstall.exe`.
- 0% idle GPU compositing preserved across all views.

---

## [1.2.0] - 2026-12-30

**Edition:** **Expense Claims PDF Auto-Tally, Initial Built-In GridCraft & Full Warehouse Suite** (internal milestone — shipped publicly in `v1.3.0`)

### Frameworks / Integrations
- Initial **GridCraft-compatible pure-Rust formula engine** (`src-tauri/src/gridcraft_engine.rs`) crediting open-source **[GridCraft by ArtCraft](https://getartcraft.com/apps/gridcraft)** ([Wiki](https://craft.wiki/apps/gridcraft/overview/), `storytold/gridcraft`, dual-licensed **MIT OR Apache-2.0**).
- Added pure-Rust **`claim_form.pdf` parser & deterministic integer-`sen` tally engine** (`src-tauri/src/claims.rs`) with `Claims/` folder auto-scanning, 7-year archiving under `Database/claims_archive/`, and automatic `cashflow_entries` posting for Malaysia LHDN Form B / TCC on approval.
- Added **Warehouse & Stock Inventory backend** (`src-tauri/src/inventory.rs`) with SQLite tables `inventory_items`, `inventory_serials`, `inventory_movements`, `app_sequences`, `expense_claims`, and `expense_claim_items`, offline picture uploads (`Database/inventory_images/`), conditional `Batch`, `Perishable` (`manufacture_date` + `expired_date` FEFO 30-day alerts), and `Serialized (S/N)` tracking + Filing & Claim restock hooks.
- Added safe `https://` allowlisted `open_external_url` Tauri IPC command for clickable GridCraft attribution links.

### Major UI / UX
- **Expense Claims View** (`src/views/ExpenseClaimsView.tsx`): `Claims/` folder watcher, drag-and-drop `claim_form.pdf` dropzone, 4-KPI strip, and live right-hand PDF Auto-Tally Inspector (`VERIFIED MATCH` / `MISMATCH FLAGGED`).
- **Warehouse & Stock Inventory View** (`src/views/WarehouseView.tsx`): Visual Card / Dense Table toggle, manual photo upload modal, conditional `Batch`/`Perishable`/`Serialized S/N` toggles, S/N registry, Stock In/Out history, and **Pick from Warehouse** inside `FilingBuilderModal.tsx`.

### Minor Fixes & QoS
- Fixed legacy claim workbook formula/range defects (no skipped first row, automatic mileage/toll columns, advance subtracted properly).
- Added `/temp/`, `Claims/`, `Database/inventory_images/`, and `Database/claims_archive/` to `.gitignore`.
- Updated `db::tests` (19 SQLite tables) and isolated unit tests for `claims`, `gridcraft_engine`, and `inventory`.

---
## [1.1.1] - 2026-12-26

**Edition:** **Dual-Framework Edition (AMD + NVIDIA — `--no-default-features --features ai-lemonade,ai-cuda`)**  
**Download:** [FerroDesk v1.1.1 Release](https://github.com/ADMiNZ17/FerroDesk/releases/tag/v1.1.1)  
**Upcoming Track:** Intel OpenVINO Edition (`ai-openvino`) & Unified 3-Vendor Online Resource Manifest

### Frameworks / Integrations
- Unified **Dual-Framework** Windows `FerroDesk.exe` & `Setup.exe` compiled with `npx tauri build --bundles nsis --features ai-lemonade,ai-cuda -- --no-default-features`, automatically routing to **AMD Lemonade / Ryzen AI XDNA 1 NPU** or **NVIDIA CUDA** based on detected hardware while honoring explicit user framework selections.
- Native **NVIDIA CUDA `llama-server` auto-downloader** installing into `%LOCALAPPDATA%\FerroDesk\bin\llama-cuda` with deterministic clean-exit VRAM release on application shutdown.
- **Streaming Hugging Face GGUF model downloader** saving verified quantized models into `%LOCALAPPDATA%\FerroDesk\models\gguf` with live progress telemetry.
- Optional Python **`cuda_worker`** (`Automation/cuda_worker/cuda_server.py` + `setup_cuda_worker.ps1`) powered by **PyTorch CUDA** and **ONNX Runtime GPU**, complementing the existing AMD `npu_worker` (`VitisAIExecutionProvider`).

### Major UI / UX
- **Full Non-IT Clean Mode** when Developer Mode is OFF across Settings, Analytics AI, Onboarding, Sidebar, and TopBar:
  - Plain-English **`Recommended`**, **`Available`**, and **`Not supported`** model compatibility badges with unsupported-model download guardrails.
  - Friendly single **Local AI Engine** card with 1-click setup, start/stop, and health check — zero `CUDA`, `Lemonade`, `VRAM`, `XDNA`, or CLI jargon.
- Full technical telemetry preserved whenever **Developer Mode** is ON, with hardware-adaptive Settings & Analytics views.
- **Multi-GPU `?` hover tooltip** distinguishing `GPU0 Dedicated` vs `GPU1 Integrated APU` with per-adapter VRAM details.
- **Live GGUF download progress bar** and instant persisted model selection synced across tabs.

### Minor Fixes & QoS
- Fixed Windows `\bNPU\b` regex false-positive that mistakenly matched `USB Input Device` during hardware detection.
- Added virtual display adapter priority filtering excluding `Meta Virtual Monitor` and `extension Graphics Adapter` so primary physical GPUs are always selected first.
- Condensed discrete GPU accelerator badges to concise tags (e.g., `RTX3080`) for cleaner status indicators.
- Serialized IPC model/framework switching to eliminate race conditions on rapid user toggles.

---

## [0.1.0] - 2026-12-24

**Edition:** **AMD Hardware Edition (First Release — `--features ai-lemonade`)**  
**Download:** [FerroDesk v0.1.0 Release](https://github.com/ADMiNZ17/FerroDesk/releases/tag/v0.1.0)  
**Upcoming Tracks:** NVIDIA CUDA Edition (`ai-cuda`) • Intel OpenVINO Edition (`ai-openvino`) • `v1.0.0` Unified Online Resource Manifest

### Frameworks / Integrations
- First compiled release binary built specifically for **AMD hardware** (`cargo build --release --no-default-features --features ai-lemonade`), pairing Radeon iGPU LLM inference via Lemonade (`13305`) with optional XDNA 1 NPU ONNX embeddings via `VitisAIExecutionProvider` (`13306`).
- Live Windows Hardware Check detecting CPU, GPU/VRAM, NPU, RAM, OS version, and installed AI runtimes.
- Modular pluggable `AiBackendAdapter` architecture behind Cargo feature flags (`ai-lemonade`, `ai-cuda`, `ai-openvino`, `ai-all`):
  - **AMD Lemonade / Ryzen AI** (ports `13305` / `13306`) — *Active in `v0.1.0` AMD Release*
  - **NVIDIA CUDA** (`nvidia-smi` VRAM probe + local server endpoint) — *Upcoming Edition*
  - **Intel OpenVINO** (`AUTO:NPU,GPU,CPU`) — *Upcoming Edition*
  - **Cloud-Only** mode (zero local VRAM required)
- Ethical Windows `perMachine` NSIS `Setup.exe` with Admin UAC, custom Templates & Workspace folder selection, non-destructive template copying, and narrow `Workspace` folder ACL grant (`*S-1-5-32-545:(OI)(CI)M`) so daily launches run unelevated.
- Dedicated two-mode `Uninstall.exe`: **Delete App Only** (preserves database, templates, and setup) vs **Wipe All** (mandatory backup warning, 1-click ZIP backup to Desktop, and confirmation checkbox).

### Major UI / UX
- Startup Splash / Loading screen with live initialization stages and dynamic company logo / monogram fallback.
- 4-Step First-Timer Company Setup & optional Logo entrance wizard with **Restore Existing Backup** support (`.db`, workspace folder, or `.zip`).
- Hybrid XLSX Studio: in-app multi-sheet grid editor with formula support, one-click **Open in Excel / LibreOffice**, and **Reload & Sync** back to SQLite.
- Curved glossy glass shell with live City Window Scenery, 5 symmetrical ceiling studio downlights, and Blender cloth curtains.
- In-app **What's New** modal displaying the `v[Framework].[MajorUI].[FixQoS]` release notes.

### Minor Fixes & QoS
- Event-driven calm-weather `<canvas>` idle pause behind frosted glass (`dpr = 1`, `30 FPS` active cap for rain/thunder/transitions), eliminating ~40% idle iGPU load.
- Clean Non-IT Mode hiding kernel/timing telemetry whenever Developer Mode (`testingMode`) is OFF.
- Zero-flicker real-time curtain frame scrubbing using an offscreen canvas buffer.
- 10-second Auto-Send timer edit-cancel fix when a user manually edits the prompt draft.
