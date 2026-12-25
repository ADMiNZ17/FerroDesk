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

## Hybrid XLSX Studio Prop Contract

- Plain value edits send `formula: null` and `value` as typed (`""` clears the cell).
- Formula edits send `formula` **without** the leading `=` (raw OOXML `<f>` text, e.g., `"SUM(F15:F30)"`) and `value: ""`.
- Edits targeting multiple sheets in the same workbook may be batched in a single save call.
- Always surface explicit **Open in Excel / LibreOffice** and **Reload & Sync** actions alongside the in-app grid so users can seamlessly switch between quick edits and native desktop Excel features.

## Splash, Onboarding & Release Notes

- `SplashScreen.tsx` displays live boot stages and progress; always derive the 2-letter monogram fallback dynamically from `companyName` when no custom logo is uploaded.
- `OnboardingWizard.tsx` leaves the **company logo empty by default**, provides a clear **Skip optional fields** button on Malaysia LHDN/banking fields, supports restoring an existing `.db`/folder/`.zip` backup, and lets users start clean or opt into synthetic demo data.
- `WhatsNewModal.tsx` reads `Automation/src/data/versions.ts` (mirrored from `docs/releases/versions.json`) following `v[Framework].[MajorUI].[FixQoS]`.

## Shell & Build Reminders

- On Windows PowerShell 5.1, run `npm run build; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }` (never `&&` / `||`).
- Verify `tsc --noEmit` passes with 0 errors before reporting UI work complete.
