# AI_CONTEXT.md — Root Repository Guide (FerroDesk)

This document gives AI coding agents and human contributors the repository map, security invariants, versioning contract, and past-mistake checklist for **FerroDesk** (`ferro-desk`, `v1.3.0`).

## Recent Additions (`v1.3.0` / `v1.2.0`)
- **`/temp/` (gitignored)**: Temporary upstream reference folder (e.g., `temp/gridcraft` MIT/Apache-2.0 source reference) and release staging (`temp/release_v1.2.0/`). Never commit or push `/temp/`.
- **Hybrid A4 Expense Claims (`src-tauri/src/claims.rs` + `ExpenseClaimsView.tsx` + `Templete/Claim_Form_Template.xlsx`)**: Clean 6-sheet template (Portrait `Claim Summary` & `Company Setup`, Landscape `Travel & Mileage` + auto-hiding/duplicating `Travel & Mileage (Cont.)`, `Allowances & Lodging`, `Misc & Purchases`), configurable Mileage Rate (default RM 0.60/km), pure-Rust `FlateDecode` `claim_form.pdf` parser & deterministic integer-`sen` tally verifier, and two-way live sync of `SUBMITTED` claims into **Document Filing Records** (`.xlsx` + A4 PDF). Submitted PDFs archive in `Database/claims_archive/` (gitignored); `Claims/` is gitignored.
- **GridCraft Studio (`src-tauri/src/gridcraft_engine.rs` + `GridCraftView.tsx`)**: Light Excel-paper default + 1-click Dark/Light toggle, 9-tab Ribbon (0 dead buttons), 55+ Excel formulas, native 50–200% zoom scaling with glued sticky headers & Freeze Panes, Excel right-click context menu, Formula Bar `Tab`/`Enter` commit-and-move, Find & Replace, Format Painter, Data Validation, **full image rendering (`Place in Cell` RichData + `Place over Cells` DrawingML), `Ctrl+V` clipboard paste, `Insert → Picture`, and floating `Place in Cell` ↔ `Place over Cells` toggle**, plus required attribution links (`https://getartcraft.com/apps/gridcraft`, `https://craft.wiki/apps/gridcraft/overview/`, MIT OR Apache-2.0). Runs purely over Rust IPC (0% idle GPU).
- **Smart Dual-Logo & Native Excel 365 "Place in Cell" (`excel.rs`, `company.rs`)**: Landscape (`>1.15:1`) + Square/Portrait (`≤1.15:1`) upload slots, SVG/WebP→PNG rasterization, per-sheet log-ratio matcher, native Excel 365 RichData `"Place in Cell"` OOXML (`xl/metadata.xml`, `xl/richData/*`, `HasRichDataType=True`, `Shapes=0`), and instant `Company Setup` + template auto-sync.
- **Warehouse & Stock (`src-tauri/src/inventory.rs` + `WarehouseView.tsx`)**: Tables `inventory_items`, `inventory_serials`, `inventory_movements` + `app_sequences` (`CLM`, `SKU`). Conditional flags: `is_batch_tracked`, `is_perishable` (`manufacture_date` + `expired_date` FEFO), `is_serialized` (`S/N`). Manual photos stored in `Database/inventory_images/` (gitignored).
- **Dual-Framework Windows Binaries (`v1.3.0`)**: `Ferrodesk_installation.exe` (NSIS installer) and `Ferrodesk-temporary.exe` (portable/direct-run), built with `--no-default-features --features ai-lemonade,ai-cuda`.

## Repository Map

```text
SSM/
├── Automation/                  # Tauri v2 desktop app (React 19 + TypeScript + Rust)
│   ├── src/                     # Frontend UI (see Automation/AI_CONTEXT.md)
│   ├── src-tauri/               # Rust backend (see Automation/src-tauri/AI_CONTEXT.md)
│   │   └── installer/           # NSIS hooks & 2-mode uninstaller (see installer/AI_CONTEXT.md)
│   ├── config/                  # Guardrails, workspace & tool configs
│   ├── design/                  # UI_DESIGN_TOKENS.json
│   └── npu_worker/              # Optional Python ONNX VitisAI XDNA 1 worker
├── Database/
│   ├── migrations/              # ANSI-portable SQLite / PostgreSQL schema migrations
│   ├── admnz_ssm.db             # [GITIGNORED] Live SQLite DB
│   ├── backups/                 # [GITIGNORED] Backup archives
│   ├── receipts/                # [GITIGNORED] 7-year LHDN audit receipts
│   ├── chat_logs/               # [GITIGNORED] Archived AI chat logs
│   └── branding/                # [GITIGNORED] Uploaded company logo
├── Templete/                    # Blank/master OOXML Excel templates (audit for PII before public push!)
├── Quatation/  Quotations/      # [GITIGNORED] Generated quotation outputs
├── Invoice/    Exports/         # [GITIGNORED] Generated invoice/export outputs
├── Local Order/ Service Order/  # [GITIGNORED] Generated LO / SO outputs
├── Workspace/                   # [GITIGNORED] Runtime user workspace
├── laptop-mcp-bridge/           # [GITIGNORED] Optional local MCP bridge & secrets
├── docs/
│   ├── releases/                # Versioning guide & versions.json mirror
│   └── ai-handoff/              # SWARM_COMMUNICATION_LOG.md
├── CHANGELOG.md
├── LICENSE                      # MIT (Published by ADMNZ)
└── README.md                    # Flagship multi-audience documentation
```

## Critical Invariants & Past Mistakes (Do Not Repeat)

| Area | Mistake / Trap | Required Practice |
| :--- | :--- | :--- |
| **WebView2 GPU Load** | `backdrop-filter: blur(22px)` over a 60 FPS `<canvas>` pegged iGPU at ~40% idle | Keep `dpr = 1`, `30 FPS` active cap, and event-driven idle pause in `CityWindowScenery.tsx`. |
| **XDNA 1 4B LLM Limit** | 4B chat LLMs fail / are unsupported on AMD XDNA 1 NPU in Lemonade | Route chat LLMs to iGPU (e.g., 780M) / GPU / Cloud; use `VitisAIExecutionProvider` on XDNA 1 only for small INT8/ONNX models (port `13306`). |
| **OOXML Corruption** | Editing `.xlsx` without updating `sharedStrings.xml` or `calcChain.xml` triggers Excel repair dialogs | Enforce exact `count`/`uniqueCount` and 1-to-1 `calcChain.xml` parity; preserve `xl/media/`, `drawings/`, `richData/`, `metadata.xml`, and `si="0"` shared formulas. |
| **Logo-Free Templates** | Deleting `xl/media/image1.png` breaks Excel drawing XML relationships | Swap in a valid **transparent 1×1 PNG** placeholder when no custom company logo is uploaded. |
| **PowerShell 5.1 Syntax** | Using `&&` / `||` or POSIX utilities (`head`, `grep`, `rm -rf`) fails on Windows PowerShell 5.1 | Chain commands with `;` and check `$LASTEXITCODE`; use native PowerShell cmdlets. |
| **Windows MSVC `link.exe`** | Running `cargo test` without MSVC environment causes missing `link.exe` / C toolchain errors | Run Cargo builds/tests inside the Visual Studio MSVC developer shell when linking bundled SQLite/TLS. |
| **Program Files Write ACL** | Putting user `Workspace` under `Program Files` without narrow ACL triggers UAC on every launch | Grant `*S-1-5-32-545:(OI)(CI)M` **only** on the `Workspace` subfolder in `hooks.nsh`. |

## Strict PII & Git Gate Rules

1. **NEVER commit real personal/private data** — no API keys, bank account numbers, real customer/client names, phone numbers, home addresses, personal emails, or SSM registration numbers from any live DB.
2. **Use synthetic placeholders only** (e.g., `ACME SERVICES SDN BHD`, `202401000000`, `your-email@example.com`, `0120000000`).
3. **Never commit runtime state or large artifacts:** `Database/*.db*`, `Workspace/`, `Exports/`, `*.pdf`, `*.onnx`, `*.gguf`, `*.bin`, `*.safetensors`, `*.exe`, `*.msi`, `**/.env`, `laptop-mcp-bridge/`, `Automation/voice_worker/`.
4. **Branding:** Product name is **FerroDesk** (`ferro-desk`, `v1.3.0`). Credit **ADMNZ** strictly as Software Publisher / Author in `LICENSE` and `README.md`.
5. **Version bumps:** Always update `Automation/package.json`, `Automation/src-tauri/Cargo.toml`, `Automation/src-tauri/tauri.conf.json`, `docs/releases/versions.json`, `Automation/src/data/versions.ts`, and `CHANGELOG.md` together under `v[Framework].[MajorUI].[FixQoS]`.
6. **Git safety gate:** Never run `gh repo create` or `git push` without explicit user sign-off after inspecting local staged files and confirming PII scrubbing.
