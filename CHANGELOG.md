# Changelog

All notable changes to **FerroDesk** (`ferro-desk`) are documented in this file.

## Systematic Versioning Scheme

Releases follow a strict 3-bucket scheme:

**`v<Frameworks/Integrations>.<Major UI/UX>.<Minor Fix & QoS>`**

| Bucket | Position | Meaning | Examples |
| :--- | :--- | :--- | :--- |
| **Frameworks / Integrations** | `MAJOR` (`vX.0.0`) | Modular AI runtime integrations, hardware backends, installer distribution merges, or major external protocol integrations. | `v0.x.x` = standalone multi-framework preview stage; `v1.0.0` = unified OpenVINO + CUDA + Lemonade online resource manifest merge. |
| **Major UI / UX** | `MINOR` (`v0.Y.0`) | New user-facing workflows, redesigns, major views, or onboarding/editor suites. | `v0.1.0` = baseline suite (Onboarding, Hybrid XLSX Studio, City Window Glass UI); `v0.2.0` = major UI/UX redesign. |
| **Minor Fix & QoS** | `PATCH` (`v0.1.Z`) | Bug fixes, GPU/CPU efficiency tuning, OOXML edge cases, accessibility, and Quality-of-Service polish. | `v0.1.1` = QoS/bug fix patch. |

Machine-readable release metadata is maintained in [docs/releases/versions.json](docs/releases/versions.json) and mirrored in `Automation/src/data/versions.ts` (which powers the in-app **What's New** modal).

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
