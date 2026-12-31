# Automation/AI_CONTEXT.md — Frontend Engineering Context (FerroDesk)

This file documents hard-won frontend lessons and invariants for `Automation/src/` (React 19, TypeScript, Tailwind v4, Vite 6, Tauri v2).

## Critical Performance Lesson: WebView2 Frosted Glass (~40% Idle GPU Trap)

- **The Trap:** Combining `backdrop-filter: blur(22px)` (`Automation/src/index.css`) with a continuous 60 FPS full-bleed `<canvas>` animation caused **~40% idle integrated GPU (iGPU) usage** on Windows WebView2 — even when nothing visibly changed on screen.
- **The Fix (DO NOT regress):**
  - Keep `dpr = 1` on the ambient city/weather canvas in `Automation/src/components/CityWindowScenery.tsx`.
  - Cap active weather animations (rain, thunder, scene transitions) at **~30 FPS** (`FRAME_INTERVAL_MS = 33`).
  - Use an **event-driven idle pause**: once calm weather finishes settling, stop `requestAnimationFrame` completely until the next time-of-day, weather, or resize event.
  - Respect `reducedMotion` preferences across animations, Aurora glows, and splash transitions.

## Ceiling Studio Downlights

- The 5 symmetrical ceiling studio downlights use a **static CSS optical stack** (zero continuous JS animation or per-frame canvas recomputation). Keep them pure CSS so they cost zero idle GPU cycles.

## Blender Cloth Curtains

- Curtain frames live under `Automation/public/scenes/curtains/` (`curtain_frame_00.png` .. `curtain_frame_39.png`).
- **Zero-flicker scrubbing invariant:** Render/swap preloaded frames via an offscreen canvas buffer rather than changing `<img>` `src` directly on every pointer move, which avoids blank-frame flashes and V-gap tearing during fast drags.

## Non-IT Clean Mode (`testingMode`)

- `testingMode` defaults to `false` in `Automation/src/App.tsx`.
- When `testingMode === false`, **hide** low-level kernel/timing telemetry, raw NPU pass counts, and debug diagnostics so business owners see a calm, readable interface.

## Auto-Send Timer Edit-Cancel Check

- In `Automation/src/components/BusinessChatPanel.tsx`, the 10-second Auto-Send countdown **must** cancel immediately (`cancelAutoSendForManualEdit`) whenever the user manually edits the input draft. Never re-arm the timer on keystrokes while the user is revising text.

## Built-In GridCraft Studio (`GridCraftView.tsx`) & Image Handling (`v1.3.0`)

- Navigation replaces the `XLSX Studio` label with **`GridCraft`** (keeping `xlsx_studio` route compatibility): Light Excel-paper default + 1-click Dark/Light toggle, full **9-tab Ribbon** (0 dead buttons), Name Box, Formula Bar (`Tab`/`Enter` commit-and-move), bottom Excel-style worksheet tabs, native 50–200% zoom scaling with glued sticky headers & Freeze Panes, Excel right-click context menu, Find & Replace, Format Painter, Data Validation, and Direct Open in Excel/LibreOffice + Reload/Sync to SQLite.
- **Image Rendering, Paste & Toggle**: Renders both native Excel 365 **`"in_cell"` RichData** (centered `object-contain`, Formula Bar `[img]` chip, never raw `#VALUE!`) and **`"over_cells"` DrawingML** images (drag-to-move + resize handles). Supports `Ctrl+V` clipboard image paste, `Insert → Picture`, and the floating **`Place in Cell` ↔ `Place over Cells`** toggle button.
- **Required Attribution:** Always display the visible **`Powered by GridCraft`** pill with hover card & clickable external links (`https://getartcraft.com/apps/gridcraft` and `https://craft.wiki/apps/gridcraft/overview/`) via the allowlisted `open_external_url` Tauri command (dual-licensed MIT OR Apache-2.0 by ArtCraft / `storytold/gridcraft`).
- Plain value edits send `formula: null` and `value` as typed (`""` clears the cell). Formula edits send `formula` **without** the leading `=` (raw OOXML `<f>` text) and `value: ""`.

## Expense Claims, Smart Dual-Logo & Warehouse Inventory (`v1.2.0`)

- **`ExpenseClaimsView.tsx`**: Option C 4-KPI strip + `claim_form.pdf` drag-and-drop dropzone + `Scan Claims/` button + Option B split table & live right-hand PDF Auto-Tally Inspector (`VERIFIED_MATCH` / `MISMATCH_FLAGGED`) + two-way live sync of `SUBMITTED` claims into Document Filing Records.
- **Smart Dual-Logo (`OnboardingWizard.tsx` / `SettingsView.tsx`)**: Landscape (`>1.15:1`) and Square/Portrait (`≤1.15:1`) upload slots with automatic aspect-ratio detection, instant `Company Setup` + template auto-sync, and clean removal restoring `"COMPANY LOGO"` boxes.
- **`WarehouseView.tsx`**: Option C 4-KPI strip + Card/Table toggle + Add/Edit modal with manual picture upload (`Database/inventory_images/`) and conditional toggles for `Batch` (`batch_number`), `Perishable` (`manufacture_date` + `expired_date` FEFO 30-day alerts), and `Serialized (S/N)` (`inventory_serials`). Integrated directly into `FilingBuilderModal.tsx` via **Pick from Warehouse**.

## Splash, Onboarding & Release Notes

- `SplashScreen.tsx` displays live boot stages and progress; always derive the 2-letter monogram fallback dynamically from `companyName` when no custom logo is uploaded.
- `OnboardingWizard.tsx` leaves the **company logo empty by default**, provides a clear **Skip optional fields** button on Malaysia LHDN/banking fields, supports restoring an existing `.db`/folder/`.zip` backup, and lets users start clean or opt into synthetic demo data.
- `WhatsNewModal.tsx` reads `Automation/src/data/versions.ts` (mirrored from `docs/releases/versions.json`) following `v[Framework].[MajorUI].[FixQoS]`.

## Shell & Build Reminders

- On Windows PowerShell 5.1, run `npm run build; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }` (never `&&` / `||`).
- Verify `tsc --noEmit` passes with 0 errors before reporting UI work complete.
