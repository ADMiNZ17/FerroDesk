# Automation/src-tauri/AI_CONTEXT.md — Rust Backend Engineering Context (FerroDesk)

This file captures backend invariants, hardware realities, and build rules for `Automation/src-tauri/`.

## Expense Claims, GridCraft Engine, Dual-Logo RichData & Warehouse Backend (`v1.3.0` / `v1.2.0`)

- **`claims.rs`**: Generates the clean 6-sheet Hybrid A4 `Templete/Claim_Form_Template.xlsx` (Portrait `Claim Summary` & `Company Setup`, Landscape `Travel & Mileage`, auto-hiding/auto-duplicating `Travel & Mileage (Cont.)`, `Allowances & Lodging`, `Misc & Purchases`), configurable Mileage Rate (default RM 0.60/km), pure-Rust `FlateDecode` PDF parser scanning `<Workspace>/Claims/*.pdf`, recomputing integer-`sen` totals, flagging mismatches, archiving under `Database/claims_archive/`, and two-way live syncing `SUBMITTED` claims into Document Filing Records (`.xlsx` + A4 PDF).
- **`gridcraft_engine.rs`**: Clean-room pure-Rust formula evaluator (**55+ Excel formulas**, cross-sheet refs, cycle detection) and relative-reference Fill-Down shifter modeled on `storytold/gridcraft` (MIT OR Apache-2.0, referenced temporarily in gitignored `/temp/gridcraft`). Never counts RichData `"Place in Cell"` image cells (`vm` attribute + `#VALUE!`) as Formula Audit errors. Zero `wgpu`/DirectX WebView2 conflicts.
- **Native Excel 365 `"Place in Cell"` RichData (`excel.rs`, `xlsx_studio.rs`, `company.rs`)**: `sync_template_logos_smart` pairs dual-logo aspect-ratio matching (Landscape `>1.15:1` / Square `≤1.15:1`) with native Excel 365 RichData OOXML (`xl/metadata.xml`, `xl/richData/richValueRel.xml`, `rdrichvalue.xml`, `rdrichvaluestructure.xml`, `rdRichValueTypes.xml`, `HasRichDataType=True`, `Shapes=0`), keeping `embed_over_cells_drawing` for `"over_cells"` toggling.
- **`inventory.rs`**: Manages `inventory_items`, `inventory_serials`, and `inventory_movements` (plus `app_sequences` for `CLM`/`SKU` so existing `document_sequences` CHECK constraints remain untouched). Enforces conditional fields (`is_batch_tracked`, `is_perishable` -> `manufacture_date` + `expired_date` FEFO 30-day alerts, `is_serialized` -> per-unit `S/N` count sync). Stores uploaded images in `Database/inventory_images/`. Hooked into `commands::create_filing` (`apply_filing_stock_hook`).
- **`open_external_url`**: Allowlists `http://`/`https://` URLs only (used by GridCraft attribution links).

## Pure-Rust OOXML (`.xlsx`) Invariants

Templates and generated business filings are manipulated directly as ZIP/XML packages in `excel.rs` (and `xlsx_studio.rs`) with **zero COM/Excel dependency**. Every edit must preserve Excel desktop compatibility:

1. **`xl/sharedStrings.xml` parity:** `count` and `uniqueCount` attributes **must** exactly match the real entry/reference counts (`uniqueCount == sst.strings.len()`).
2. **`xl/calcChain.xml` parity:** Every cell containing a `<f>` formula tag across workbook sheets must map 1-to-1 with `xl/calcChain.xml` entries, or Excel will trigger a *"We found a problem with some content"* repair dialog.
3. **Logo-free template handling:** Never strip `xl/media/image1.png` (and `image2.png` if present), `xl/drawings/`, `xl/richData/`, or `xl/metadata.xml`. When no custom company logo is uploaded, swap in a valid **transparent 1×1 PNG** placeholder so drawing XML relationships stay intact.
4. **Dynamic template labels:** `ADMNZ_Local_Order_Template.xlsx` uses `B17="Delivery Address"` (`C18..C20`) instead of `"Bank Details"` (used in QT/INV/SO templates). Inspect `B17`/`B18` dynamically so Local Order delivery addresses are never overwritten with bank details.
5. **Preserve shared formulas:** Do not corrupt `t="shared"` / `si="0"` formula references when updating adjacent rows or cells.
6. **Atomic saves & path safety:** Write modified `.xlsx` archives to a temp file and rename atomically over the target. Restrict XLSX Studio file operations to `.xlsx` files strictly inside `Templete/`, `Quatation/`, `Invoice/`, `Local Order/`, and `Service Order/` (reject `..`, absolute paths, and escaping symlinks).

## AMD XDNA 1 NPU vs Radeon 780M iGPU Reality

- **XDNA 1 NPU (Lemonade):** 4B-parameter chat LLMs are **not supported** on XDNA 1 in Lemonade — route interactive chat LLM inference to GPU/iGPU (e.g., Radeon 780M) or cloud APIs.
- **VitisAI Execution Provider (`VitisAIExecutionProvider`):** Works well on XDNA 1 for small INT8/ONNX models (e.g., `multilingual-e5-small` embeddings and lightweight classification) served by the local Python worker on `http://127.0.0.1:13306`.
- **Token-budgeting lesson (`n_ctx: 4096`):** Local `llama-server` / Lemonade instances default to compact context windows (`n_ctx: 4096`). Always budget prompt + history + `max_tokens` (`1400–1800`) and perform an automatic zero-history retry if the local server rejects prompt length.

## Cargo Feature Flags

Modular AI backends are gated behind `AiBackendAdapter` so developers can compile/test runtimes independently:

- `ai-lemonade` — AMD Lemonade / Ryzen AI (`13305` / `13306`)
- `ai-cuda` — NVIDIA CUDA (`nvidia-smi` probe + local server)
- `ai-openvino` — Intel OpenVINO (`AUTO:NPU,GPU,CPU`)
- `ai-all` (default) — enables all three backends

Verify compilation under `--no-default-features --features ai-lemonade`, `--features ai-cuda`, `--features ai-openvino`, and default `ai-all`.

## SQLite WAL & Accounting Rules

- Connection setup enables `PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;`.
- **Exact integer-`sen` accounting:** Store all monetary values as `INTEGER` sen (`RM * 100`). Never use floating-point math for ledger totals or let an LLM compute financial sums.
- Keep migrations **idempotent** (check `PRAGMA table_info(...)` before `ALTER TABLE`) and embed `001_initial_schema.sql` with `include_str!` as a fresh-install fallback.
- Never hardcode personal defaults in Rust code or seed personal sample rows into a brand-new blank database; provide an explicit opt-in demo seed helper instead.
- All workspace path resolution flows through `workspace::resolve_ssm_root()` (no hardcoded `C:\Users\<name>\...` paths). Note: internal pointer folder/DB filenames currently remain `ADMNZ_SSM\workspace.json` and `Database\admnz_ssm.db` for backward compatibility.

## Windows Build & Test Notes

- Shell is **Windows PowerShell 5.1**: use `;` and check `$LASTEXITCODE`, never `&&` or `||`.
- **Windows MSVC `link.exe`:** Run `cargo test` inside the Visual Studio MSVC developer environment on Windows so native TLS and bundled SQLite C compilation link cleanly.
- Never print or assert real personal bank account numbers, phone numbers, addresses, or client names in unit tests.
