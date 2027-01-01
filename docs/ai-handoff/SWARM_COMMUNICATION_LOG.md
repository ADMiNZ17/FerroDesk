# Swarm Communication & AI Handoff Log (FerroDesk)

Cross-model engineering handoff log for **FerroDesk** (`ferro-desk`, `v0.1.0`). Keep entries concise, factual, and strictly free of personal/private data (no bank numbers, emails, phone numbers, addresses, real client names, live DB rows, or API keys).

## Claude-First Swarm Architecture

The release swarm separates responsibilities with **strict file ownership** so parallel agents never race on the same file:

| Agent (Official Name / Swarm ID) | Model Policy | Primary Slice / Ownership |
| :--- | :--- | :--- |
| **Coco** (`coordinator`) | Coordinator (Claude-First, fallback on quota) | Task breakdown, contract freezing, gating `git init`/`git add`, final user review |
| **Clank** (`clank`) | Backend engineer | `workspace.rs`, `hardware.rs`, `ai_backends/*`, `db.rs`, `Cargo.toml`, `tauri.conf.json`, `installer/*`, `lib.rs`, `commands.rs` |
| **Rusty** (`rusty`) | Backend engineer | `company.rs`, `xlsx_studio.rs`, `excel.rs` |
| **Marques** (`marques`) | Frontend engineer | `versions.json`, `SplashScreen.tsx`, `OnboardingWizard.tsx`, `WhatsNewModal.tsx`, `Sidebar.tsx`, `TopBar.tsx`, `types/app.ts`, `lib/tauri.ts`, `App.tsx`, `SettingsView.tsx` |
| **Tabby** (`tabby`) | Frontend engineer | `XlsxGridEditor.tsx`, `XlsxStudioView.tsx`, `FilingsView.tsx` |
| **OSHA** (`osha`) | Read/test verifier | `tsc --noEmit`, `vite build`, `cargo test` across all 4 AI feature combos, NSIS audit, PII audit |
| **Linus** (`linus`) | Docs & Git gate | `.gitignore`, `LICENSE`, `CHANGELOG.md`, `README.md`, `docs/releases/*`, 4× `AI_CONTEXT.md`, `SWARM_COMMUNICATION_LOG.md` |

## Historical Engineering Lessons (Pre-v0.1.0)

| Area | Issue Discovered | Root Cause | Durable Fix / Invariant |
| :--- | :--- | :--- | :--- |
| Frontend GPU (`WebView2`) | ~40% idle iGPU usage behind frosted glass UI | `backdrop-filter: blur(22px)` combined with a continuous 60 FPS `<canvas>` loop | `dpr = 1`, `30 FPS` cap (`FRAME_INTERVAL_MS = 33`) on active rain/thunder/transitions only, and event-driven idle pause when calm weather settles. |
| AI Hardware (`XDNA 1` vs `780M`) | 4B chat LLMs failed / unsupported on XDNA 1 in Lemonade | XDNA 1 runtime limitation in Lemonade vs Radeon 780M iGPU | Route chat LLMs to iGPU/GPU/Cloud; use `VitisAIExecutionProvider` on XDNA 1 only for small INT8/ONNX models (e.g., `multilingual-e5-small` on port `13306`). |
| Local LLM Context (`n_ctx: 4096`) | Local `llama-server` rejected oversized multi-turn prompts | History + system prompt + `max_tokens` exceeded `n_ctx: 4096` | Budget `max_tokens` (`1400–1800`) and automatically retry with zero history if prompt size exceeds `n_ctx`. |
| Cloth Curtain Rendering | Blank-frame flicker / V-gap tearing while dragging curtain slider | Swapping `<img src>` directly during rapid scrubbing | Preload frames (`curtain_frame_00..39.png`) and composite via an offscreen canvas buffer. |
| Pure-Rust OOXML (`.xlsx`) | Excel desktop showed repair warnings after programmatic edits | Mismatched `sharedStrings.xml` counts or missing `xl/calcChain.xml` entries | Enforce exact `count`/`uniqueCount` parity, 1-to-1 `calcChain.xml` parity, preserve `xl/media/image1.png` (or transparent 1×1 PNG), `drawings`, `richData`, `metadata.xml`, and `si="0"` shared formulas. |

## v0.1.0 Swarm Lessons & QA Catches

| Area | Finding / Catch | Resolution / Durable Invariant |
| :--- | :--- | :--- |
| Swarm Model Handoff | Claude 5-hour quota limit (`429 RESOURCE_EXHAUSTED`) hit during execution | Seamless `swarm(action="model")` handoff preserving full board context and file ownership. |
| Real `.xlsx` Template Divergence | `ADMNZ_Local_Order_Template.xlsx` uses `B17="Delivery Address"` (`C18..C20`) instead of `"Bank Details"` | Inspect `B17`/`B18` dynamically in both `sync_company_setup_sheet` and `sync_xlsx_to_database_inner`. |
| Tauri v2 NSIS Hook Ordering | `installerHooks` is `!include`d before `MUI_PAGE_WELCOME`/`MUI_PAGE_DIRECTORY` and before `Var PassiveMode`/`Var UpdateMode` | Place custom post-install pages inside `!macro NSIS_HOOK_PREFINISHPAGE` and avoid referencing undeclared later vars. |
| Windows Self-Deleting Uninstaller | Running `Uninstall.exe` cannot delete itself from `$AppFolder` due to Windows file locking | Stage 1 → Stage 2 self-copy to `$TEMP` relaunch (`/UNINST_STAGE2 /APPDIR=`) + `/REBOOTOK` and delayed hidden `cmd.exe` cleanup in `.onGUIEnd`. |
| Pre-Git PII Audit | 1 real phone number caught in a new code comment (`xlsx_studio.rs`); pre-existing files & templates contain real personal/company defaults | Fixed comment immediately (`0120000000`). Pre-existing source/config files and 5 `Templete/*.xlsx` files remain flagged for user review/scrubbing before any public Git push. |

## v0.1.0 Release Session Lessons (2026-12-24)

| Area | Finding / Event | Resolution / Durable Invariant |
| :--- | :--- | :--- |
| Quota Failover (`429`) | Claude third-party quota exhausted mid-session (`429 RESOURCE_EXHAUSTED`) | Seamless `swarm(action="model")` failover to **Gemini Neon (High)** and **Gemini Helium (Medium)** preserving full board context and strict file ownership. |
| QA Deep PII Scan (`#41`) | Pre-GitHub scan across `169` non-ignored files caught **22 legacy PII/secret pattern hits** across `chatbot.rs`, `npu.rs`, `npu_server.py`, `ContactModal.tsx`, `workspace.config.json`, `AUTOMATION_BLUEPRINT.md`, and `Database/README.md` | Routed surgical cleanup to `@clank` (**Clank**), `@marques` (**Marques**), and `@linus` (**Linus**); refactored `chatbot::tests` & `npu::tests` to isolated temp DBs; re-verify with QA before any `git init` / `git add`. |
| Version Metadata Parity (`#41`) | Docs referenced `Automation/src/data/versions.json` instead of `versions.ts` and had `2026-12-23` vs `2026-12-24` date mismatch | Aligned all references to `Automation/src/data/versions.ts` and `v0.1.0` date `2026-12-24`. |

## Inter-Model Handoff Template

Use this concise format when handing work across agents or models:

```markdown
### Handoff: <from-agent> -> <to-agent> (YYYY-MM-DD)
- **Status:** `[done]` | `[blocked]` | `[needs-qa]`
- **Files Touched:** `<relative paths>`
- **Interface / Contract Changes:** `<IPC commands, serde structs, TS types, or none>`
- **Verification Run:** `<exact commands & pass/fail summary>`
- **Open Risks / Next Action:** `<what the receiver must check or do next>`
```

## Pre-Commit / Public Push Gate

- **NEVER** run `gh repo create` or `git push` until the user explicitly inspects local staged files and confirms GitHub account, repo name (`ferro-desk`), visibility, and multi-version "What's New" framework.
- Do **not** run `git init` / `git add` in `@linus` (**Linus**) until `@coordinator` (**Coco**) confirms Wave 1 + QA are green.
- Review and scrub all flagged pre-existing source/config files and `Templete/*.xlsx` templates for personal/company defaults before any public push.
- Install NSIS 3.x (`makensis.exe`) on the build machine before running `build_uninstaller.ps1` and `npx tauri build --bundles nsis`.

---

## 2026-12-30 — FerroDesk `v1.2.0` (Claims PDF Tally, Built-In GridCraft & Full Warehouse Suite)

- **Reference Workspace Rule:** Cloned upstream `storytold/gridcraft` (MIT OR Apache-2.0) into `/temp/gridcraft` strictly as a temporary architectural reference; added `/temp/`, `temp/`, `Automation/temp/`, `Claims/`, `Database/inventory_images/`, and `Database/claims_archive/` to `.gitignore`.
- **SQLite Schema Invariant:** Added `app_sequences` (`CLM`, `SKU`) instead of modifying the existing `document_sequences` `CHECK` constraint, ensuring zero-breakage idempotent upgrades across existing `workspace.db` and legacy `admnz_ssm.db` files (`19` total tables).
- **New Backend Modules (`Automation/src-tauri/src/`):**
  - `claims.rs` — Generates clean 5-sheet `Templete/Claim_Form_Template.xlsx` (6th linked template `CLM`), parses uncompressed & `FlateDecode` `claim_form.pdf` submissions, verifies integer-`sen` math (`VERIFIED_MATCH` vs `MISMATCH_FLAGGED`), archives PDFs in `Database/claims_archive/`, and posts approved reimbursements to `cashflow_entries` (+ optional Warehouse restock).
  - `gridcraft_engine.rs` — Clean-room pure-Rust formula evaluator (`SUM`, `AVERAGE`, `IF`, `ROUND`, `SUMIF`, cross-sheet refs, cycle detection) & relative-reference Fill-Down shifter over Tauri IPC (zero `wgpu` WebView2 driver conflicts, 0% idle GPU).
  - `inventory.rs` — Manages `inventory_items`, `inventory_serials`, and `inventory_movements` with conditional flags (`is_batch_tracked`, `is_perishable` Mfg/Exp FEFO 30-day alerts, `is_serialized` S/N count sync), offline image storage in `Database/inventory_images/`, and `apply_filing_stock_hook` integrated into `commands::create_filing`.
- **New Frontend Views (`Automation/src/views/`):**
  - `GridCraftView.tsx` — Hybrid A+C Ribbon (`Home`, `Formulas`, `Data`, `Sync DB`), Name Box, Formula Bar, bottom Excel sheet tabs, Direct Open in Excel/LibreOffice, Reload & Sync DB, and required visible + hover + clickable attribution links (`https://getartcraft.com/apps/gridcraft`, `https://craft.wiki/apps/gridcraft/overview/`) via allowlisted `open_external_url`.
  - `ExpenseClaimsView.tsx` — KPI strip, `claim_form.pdf` dropzone, `Scan Claims/` button, and Option B right-hand live PDF Auto-Tally Inspector.
  - `WarehouseView.tsx` — KPI strip, Visual Card / Dense Table toggle, manual photo upload modal, conditional flag toggles, S/N registry, Stock In/Out history, and `Pick from Warehouse` popover in `FilingBuilderModal.tsx`.
- **Lessons Recorded:**
  - Rust raw strings containing `formatCode="#,##0.00"` terminate early on `"#` inside `r#"..."#` — use `r##"..."##` when emitting Excel number format XML.
  - Existing `db::tests` table count (`13 -> 19`) and `workspace::tests` version assertion (`1.1.1 -> 1.2.0`) must be updated whenever schema migrations or version bumps land.
  - Never leave legacy reference company names inside test assertion strings (`!contains("...")`) so automated pre-push PII/brand regex scans stay at `0` hits.

---

## 2026-12-31 — GridCraft 90% Excel Parity, Multi-Tab Formulas & Live Claims Sync (`Coco`, `Felix`, `Betty`)

| Agent | Model & Quota Routing | Role / Outcome |
| :--- | :--- | :--- |
| **Coco** (`coordinator`) | Gemini Neon (Medium) | Coordinator: triaged 6 user screenshots, monitored model quotas (auto-swapped third-party `429` Claude workers to Gemini Neon High/Medium cleanly, preserving 58% Gemini quota), approved handoffs, updated this log. |
| **Felix** (`felix`, + helpers **Cortana** `cortana` & **Link** `link`) | Claude Opus 5.5 (High) → Gemini Neon (High) on `429` | Implemented all 8 fixes & 90% Excel top-ribbon parity (`GridCraftView.tsx`, `gridcraft_engine.rs`, `claims.rs`, `db.rs`, `commands.rs`, `lib.rs`, `ExpenseClaimsView.tsx`, `FilingsView.tsx`, `Templete/Claim_Form_Template.xlsx`). Cleaned up & killed temporary helpers after merge. |
| **Betty** (`betty`) | Claude Sonnet 5.5 (High) → Gemini Neon (Medium) on `429` | Beta Tester: audited installed Microsoft Excel 365 (`O365ProPlusRetail 16.0.20625 x64`), delivered Phase 1 90% parity gap checklist, caught leftover test text in `Templete/Claim_Form_Template.xlsx` (`Company Setup!B3`), verified fix + live Excel COM multi-tab parity + 4-page A4 PDF + `58/58` Rust tests + `tsc`/`vite build` (`100% PASS`). |

### Durable Fixes & Engineering Invariants Recorded
- **Sticky Zoom Invariant (`GridCraftView.tsx`):** Never wrap a `position: sticky` spreadsheet table in CSS `transform: scale(...)` (detaches sticky column/row headers at zoom ≠ 100%). Scale column widths, row heights, font sizes, and paddings directly by `zoomScale = zoom / 100` so headers and Freeze Panes stay glued from `50%` to `200%`.
- **Excel Context Menu & Formula Bar (`GridCraftView.tsx`):** Intercept `onContextMenu` (`e.preventDefault()`) across cells, row/column headers, and sheet tabs to suppress WebView2's native browser menu; remove native `title="..."` attributes on elements with custom hover popovers; set `spellCheck={false}` and `Tab`/`Shift+Tab`/`Enter`/`Shift+Enter` commit-and-move on the Formula Bar (`fx`).
- **Multi-Tab Formula Parity (`gridcraft_engine.rs`):** Upgraded to 55+ Excel functions (`TRIM`, `AND`, `OR`, `NOT`, `IF`, `IFS`, `IFERROR`, `SUMIF`/`SUMIFS`, `VLOOKUP`/`HLOOKUP`/`XLOOKUP`/`INDEX`/`MATCH`, `ROUNDUP`/`ROUNDDOWN` away/toward zero for negatives, `&` string concat, wildcards, `#CYCLE!`). Verified `Templete/Claim_Form_Template.xlsx` evaluates with **0 errors** and live `'Company Setup'!B3:B7` → `'Claim Summary'!C1:C4` propagation matching Excel 365 COM.
- **Claims ↔ Document Filings Live Sync (`claims.rs`, `db.rs`, `commands.rs`, `FilingsView.tsx`, `ExpenseClaimsView.tsx`):** Added idempotent `documents` `CHECK` migration for `doc_type = 'CLM'`, configurable Mileage Rate (`RM/km`, default `0.60`), automatic `Claims/<claim_no>_Claim.xlsx` generation from `Claim_Form_Template.xlsx` (with >25-row overflow continuation), and two-way status sync (`Submitted` / `Approved` / `Rejected`) + A4 PDF export in **Document Filing Records**.
- **Template Hygiene Guard:** `gridcraft_engine::tests::test_real_claim_template_zero_errors_and_company_setup_propagation` now asserts untouched `Claim Summary!C1 == "Company Name (Set in Company Setup)"` so accidental test edits saved into `Templete/Claim_Form_Template.xlsx` are caught immediately.

---

## 2026-12-31 (Night) — Dual-Logo Aspect-Ratio Matcher, Instant Template Auto-Sync & Personal SVG Variants (`Coco`, `Felix`, `Victor`, `Betty`)

| Agent | Model Policy | Role / Outcome |
| :--- | :--- | :--- |
| **Coco** (`coordinator`) | Gemini Neon (High) | Coordinator: verified company setup PII isolation, routed light tasks to Gemini Helium (zero Hydrogen), visually verified both generated SVG/PNG logo variants, gated approvals, updated this log. |
| **Victor** (`victor`) | Gemini Helium (Medium) | Generated both gitignored personal test logo variants in `temp/logos/` (original landscape + stacked 1:1 SVG/PNG) and measured exact `COMPANY LOGO` box geometry across all 6 master templates; retired cleanly after handoff. |
| **Felix** (`felix`) | Gemini Neon (High) | Implemented dual Landscape (`> 1.15:1`) + Square/Portrait (`≤ 1.15:1`) logo slots with automatic aspect-ratio detection, SVG/WebP→PNG canvas conversion, OOXML proportional `<drawing>` injection (`noChangeAspect="1"`), log-ratio matcher (`choose_logo_for_box`), and instant `Company Setup` + template auto-sync across all 6 templates (`company.rs`, `excel.rs`, `claims.rs`, `commands.rs`, `lib.rs`, `OnboardingWizard.tsx`, `App.tsx`, `types/app.ts`, `lib/tauri.ts`). |
| **Betty** (`betty`) | Gemini Helium (High) | Beta Tester: tested 5 scenarios × 6 templates (30 workbooks) in real installed Microsoft Excel 365 COM + high-res PDF visual inspection (`100% PASS`), verified `60/60` Rust tests, `tsc`/`vite build`, gitignore, and `0 PII`. |

### Durable Fixes & Invariants Recorded
- **Smart Logo Selection (`excel.rs::choose_logo_for_box`):** When both Landscape and Square/Portrait logos exist, pick the variant minimizing `|ln(logo_ratio / box_ratio)|` per sheet (`3.00:1` QT/INV/LO/SO & `2.45:1` Claim Summary → Landscape; `1.54:1` Claim detail tabs → Square 1:1). When only 1 logo is uploaded, fit that single logo proportionally (`noChangeAspect="1"`, ~5% centered padding) across every template. When 0 logos exist, strip injected drawings/media and restore `"COMPANY LOGO"` text.
- **Strict Placeholder Match:** Match trimmed uppercase `"COMPANY LOGO"` strictly (never substring `"LOGO"`) so explanatory guide prose (e.g., `Misc & Purchases!C3`) is never overwritten.
- **Zero-PII Publishing Guarantee:** Personal company details live strictly in local gitignored `Database/workspace.db`; personal test logos live strictly in gitignored `temp/logos/`; all 6 tracked `Templete/*.xlsx` files remain clean and logo-free (`0` drawings, `0` media).

---

## 2027-01-01 — Excel 365 Native "Place in Cell" RichData Logos & GridCraft Image Engine (`Coco`, `Felix`, `Betty`)

| Agent | Model Policy | Role / Outcome |
| :--- | :--- | :--- |
| **Coco** (`coordinator`) | Gemini Neon (High) | Coordinator: analyzed Excel 365 Place-in-Cell vs Place-over-Cells screenshots, orchestrated lean 2-worker swarm (`Felix` + `Betty`), monitored quota, gated final approval, updated this log. |
| **Betty** (`betty`) | Gemini Helium (High) | Phase 1: extracted byte-accurate Excel 365 (`16.0.20625`) RichData OOXML blueprint (`xl/metadata.xml`, `xl/richData/richValueRel.xml`, `rdrichvalue.xml`, `rdrichvaluestructure.xml`, `rdRichValueTypes.xml`, `<c t="e" vm="N"><v>#VALUE!</v></c>`). Phase 2: caught real-world Wave 2 → Wave 3 bug where Excel 365 renumbers `<Relationship Id="rIdLogoDrawing">` to `Id="rId1"` on resave; verified Felix's fix **100% PASS** across all 5 scenarios × all 5 Claim sheets + Quotation in real Excel 365 COM (`Shapes=0`, `HasRichDataType=True`, `errs=0`) + visual PDF checks + `62/62` Rust tests + `tsc`/`vite build`. |
| **Felix** (`felix`) | Gemini Neon (High) | Upgraded `excel.rs` (`sync_template_logos_smart` + `save_workbook_images_ooxml`) to emit native Excel 365 "Place in Cell" RichData OOXML and scan all drawing rels regardless of Excel-renumbered `rel_id`; upgraded `xlsx_studio.rs` & `gridcraft_engine.rs` to parse/save both `"in_cell"` and `"over_cells"` images with `0` Formula Audit errors; upgraded `GridCraftView.tsx` to render both modes, paste images (`Ctrl+V` / `Insert -> Picture`), show Formula Bar picture chip, and display Excel-style floating **`Place in Cell` / `Place over Cells`** toggle buttons. |

### Durable Invariants Recorded
- **Excel 365 Native "Place in Cell" RichData (`excel.rs`):** Auto-placed company logos emit native RichData (`xl/metadata.xml`, `xl/richData/richValueRel.xml`, `rdrichvalue.xml`, `rdrichvaluestructure.xml`, `rdRichValueTypes.xml`, `xl/media/imageN.*`) with `vm="N"` (1-based) on the top-left cell preserving `s="..."` borders and clean `"Company Logo"` alt text — never floating `xdr:twoCellAnchor` drawings unless explicitly toggled to `"Place over Cells"` in GridCraft.
- **Excel-Resaved Drawing Rel Renumbering Guard (`excel.rs`):** Never assume custom relationship IDs (like `rIdLogoDrawing`) survive an Excel desktop save — always scan all `Type=".../drawing"` entries in `sheetN.xml.rels` and match `descr="FerroDeskLogoBox:..."` inside the target `drawingN.xml`.
- **RichData Formula Audit Exemption (`xlsx_studio.rs`, `gridcraft_engine.rs`):** Cells with `t="e"`, `<v>#VALUE!</v>`, `vm="..."`, and no `<f>` formula represent Excel 365 RichData pictures (`cell_type = "rich_image"`) and must NEVER be displayed as `#VALUE!` or counted as Formula Audit errors.
- **Pre-Publish Template Hygiene Reminder:** Whenever the user uploads their own company logo/details locally during live testing, local `Templete/*.xlsx` files get updated for local use — before any public `git push`, always clear local personal logos/company text from tracked `Templete/*.xlsx` (or run `Clear All Logos` + clean reset).

---

## 2027-01-01 — FerroDesk `v1.3.0` Release Packaging, Template Scrub & GitHub Publish (`Coco`, `Felix`, `Linus`, `Betty`)

| Agent | Model Policy | Role / Outcome |
| :--- | :--- | :--- |
| **Coco** (`coordinator`) | Gemini Neon (High) | Orchestrated `v1.3.0` milestone bump, gated final zero-credential/PII audit, committed, tagged `v1.3.0`, pushed to `ADMiNZ17/FerroDesk`, and published GitHub Release `v1.3.0` with both executables + `SHA256SUMS.txt`. |
| **Linus** (`linus`) | Gemini Helium (Medium) | Updated all Markdown guides, `CHANGELOG.md`, `docs/releases/v1.3.0.md`, `versions.json`, `versions.ts`, and GitHub Pages (`docs/index.html`, `docs/app.js`) to `v1.3.0` (`0` PII hits). |
| **Felix** (`felix`) | Gemini Neon (High) | Backed up local templates to gitignored `temp/user_local_templates_backup/`, scrubbed all 6 tracked `Templete/*.xlsx` (`assets=0`, `pii_hits=0`), added `Logo Pasted here` logo-box detection in `excel.rs`, bumped versions to `1.3.0`, compiled two-mode `Uninstall.exe` (`78.6 KB`) via NSIS-3.13, built dual-framework `Ferrodesk_installation.exe` (`105.83 MB`) + `Ferrodesk-temporary.exe` (`117.65 MB`) + `SHA256SUMS.txt` (`62/62` Rust tests, `tsc` + `vite build` clean). |
| **Betty** (`betty`) | Gemini Helium (High) | Verified strict Zero-Credential / Zero-PII gate across 111 non-ignored files + all 6 unpacked templates + both PE binaries & SHA-256 checksums (`100% PASS`). |

---

## 2027-01-01 (Afternoon) — FerroDesk `v1.3.1` Patch (Embedded Blank Templates for Standalone `Ferrodesk-temporary.exe`) (`Coco`, `Felix`, `Betty`)

- **Roles:** **Coco** (Coordinator — triaged fresh-device `1/6 Linked` portable bug & published `v1.3.1`), **Felix** (Engineer — embedded 5 clean blank templates via `include_bytes!`, upgrade auto-sync & `Restore Missing Templates` UI), **Betty** (Beta Tester — verified zero-PII ZIP guard, isolated 6/6 fresh portable seeding & release binaries).
- **Root Cause Fixed:** Standalone `Ferrodesk-temporary.exe` (`v1.3.0`) on a fresh device showed `1/6 Linked` because only `Claim_Form_Template.xlsx` was generated in Rust while the other 5 templates were copied exclusively from adjacent NSIS installer `templates/` folders.
- **Durable Fix (`workspace.rs`, `company.rs`, `commands.rs`, `lib.rs`, `FilingsView.tsx`, `tauri.ts`):**
  - Embedded all 5 clean, zero-PII blank master templates (~71 KB total) directly into the Rust binary via `include_bytes!` (`EMBEDDED_MASTER_TEMPLATES`).
  - `ensure_all_master_templates()` seeds all 6/6 non-destructively (adjacent installer folder first, embedded fallback second, `Claim_Form_Template.xlsx` generated third) and triggers `company::sync_all_templates_company_and_logos()` on startup when `setup_completed == true`.
  - Added `restore_missing_templates` IPC command + 1-click amber **Restore Missing Templates** button in Business Filings whenever any template is missing.
  - Added compile-time ZIP/zero-PII/zero-asset guard unit test (`test_embedded_master_templates_are_valid_zips_and_zero_pii`) and isolated 6/6 fresh portable seeding test.

---

## 2027-01-01 (Evening) — FerroDesk `v1.3.2` Patch (All-6 Template Logo Auto-Placement & Standardized `COMPANY LOGO` Boxes) (`Coco`, `Felix`, `Betty`)

| Agent | Role / Outcome |
| :--- | :--- |
| **Coco** (`coordinator`) | Coordinator: diagnosed missing logo placement on `Invoice_Template.xlsx` and `Local_Order_Template.xlsx`, applied structural `D3:E6`/`A1:B4`/`A1:B3` logo-box fallback in `excel.rs` + standardized all 5 business templates to `"COMPANY LOGO"` (`7631038`, 65/65 Rust tests + Excel 365 COM open checks), orchestrated `v1.3.2` release packaging & publish. |
| **Felix** (`felix`) | Engineer: bumped versions `1.3.1` → `1.3.2` across `package.json`, `Cargo.toml`, `tauri.conf.json`, `hooks.nsh`, and `workspace.rs`; updated `versions.ts`, `versions.json`, `docs/releases/v1.3.2.md`, `docs/releases/README.md`, `CHANGELOG.md`, `README.md`, `docs/index.html`, `docs/app.js`, and this log; verified `tsc`/`vite build` + `65/65` Rust tests; compiled dual-framework `Ferrodesk_installation.exe` & `Ferrodesk-temporary.exe` + `SHA256SUMS.txt` under `temp/release_v1.3.2/`. |
| **Betty** (`betty`) | Beta Tester: runs Final Pre-Publish Gate for `v1.3.2` verifying all 6 clean standardized `COMPANY LOGO` templates (`0` assets, `0` PII), `1.3.2` version parity across all files, valid `MZ` PE binaries & matching `SHA256SUMS.txt`, and `0` secrets/PII across git-tracked files. |

### Durable Fixes & Invariants Recorded (`v1.3.2`)
- **Structural Empty Logo-Box Fallback (`excel.rs::find_company_logo_cell_in_sheet`):** Never rely solely on placeholder text (`"COMPANY LOGO"` / `"Logo Pasted here"`) — fall back to detecting empty merged `D3:E6` (QT/INV/LO/SO) and `A1:B4`/`A1:B3` (Claim Form) header logo boxes so both freshly seeded and existing user templates reliably receive native Excel 365 `"Place in Cell"` RichData logos.
- **Uniform Placeholder Invariant (`Templete/*.xlsx` & `sync_template_logos_smart`):** All 6 tracked & embedded master templates standardize their logo zone to `"COMPANY LOGO"`, and clearing/normalizing via `sync_template_logos_smart` always restores `"COMPANY LOGO"` cleanly.

---

## Official FerroDesk Swarm Agent Roster (27 Named Agents)

Future `/swarm` sessions automatically spawn workers using these exact lowercase **Swarm IDs** (enforced by `.agent/rules/swarm_roster.md`). `coordinator` (**Coco**) and `monitor` (**Beepy**) are harness-reserved IDs.

### Core Command & Previously Named Squad (5)
| Official Name | Swarm ID | Role |
| :--- | :--- | :--- |
| **Coco** | `coordinator` *(reserved)* | Co-Coordinator (your right-hand swarm conductor) |
| **Betty** | `betty` | Beta Tester & real Excel 365 COM parity verifier |
| **Felix** | `felix` | Fix-It Felix — bug fixes & full-stack UI/UX engineer |
| **Victor** | `victor` | Vector graphics & SVG logo craft |
| **WeatherBoy** | `weatherboy` | Live location, time & weather API scout |

### Extended Named Squad (22)
| # | Official Name | Swarm ID | Role |
| :--- | :--- | :--- | :--- |
| 1 | **Beepy** *(AFK-Bot)* | `monitor` *(reserved)* | Stall monitor — watches the board & pokes AFK agents |
| 2 | **Linus** | `linus` | Markdown docs, changelogs, GitHub Pages & release notes |
| 3 | **Clank** | `clank` | Windows NSIS installer, 2-mode uninstaller & hardware probe |
| 4 | **Marques** | `marques` | Splash screen, 4-step Company Setup wizard & What's New UI |
| 5 | **Origami** | `origami` | Hybrid A4 Excel layout, logo boxes & overflow Claim Form architect |
| 6 | **Grizz** | `grizz` | GridCraft Studio 9-tab Ribbon, canvas & Zoom UI crafter |
| 7 | **Dr.Strange** | `dr-strange` | Time-loop sample-fill → Excel COM PDF → visual page tester |
| 8 | **Monika** | `monika` | Strict read-only Excel XML, styles, formulas & A4 PDF auditor |
| 9 | **Sherlock** | `sherlock` | Claim Form business-field parity & Zero-PII forensic detective |
| 10 | **OSHA** | `osha` | Build, Cargo feature matrix, NSIS & pre-GitHub safety gate |
| 11 | **Rusty** | `rusty` | Pure-Rust OOXML ZIP/XML & Company Setup template backend |
| 12 | **Tabby** | `tabby` | Original Hybrid XLSX Studio multi-sheet grid frontend pioneer |
| 13 | **Cortana** | `cortana` | Pure-Rust 55+ Excel formula evaluator & cross-sheet recalc engine |
| 14 | **Link** | `link` | Two-way Expense Claims ↔ Document Filings live sync & mileage rate |
| 15 | **Lisa** | `lisa` | AMD Hardware Edition (`v0.1.0`) release binary builder |
| 16 | **Crystal** | `crystal` | Curved glossy glass shell, window tints & 5 ceiling studio downlights |
| 17 | **Normy** | `normy` | Full Non-IT Clean Mode & everyday plain-English UX |
| 18 | **Scene** | `scene` | Morning / Day / Evening / Night city skyline scenery generator |
| 19 | **Tenki** | `tenki` | Live raindrops, rolling clouds & thunder FX (WeatherBoy's partner) |
| 20 | **Jamal Brooke** | `jamal-brooke` | SME business advice & everyday operations FAQ researcher |
| 21 | **Piston** | `piston` | Automotive websites, vehicle pricing & spec API researcher |
| 22 | **Stonks** | `stonks` | Live market value, FX currency rates & financial API researcher |
