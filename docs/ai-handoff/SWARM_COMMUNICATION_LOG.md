# Swarm Communication & AI Handoff Log (FerroDesk)

Cross-model engineering handoff log for **FerroDesk** (`ferro-desk`, `v0.1.0`). Keep entries concise, factual, and strictly free of personal/private data (no bank numbers, emails, phone numbers, addresses, real client names, live DB rows, or API keys).

## Claude-First Swarm Architecture

The release swarm separates responsibilities with **strict file ownership** so parallel agents never race on the same file:

| Agent | Model Policy | Primary Slice / Ownership |
| :--- | :--- | :--- |
| `coordinator` | Coordinator (Claude-First, fallback on quota) | Task breakdown, contract freezing, gating `git init`/`git add`, final user review |
| `installer-hw-backend` | Backend engineer | `workspace.rs`, `hardware.rs`, `ai_backends/*`, `db.rs`, `Cargo.toml`, `tauri.conf.json`, `installer/*`, `lib.rs`, `commands.rs` |
| `xlsx-company-backend` | Backend engineer | `company.rs`, `xlsx_studio.rs`, `excel.rs` |
| `onboarding-ux` | Frontend engineer | `versions.json`, `SplashScreen.tsx`, `OnboardingWizard.tsx`, `WhatsNewModal.tsx`, `Sidebar.tsx`, `TopBar.tsx`, `types/app.ts`, `lib/tauri.ts`, `App.tsx`, `SettingsView.tsx` |
| `xlsx-studio-ux` | Frontend engineer | `XlsxGridEditor.tsx`, `XlsxStudioView.tsx`, `FilingsView.tsx` |
| `qa-verifier` | Read/test verifier | `tsc --noEmit`, `vite build`, `cargo test` across all 4 AI feature combos, NSIS audit, PII audit |
| `docs-git-publisher` | Docs & Git gate | `.gitignore`, `LICENSE`, `CHANGELOG.md`, `README.md`, `docs/releases/*`, 4× `AI_CONTEXT.md`, `SWARM_COMMUNICATION_LOG.md` |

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
| QA Deep PII Scan (`#41`) | Pre-GitHub scan across `169` non-ignored files caught **22 legacy PII/secret pattern hits** across `chatbot.rs`, `npu.rs`, `npu_server.py`, `ContactModal.tsx`, `workspace.config.json`, `AUTOMATION_BLUEPRINT.md`, and `Database/README.md` | Routed surgical cleanup to `@installer-hw-backend`, `@onboarding-ux`, and `@docs-git-publisher`; refactored `chatbot::tests` & `npu::tests` to isolated temp DBs; re-verify with QA before any `git init` / `git add`. |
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
- Do **not** run `git init` / `git add` in `docs-git-publisher` until `@coordinator` confirms Wave 1 + QA are green.
- Review and scrub all flagged pre-existing source/config files and `Templete/*.xlsx` templates for personal/company defaults before any public push.
- Install NSIS 3.x (`makensis.exe`) on the build machine before running `build_uninstaller.ps1` and `npx tauri build --bundles nsis`.
