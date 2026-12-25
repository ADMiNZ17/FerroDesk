# FerroDesk

[![Version](https://img.shields.io/badge/version-v0.1.0-0ea5e9?style=flat-square)](CHANGELOG.md)
[![Rust + Tauri v2](https://img.shields.io/badge/Rust_%2B_Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![React 19](https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=black)](https://react.dev/)
[![Local-First SQLite WAL](https://img.shields.io/badge/SQLite-WAL_Mode-003B57?style=flat-square&logo=sqlite&logoColor=white)](https://www.sqlite.org/wal.html)
[![Edge AI](https://img.shields.io/badge/Edge_AI-OpenVINO_%7C_CUDA_%7C_Lemonade-22c55e?style=flat-square)](#2-multi-vendor-edge-ai-architecture--feature-flag-isolation)
[![License: MIT](https://img.shields.io/badge/License-MIT-f59e0b?style=flat-square)](LICENSE)

**FerroDesk** (`ferro-desk`) is a local-first, offline-capable business automation suite built with **Rust**, **Tauri v2**, and **React 19** — combining deterministic SQLite accounting (exact integer-`sen` math), zero-COM pure-Rust Excel (`.xlsx`) generation and hybrid editing, Malaysia LHDN Form B / Schedule 3 Capital Allowance / Tax Compliance Certificate (TCC) readiness, ethical Windows packaging, and modular multi-vendor Edge AI.

> Published by **ADMNZ** • Licensed under the [MIT License](LICENSE).

### Live Portal & Downloads

| Resource | Link | Notes |
| :--- | :--- | :--- |
| **Interactive GitHub Pages Portal** | [adminz17.github.io/FerroDesk](https://adminz17.github.io/FerroDesk/) | Download hub, multi-version "What's New", source explorer & learning guide |
| **First Release — AMD Edition (`v0.1.0`)** | [Releases / v0.1.0](https://github.com/ADMiNZ17/FerroDesk/releases/tag/v0.1.0) | AMD-only `FerroDesk.exe` built with `--no-default-features --features ai-lemonade` |
| **Source Repository** | [github.com/ADMiNZ17/FerroDesk](https://github.com/ADMiNZ17/FerroDesk) | `git clone https://github.com/ADMiNZ17/FerroDesk.git` |

> **Release Track Notice:** `v0.1.0` ships first as the **AMD Hardware Edition** (`ai-lemonade` — Radeon iGPU + Ryzen AI XDNA 1 NPU). Dedicated **NVIDIA CUDA** (`ai-cuda`) and **Intel OpenVINO** (`ai-openvino`) release tracks follow, merging into the unified online resource downloader in **`v1.0.0`**.

---

## Systematic Versioning (`v[Framework].[MajorUI].[FixQoS]`)

| Version | Stage | Frameworks / Integrations (`MAJOR`) | Major UI / UX (`MINOR`) | Minor Fix & QoS (`PATCH`) |
| :--- | :--- | :--- | :--- | :--- |
| **`v0.1.0`** *(current)* | Multi-Framework Preview | `0` — Standalone modular AI backends via Cargo feature flags prior to `v1.0.0` online merge | `1` — Onboarding Wizard, Hybrid XLSX Studio, City Window Glass UI, Filings, Cashflow/TCC, Assets | `0` — Baseline QoS (GPU idle pause, Non-IT Clean Mode, offscreen curtain buffer) |
| `v0.1.1` *(planned)* | Patch | — | — | Bug fix, OOXML edge-case, or QoS polish |
| `v0.2.0` *(planned)* | UI Release | — | Major UI/UX redesign or expanded workflow suite | Baseline QoS for new UI |
| `v1.0.0` *(planned)* | Unified Release | `1` — Unified OpenVINO + CUDA + Lemonade online resource manifest | Production UI | Hardened release |

See [CHANGELOG.md](CHANGELOG.md), [docs/releases/README.md](docs/releases/README.md), and [docs/releases/versions.json](docs/releases/versions.json) for full release notes and templates.

---

## Table of Contents

- [Part 1 — User Manual (Non-IT Friendly)](#part-1--user-manual-non-it-friendly)
- [Part 2 — Programmer & Engineer Deep-Dive Learning Guide](#part-2--programmer--engineer-deep-dive-learning-guide)
- [Source Code & Direct Modification Map](#source-code--direct-modification-map)
- [Part 3 — Business & Executive Value Proposition](#part-3--business--executive-value-proposition)
- [Project Documentation & AI Context](#project-documentation--ai-context)

---

## Part 1 — User Manual (Non-IT Friendly)

### 1. Ethical Windows Installation (`Setup.exe`)

FerroDesk respects your hardware, your permissions, and your data:

1. **Admin UAC Once:** Run `Setup.exe`. Windows asks for standard Administrator permission once (`perMachine` install).
2. **Templates & Workspace Folder Choice:** Keep the default `...\Workspace` folder or pick any drive/folder (for example, `D:\MyBusiness_SSM`).
   - Only your `Workspace` folder receives user write permissions (`Users:(OI)(CI)M`), so everyday launches **never** ask for Admin UAC.
   - Upgrading or reinstalling **never overwrites** your existing templates or database.
3. **Automatic Hardware Check:** `Setup.exe` inspects your CPU, RAM, GPU/VRAM, NPU, and installed runtimes, then recommends the best AI backend:
   - **Intel OpenVINO** (Intel Core Ultra / NPU / Arc iGPU)
   - **NVIDIA CUDA** (GeForce / RTX GPUs)
   - **AMD Lemonade / Ryzen AI** (Ryzen AI NPU & Radeon iGPU)
   - **Cloud-Only** (no local GPU required)

### 2. 4-Step First-Timer Setup Wizard

On first launch, a calm guided wizard configures your business cleanly:

1. **Company Identity:** Enter your company name (e.g., `ACME SERVICES SDN BHD`), SSM registration number (e.g., `202401000000`), document prefix (auto-previews `QT-ACME-0001`), contact details, and business address.
2. **Optional Empty-by-Default Logo:** The logo slot starts intentionally **empty**. Upload a PNG/JPG/WEBP anytime now or later in Settings — a clean 2-letter monogram displays until you add one.
3. **LHDN, Banking & Signatory Details** *(with one-click **Skip optional fields**)*: LHDN TIN, MSIC code, SST toggle & registration number, bank details, and authorized signatory.
4. **Restore Existing Backup or Start Fresh:**
   - Click **Restore Existing Backup** in the wizard header to import an existing `.db`, workspace folder, or `.zip` archive created by `Uninstall.exe`.
   - Or choose **Start Clean (Blank Ledger)** vs **Load Demo Sample Data**, set starting document numbers (`QT`, `INV`, `LO`, `SO`), choose Dark/Light theme, and click **Complete Setup & Sync Templates**.

### 3. Daily Business Workflow

```text
Customer Enquiry → Quotation (QT) → Invoice (INV) / Local Order (LO) / Service Order (SO)
                                  ↓
                      Cashflow Ledger & 7-Year Receipts
                                  ↓
        LHDN Form B Summary • Fixed Assets (Sch. 3 CA) • TCC Pack
```

- **Document Generation:** Produce gap-free `QT`, `INV`, `LO`, `SO_ITEMIZED`, and `SO_PACKAGE` Excel workbooks directly from your master templates with exact `sen` calculations.
- **Hybrid XLSX Studio (Two-Way Editing):**
  - **In-App Editing:** Inspect and edit multi-sheet cell values and raw formulas inside FerroDesk with atomic saves that protect layout, borders, merged cells, and logos.
  - **Direct Excel Edit & Reload/Sync:** Click **Open in Excel / LibreOffice** for complex print layout or PDF export, save natively, then click **Reload & Sync** to bring updated values back into SQLite.
- **Automatic Cashflow & Malaysia LHDN TCC Pack:** Track inflows/outflows, flag allowable vs non-allowable expenses under Section 33, attach receipts for 7-year retention, track Schedule 3 Capital Allowances (`ICT_COMPUTER`, `OFFICE_EQUIPMENT`, `GENERAL_PLANT`, `MOTOR_VEHICLE`, `SMALL_VALUE_ASSET`), and export your annual TCC pack.
- **Non-IT Clean Mode:** Low-level hardware and timing telemetry stay hidden unless Developer Mode is enabled in Settings.

### 4. Safe Two-Mode Uninstallation (`Uninstall.exe`)

Uninstalling from Windows Settings opens a transparent two-mode uninstaller showing both your **App Folder** and your **Database / Templates Folder**:

- **Mode 1 — Delete App Only *(Default / Safe)*:** Removes program binaries, shortcuts, and registry entries while **keeping your Database, Templates, Invoices, and Setup intact**. Reinstalling later picks up exactly where you left off.
- **Mode 2 — Wipe All *(Factory Reset)*:** Displays a prominent backup warning, offers a **1-click "Create ZIP Backup to Desktop first"** button, and requires checking a confirmation box before deleting user data.

---

## Part 2 — Programmer & Engineer Deep-Dive Learning Guide

### System Architecture

```mermaid
flowchart LR
    UI["React 19 + TypeScript UI\n(Tailwind v4 Glass Shell)"] <-->|"Tauri v2 IPC"| Core["Rust Core (src-tauri)"]
    Core --> DB[("SQLite 3 (WAL Mode)\nExact integer-sen ledger")]
    Core --> OOXML["Pure-Rust OOXML Engine\n(zip + XML parity)"]
    Core --> HW["Hardware Probe\n(CPU / GPU / NPU / RAM)"]
    Core --> AI["Pluggable AiBackendAdapter\n(Cargo feature flags)"]
    OOXML --> XLSX["Master Templates & Filings\n(.xlsx on disk)"]
    XLSX <-->|"Open / Reload & Sync"| Excel["Excel / LibreOffice"]
    AI --> OVN["Intel OpenVINO\n(AUTO:NPU,GPU,CPU)"]
    AI --> CUDA["NVIDIA CUDA\n(nvidia-smi / llama-server)"]
    AI --> LEM["AMD Lemonade / Ryzen AI\n(ports 13305 / 13306)"]
    AI --> CLOUD["Cloud API (Optional)\n(OpenAI-compat / Gemini)"]
```

<details>
<summary><strong>1. Pure-Rust Zero-COM OOXML Spreadsheet Manipulation</strong> (click to expand)</summary>

Automating Microsoft Excel through Windows COM (`win32com` / Office Interop) breaks when Excel isn't installed, leaks background `EXCEL.EXE` processes, and fails on headless servers. FerroDesk manipulates `.xlsx` ZIP archives directly in pure Rust (`excel.rs` and `xlsx_studio.rs`).

To prevent Excel desktop's *"We found a problem with some content"* repair dialog, every write strictly preserves:
- **`xl/sharedStrings.xml` parity:** `count` and `uniqueCount` attributes match the exact reference and unique-string counts (`uniqueCount == sst.strings.len()`).
- **`xl/calcChain.xml` parity:** Every `<f>` formula cell across workbook sheets maps 1-to-1 with `xl/calcChain.xml` entries.
- **Embedded assets & shared formulas:** Preserves `xl/media/image1.png` (swapping in a valid transparent 1×1 PNG when no custom logo is uploaded), `xl/drawings/`, `xl/richData/`, `xl/metadata.xml`, and `t="shared"` / `si="0"` formula groups.
- **Dynamic template inspection & path safety:** Detects `B17`/`B18` labels dynamically (so Local Order's `"Delivery Address"` is never overwritten with `"Bank Details"`), writes atomically via temp-file rename, and rejects path traversal outside `Templete/`, `Quatation/`, `Quotations/`, `Invoice/`, `Local Order/`, and `Service Order/`.

Reference: [ECMA-376 Office Open XML Standard](https://ecma-international.org/publications-and-standards/standards/ecma-376/)

</details>

<details>
<summary><strong>2. Multi-Vendor Edge AI Architecture & Feature-Flag Isolation</strong> (click to expand)</summary>

Rather than bundling gigabytes of vendor SDKs into every developer build, FerroDesk isolates each local inference backend behind an `AiBackendAdapter` trait and Cargo feature flags:

```powershell
# Clone repository
git clone https://github.com/ADMiNZ17/FerroDesk.git
cd FerroDesk\Automation\src-tauri

# Compile or test each backend independently (Windows PowerShell 5.1)
cargo build --release --no-default-features --features ai-lemonade   # v0.1.0 AMD Edition
cargo build --release --no-default-features --features ai-cuda       # Upcoming NVIDIA track
cargo build --release --no-default-features --features ai-openvino   # Upcoming Intel track

# Default build enables all three adapters
cargo test --lib
```

- **Field Lesson (AMD XDNA 1 NPU vs Radeon 780M iGPU):** 4B-class chat LLMs are not supported on XDNA 1 NPU under Lemonade — route interactive chat inference to GPU/iGPU or Cloud. XDNA 1 excels via **`VitisAIExecutionProvider`** for small INT8/ONNX models (e.g., `multilingual-e5-small` embeddings on the optional Python worker at `http://127.0.0.1:13306`).
- **Roadmap to `v1.0.0`:** Verified OpenVINO, CUDA, and Lemonade runtime bundles will merge behind an online modular resource downloader driven by `Automation/src-tauri/installer/resources_manifest.json`.

References: [AMD Ryzen AI Docs](https://ryzenai.docs.amd.com/) • [NVIDIA CUDA Toolkit](https://developer.nvidia.com/cuda-toolkit) • [Intel OpenVINO GenAI](https://docs.openvino.ai/)

</details>

<details>
<summary><strong>3. Deterministic Financial Ledger vs Probabilistic LLM Forecasting</strong> (click to expand)</summary>

Asking an LLM to sum spreadsheet columns guarantees eventual hallucinated Ringgit (`RM`) totals. FerroDesk enforces a hard boundary:
- **Deterministic Core (SQLite WAL):** Every monetary amount is stored as an exact `INTEGER` **`sen`** (`RM * 100`). Totals, SST, Schedule 3 Capital Allowances, and Form B summaries are computed exclusively in Rust/SQLite with foreign keys enabled.
- **Probabilistic Copilot (Local or Cloud LLM):** AI assists with summarizing trends, drafting descriptions, and categorizing expenses — never ledger arithmetic. Local LLM calls budget prompt history against `n_ctx: 4096` (`max_tokens` ~ `1400–1800`) with automatic zero-history retry if a local server rejects prompt length.

</details>

<details>
<summary><strong>4. Desktop GPU Compositing & QoS Engineering Case Study</strong> (click to expand)</summary>

During early testing on Windows WebView2, pairing `backdrop-filter: blur(22px)` with a continuous 60 FPS full-bleed `<canvas>` loop pegged an integrated GPU (iGPU) at **~40% while completely idle**.

Root-cause optimizations that dropped clear-weather idle load near zero:
- Fixed ambient canvas scaling at `dpr = 1`.
- Capped active rain, thunder, and transition animations at **~30 FPS** (`FRAME_INTERVAL_MS = 33`).
- Introduced an **event-driven idle pause**: once calm weather settles, `requestAnimationFrame` stops completely until the next weather, time-of-day, or resize event.
- Rendered the 5 ceiling studio downlights using static CSS (zero per-frame JS work).
- Switched Blender cloth curtain scrubbing to an offscreen canvas buffer to eliminate blank-frame flicker and V-gap tearing.

</details>

<details>
<summary><strong>5. Tauri v2 & Rust Desktop Security / Ethical Packaging</strong> (click to expand)</summary>

- **Minimal Attack Surface:** Tauri v2 uses Windows' system WebView2 with typed IPC commands instead of shipping an entire Chromium runtime.
- **Safe Concurrency:** SQLite runs in WAL mode (`PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;`) for crash-resilient local writes.
- **Least-Privilege `Program Files` ACLs:** `Setup.exe` grants `*S-1-5-32-545:(OI)(CI)M` strictly on the user's `Workspace` folder so daily launches remain unelevated.
- **Tax-Ready Data Model:** Schema models Malaysia LHDN Form B Section 33 expense flags, Schedule 3 Capital Allowances, 7-year receipt retention, and buyer/supplier TIN/BRN fields aligned with MyInvois e-Invoicing.

References: [Tauri v2 Docs](https://v2.tauri.app/) • [SQLite WAL Mode](https://www.sqlite.org/wal.html) • [LHDN MyInvois SDK](https://sdk.myinvois.hasil.gov.my/)

</details>

### Source Code & Direct Modification Map

Jump straight into GitHub to **View** or **Modify** any core module directly in your browser:

| Layer | File | Purpose | View | Modify |
| :--- | :--- | :--- | :---: | :---: |
| **Rust Core** | `Automation/src-tauri/src/lib.rs` | Tauri v2 bootstrap & 55 IPC command handlers | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/lib.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/lib.rs) |
| **Rust Core** | `Automation/src-tauri/src/commands.rs` | Typed IPC commands for workspace, company, filings & AI | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/commands.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/commands.rs) |
| **Rust Core** | `Automation/src-tauri/src/workspace.rs` | Pointer resolution (`workspace.json`), DB fallback & restore | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/workspace.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/workspace.rs) |
| **Rust Core** | `Automation/src-tauri/src/hardware.rs` | Live Windows CPU / GPU / NPU / RAM probe | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/hardware.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/hardware.rs) |
| **Rust Core** | `Automation/src-tauri/src/db.rs` | SQLite WAL initialization & idempotent migrations | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/db.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/db.rs) |
| **OOXML Engine** | `Automation/src-tauri/src/excel.rs` | Pure-Rust zero-COM `.xlsx` generator & logo injection | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/excel.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/excel.rs) |
| **OOXML Engine** | `Automation/src-tauri/src/xlsx_studio.rs` | Multi-sheet read/write, path guard & DB sync | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/xlsx_studio.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/xlsx_studio.rs) |
| **Company Setup** | `Automation/src-tauri/src/company.rs` | Onboarding profile, doc sequences & template sync | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/company.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/company.rs) |
| **AI Backend** | `Automation/src-tauri/src/ai_backends/lemonade.rs` | AMD Lemonade / Ryzen AI adapter (`v0.1.0` active) | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/ai_backends/lemonade.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/ai_backends/lemonade.rs) |
| **AI Backend** | `Automation/src-tauri/src/ai_backends/cuda.rs` | NVIDIA CUDA adapter (upcoming edition) | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/ai_backends/cuda.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/ai_backends/cuda.rs) |
| **AI Backend** | `Automation/src-tauri/src/ai_backends/openvino.rs` | Intel OpenVINO adapter (upcoming edition) | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/src/ai_backends/openvino.rs) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/src/ai_backends/openvino.rs) |
| **Frontend UI** | `Automation/src/App.tsx` | App shell, boot splash, onboarding & routing | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src/App.tsx) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src/App.tsx) |
| **Frontend UI** | `Automation/src/components/OnboardingWizard.tsx` | 4-step first-timer setup & backup restore wizard | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src/components/OnboardingWizard.tsx) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src/components/OnboardingWizard.tsx) |
| **Frontend UI** | `Automation/src/views/XlsxStudioView.tsx` | Hybrid XLSX Studio workspace & Excel sync toolbar | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src/views/XlsxStudioView.tsx) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src/views/XlsxStudioView.tsx) |
| **Frontend UI** | `Automation/src/components/CityWindowScenery.tsx` | Event-driven idle-pausing ambient glass canvas | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src/components/CityWindowScenery.tsx) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src/components/CityWindowScenery.tsx) |
| **Installer** | `Automation/src-tauri/installer/hooks.nsh` | Ethical NSIS pages, HW probe & narrow ACL grant | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/installer/hooks.nsh) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/installer/hooks.nsh) |
| **Uninstaller** | `Automation/src-tauri/installer/uninstaller/uninstall.nsi` | Safe two-mode `Uninstall.exe` & 1-click ZIP backup | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Automation/src-tauri/installer/uninstaller/uninstall.nsi) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Automation/src-tauri/installer/uninstaller/uninstall.nsi) |
| **Schema** | `Database/migrations/001_initial_schema.sql` | ANSI-portable integer-`sen` SQL schema | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/Database/migrations/001_initial_schema.sql) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/Database/migrations/001_initial_schema.sql) |
| **Docs** | `README.md` | Multi-audience flagship documentation | [View](https://github.com/ADMiNZ17/FerroDesk/blob/main/README.md) | [Edit](https://github.com/ADMiNZ17/FerroDesk/edit/main/README.md) |

### Quick Build (Windows PowerShell 5.1)

```powershell
# 1. Build frontend
cd Automation
npm install; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
npm run build; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# 2. Run Rust backend tests
cd src-tauri
cargo test; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# 3. Launch Tauri dev app
cd ..
npm run tauri dev
```

*(Windows PowerShell 5.1 note: chain commands with `;` and check `$LASTEXITCODE`, never `&&` or `||`.)*

---

## Part 3 — Business & Executive Value Proposition

- **100% Data Sovereignty:** Customer records, quotations, invoices, cashflow ledgers, and receipts live on your hardware in open SQLite and standard `.xlsx` files — zero vendor lock-in and zero forced cloud uploads.
- **Zero Monthly SaaS Fees:** Own your business automation toolchain outright without per-seat or recurring subscription creep.
- **Malaysia SSM & 7-Year LHDN TCC Readiness:** Receipts link directly to ledger entries under `Database/receipts/` to support 7-year statutory retention, Form B summaries, Schedule 3 Capital Allowances, and TCC checks.
- **Clear Roadmap (`v0.1.0` → `v1.0.0`):**
  - **`v0.1.0` (Current):** Clean modular baseline with standalone AI Cargo feature flags, 4-step onboarding, Hybrid XLSX Studio, and ethical two-mode installer/uninstaller.
  - **`v0.2.0` (Planned):** Expanded UI/UX dashboards and multi-profile workflows.
  - **`v1.0.0` (Planned):** Unified online modular resource downloader merging verified OpenVINO, CUDA, and Lemonade runtime bundles.

---

## Project Documentation & AI Context

- [CHANGELOG.md](CHANGELOG.md) — Version history and `v[Framework].[MajorUI].[FixQoS]` contract
- [docs/releases/README.md](docs/releases/README.md) — Multi-version release guide & template ([versions.json](docs/releases/versions.json))
- [AI_CONTEXT.md](AI_CONTEXT.md) — Root repository map, security rules & swarm workflow
- [Automation/AI_CONTEXT.md](Automation/AI_CONTEXT.md) — Frontend GPU QoS, glass UI & XLSX Studio contracts
- [Automation/src-tauri/AI_CONTEXT.md](Automation/src-tauri/AI_CONTEXT.md) — Pure-Rust OOXML invariants, XDNA 1 lessons & Cargo flags
- [Automation/src-tauri/installer/AI_CONTEXT.md](Automation/src-tauri/installer/AI_CONTEXT.md) — Ethical NSIS installer, ACLs & 2-mode uninstaller
- [docs/ai-handoff/SWARM_COMMUNICATION_LOG.md](docs/ai-handoff/SWARM_COMMUNICATION_LOG.md) — Swarm architecture & inter-model handoff log
- [LICENSE](LICENSE) — MIT License (Published by **ADMNZ**)
