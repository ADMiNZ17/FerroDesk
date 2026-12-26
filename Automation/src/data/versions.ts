export type ReleaseCategory = "frameworks" | "ui_ux" | "fixes_qos";

export type ReleaseStatus = "released" | "roadmap";

export interface VersionSchemeDigit {
  position: string;
  key: ReleaseCategory;
  label: string;
  shortLabel: string;
  description: string;
}

export interface ReleaseEntry {
  version: string;
  date: string;
  title: string;
  stage: string;
  status: ReleaseStatus;
  summary: string;
  frameworks: string[];
  ui_ux: string[];
  fixes_qos: string[];
}

export const CURRENT_APP_VERSION = "1.1.1";

export const VERSION_SCHEME_FORMULA = "v[Framework].[MajorUI].[FixQoS]";

export const VERSION_SCHEME_LEGEND: VersionSchemeDigit[] = [
  {
    position: "1st Digit",
    key: "frameworks",
    label: "Frameworks / Integrations",
    shortLabel: "Frameworks",
    description:
      "AI runtime backends (OpenVINO, CUDA, Lemonade), installer architecture, and major platform integrations.",
  },
  {
    position: "2nd Digit",
    key: "ui_ux",
    label: "Major UI / UX Changes",
    shortLabel: "UI & UX",
    description:
      "New workspaces, editors, setup flows, visual layouts, and major workflow upgrades.",
  },
  {
    position: "3rd Digit",
    key: "fixes_qos",
    label: "Minor Bug Fixes & QoS",
    shortLabel: "QoS & Fixes",
    description:
      "Performance tuning, GPU/CPU efficiency, polish, stability fixes, and non-IT usability improvements.",
  },
];

export const APP_RELEASES: ReleaseEntry[] = [
  {
    version: "1.1.1",
    date: "2026-12-26",
    title:
      "FerroDesk v1.1.1 — Dual-Framework Edition (AMD + NVIDIA) & Full Non-IT Clean Mode",
    stage:
      "Dual-Framework Release — AMD Lemonade + NVIDIA CUDA (--features ai-lemonade,ai-cuda); Intel OpenVINO upcoming",
    status: "released",
    summary:
      "Ships a unified Dual-Framework Windows release supporting both AMD Lemonade / Ryzen AI NPU and managed NVIDIA CUDA local inference, paired with a completely jargon-free Non-IT Clean Mode.",
    frameworks: [
      "Dual-Framework Windows FerroDesk.exe & Setup.exe compiled with --features ai-lemonade,ai-cuda supporting both AMD Lemonade / Ryzen AI XDNA 1 NPU and NVIDIA CUDA",
      "Managed NVIDIA CUDA runtime with 1-click llama-server auto-downloader into %LOCALAPPDATA%\\FerroDesk\\bin\\llama-cuda and streaming Hugging Face GGUF downloads into %LOCALAPPDATA%\\FerroDesk\\models\\gguf",
      "Dedicated Python cuda_worker (PyTorch CUDA + ONNX Runtime GPU) for sub-millisecond bilingual LHDN categorization, deliberation, and GPU benchmarking with clean VRAM release on exit",
    ],
    ui_ux: [
      "Full Non-IT Clean Mode when Developer Mode is OFF: plain-English Recommended / Available / Not supported model badges, unified friendly Local AI Engine card, and zero CUDA/Lemonade/VRAM/CLI jargon",
      "Developer Mode ON preserves full technical telemetry: multi-GPU ? hover tooltip (GPU0 Dedicated / GPU1 Integrated APU), Multi-Vendor AI Framework switcher, live VRAM headroom, and GPU/NPU benchmarks",
      "Hardware-adaptive Settings & Analytics views with live GGUF download progress bars and instant SQLite-persisted model selection synced across tabs",
    ],
    fixes_qos: [
      "Fixed Windows NPU detection false-positive (USB Input Device) and virtual display adapter priority filtering (Meta Virtual Monitor / extension Graphics Adapter)",
      "Cleaned dedicated GPU accelerator tag to concise RTX3080 (removing misleading IGPU_ prefix on dedicated GPUs)",
      "Eliminated rapid-click and pre-mount IPC race conditions on model switching with serialized save queues and monotonic sequence guards",
    ],
  },
  {
    version: "0.1.0",
    date: "2026-12-24",
    title:
      "FerroDesk First Public Baseline — Modular AI, Onboarding, Hybrid XLSX Studio & Ethical Installer",
    stage:
      "Modular AI Baseline (OpenVINO • CUDA • Lemonade • Cloud-Only)",
    status: "released",
    summary:
      "Neutral, local-first desktop business automation suite built on Rust + Tauri v2 + React 19 with SQLite WAL ledger, pure-Rust OOXML engine, and modular hardware-aware AI.",
    frameworks: [
      "Live Windows Hardware Probe detecting CPU cores, GPU/VRAM, NPU, system RAM, and installed AI runtimes with automatic framework recommendation",
      "Pluggable AiBackendAdapter with Cargo feature-flag isolation: Intel OpenVINO, NVIDIA CUDA, AMD Lemonade / Ryzen AI, and Cloud-Only modes",
      "Pure-Rust zero-COM OOXML spreadsheet engine preserving workbook styles, formulas, merged cells, sharedStrings parity, and calcChain integrity",
      "Ethical Windows Setup.exe (Admin UAC, custom Templates directory + Workspace ACL) and two-mode Uninstall.exe (Keep Data vs Wipe All with 1-click ZIP backup)",
    ],
    ui_ux: [
      "Refined glassmorphic Startup Splash Screen with live boot stages, progress indicator, and smooth fade-out",
      "4-Step First-Timer Company Setup & optional Logo Wizard (empty logo by default) with 1-click Restore Existing Database / Backup support",
      "Hybrid XLSX Studio featuring an in-app multi-sheet grid editor alongside one-click Open in Excel / LibreOffice and Reload & Sync",
      "FerroDesk neutral branding across Sidebar, TopBar, and workspace shell with dynamic company monogram or uploaded logo",
      "In-app What's New & Release Notes timeline with systematic v[Framework].[MajorUI].[FixQoS] category filtering",
    ],
    fixes_qos: [
      "Event-driven calm-weather canvas idle pause eliminating ~40% idle iGPU compositing overhead behind frosted glass",
      "Reduced-motion & QoS-aware transitions across Splash, Onboarding, and modal overlays for both Dark and Light modes",
      "Clean Non-IT Mode hiding low-level hardware/kernel telemetry unless Developer Mode is enabled",
      "Zero-flicker real-time curtain scrubbing and deterministic integer-sen SQLite accounting integrity checks",
    ],
  },
  {
    version: "1.0.0",
    date: "Roadmap Preview",
    title:
      "Unified Multi-Framework Distribution & Online Modular Resource Manifest",
    stage:
      "Planned Major Milestone — Merging OpenVINO + CUDA + Lemonade Online",
    status: "roadmap",
    summary:
      "Consolidates modular AI builds into a single FerroDesk installer with on-demand runtime downloads, direct Malaysia LHDN MyInvois integration, and optional encrypted sync.",
    frameworks: [
      "Unified online modular resource manifest allowing one-click in-app installation of Intel OpenVINO, NVIDIA CUDA, or AMD Lemonade runtimes without separate builds",
      "Direct Malaysia LHDN MyInvois e-Invoice API submission, validation, and QR receipt archival",
      "Optional end-to-end encrypted workspace snapshot sync for multi-device disaster recovery",
    ],
    ui_ux: [
      "Full bilingual English (EN) & Bahasa Malaysia (BM) interface translation across all views and generated documents",
      "Interactive AI Runtime Manager with live model download progress, VRAM budget meter, and benchmark verification",
      "Custom invoice & quotation template designer with live PDF preview",
    ],
    fixes_qos: [
      "Automated delta backups on schema migration with one-click rollback",
      "Signed auto-updater channel with staged rollout verification",
    ],
  },
];
