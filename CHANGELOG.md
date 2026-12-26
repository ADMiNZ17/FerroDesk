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
