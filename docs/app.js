"use strict";

(function () {
  const REPO_OWNER = "ADMiNZ17";
  const REPO_NAME = "FerroDesk";
  const REPO_BRANCH = "main";
  const REPO_BASE = `https://github.com/${REPO_OWNER}/${REPO_NAME}`;
  const RAW_README_URL = `https://raw.githubusercontent.com/${REPO_OWNER}/${REPO_NAME}/${REPO_BRANCH}/README.md`;
  const RELEASE_V132_URL = `${REPO_BASE}/releases/tag/v1.3.2`;
  const RELEASE_V131_URL = `${REPO_BASE}/releases/tag/v1.3.1`;
  const RELEASE_V130_URL = `${REPO_BASE}/releases/tag/v1.3.0`;
  const RELEASE_V120_URL = `${REPO_BASE}/releases/tag/v1.2.0`;
  const RELEASE_V111_URL = `${REPO_BASE}/releases/tag/v1.1.1`;
  const RELEASE_V010_URL = `${REPO_BASE}/releases/tag/v0.1.0`;
  const THEME_STORAGE_KEY = "ferrodesk_docs_theme";

  /* ------------------------------------------------------------------------
     Embedded Offline Fallbacks
     ------------------------------------------------------------------------ */
  const FALLBACK_RELEASES = [
    {
      version: "1.3.2",
      date: "2027-01-01",
      edition: "All-6 Template Logo Auto-Placement & Standardized COMPANY LOGO Boxes",
      download_url: RELEASE_V132_URL,
      title:
        "FerroDesk v1.3.2 — All-6 Template Logo Auto-Placement & Standardized COMPANY LOGO Boxes",
      stage:
        "Patch Release — All-6 Template Logo Auto-Placement (Dual-Framework AMD + NVIDIA)",
      frameworks: [
        "Structural fallback detection in excel::find_company_logo_cell_in_sheet for empty merged D3:E6 and A1:B4/A1:B3 header logo boxes so both fresh and existing user templates receive native Excel 365 \"Place in Cell\" RichData logos",
        "Standardized D3:E6 to \"COMPANY LOGO\" across all 5 clean, zero-PII business templates (Invoice, Local Order, Quotation, Service Order Itemized, Service Order Package) matching Claim_Form_Template.xlsx — automatically re-embedded into standalone Ferrodesk-temporary.exe",
        "Always writes \"COMPANY LOGO\" into detected logo boxes on clear/normalize via sync_template_logos_smart (65/65 Rust tests)",
      ],
      ui_ux: [
        "Consistent \"COMPANY LOGO\" placeholder across all 6 master templates when no company logo is uploaded",
      ],
      fixes_qos: [
        "Resolves Invoice_Template.xlsx and Local_Order_Template.xlsx skipping logo placement when D3:E6 had no placeholder text",
        "Resolves inconsistent casing (\"Logo Pasted here\" / \"Logo pasted here\") while keeping all 6 master templates 100% zero-PII",
      ],
    },
    {
      version: "1.3.1",
      date: "2027-01-01",
      edition: "Embedded Blank Templates Patch (Portable 6/6 Fix)",
      download_url: RELEASE_V131_URL,
      title:
        "FerroDesk v1.3.1 — Embedded Blank Templates for Standalone Portable EXE & 1-Click Template Restore",
      stage:
        "Patch Release — Standalone Portable Template Fix (Dual-Framework AMD + NVIDIA)",
      frameworks: [
        "Compile-time embedded 5 blank master Excel templates (~71 KB) directly in Rust binary (workspace.rs) so standalone Ferrodesk-temporary.exe seeds all 6/6 templates offline",
        "Auto-syncs existing Company Setup & dual Place-in-Cell logos on startup when missing templates are restored on an already-configured PC",
        "New restore_missing_templates Tauri IPC command & zero-PII/zero-asset ZIP guard unit test",
      ],
      ui_ux: [
        "1-click amber Restore Missing Templates button in Business Filings whenever any template is missing",
      ],
      fixes_qos: [
        "Fixes standalone Ferrodesk-temporary.exe showing 1/6 Linked instead of 6/6 Linked on fresh PCs",
        "Non-destructive seeding preserves customized user templates",
      ],
    },
    {
      version: "1.3.0",
      date: "2027-01-01",
      edition: "GridCraft 90% Excel Parity, Place-in-Cell Logos & Hybrid A4 Overflow Claims",
      download_url: RELEASE_V130_URL,
      title:
        "FerroDesk v1.3.0 — GridCraft 90% Excel Parity, Native Excel 365 Place-in-Cell Logos & Hybrid A4 Overflow Claims",
      stage:
        "Dual-Framework Release — AMD Lemonade + NVIDIA CUDA (Ferrodesk_installation.exe & Ferrodesk-temporary.exe)",
      frameworks: [
        "Dual-Framework Windows binaries (--no-default-features --features ai-lemonade,ai-cuda): Ferrodesk_installation.exe (NSIS perMachine installer + Claims/ dir + embedded 2-mode Uninstall.exe) and Ferrodesk-temporary.exe (portable/direct-run)",
        "6-sheet Hybrid A4 Templete/Claim_Form_Template.xlsx (Portrait Claim Summary & Company Setup, Landscape Travel & Mileage + Cont., Allowances & Lodging, Misc & Purchases), FlateDecode claim_form.pdf auto-tally & two-way live Filing sync",
        "Native Excel 365 \"Place in Cell\" RichData OOXML auto-placement (HasRichDataType=True, Shapes=0) paired with Smart Dual-Logo aspect-ratio engine",
        "GridCraft-compatible pure-Rust formula engine (55+ formulas, cross-sheet recalc, Fill-Down) crediting ArtCraft storytold/gridcraft (MIT OR Apache-2.0)",
      ],
      ui_ux: [
        "GridCraft Studio (90%+ Excel parity): Light Excel-paper default + Dark/Light toggle, 9-tab Ribbon, 50-200% zoom, Freeze Panes, right-click menu, Find & Replace, Format Painter & Data Validation",
        "Full image rendering & Excel-style toggle: Place in Cell RichData ([img] chip) + Place over Cells DrawingML (drag/resize), Ctrl+V paste, Insert -> Picture & floating toggle button",
        "Smart Dual-Logo upload slots in Company Setup & Onboarding with clean removal restoring COMPANY LOGO boxes",
      ],
      fixes_qos: [
        "0 Formula Audit errors on RichData Place-in-Cell image cells & 6 clean blank zero-PII master templates",
        "NSIS installer creates Claims/ directory; gitignored /temp/, Claims/, inventory_images/, claims_archive/ & Uninstall.exe",
        "0% idle GPU overhead preserved across all views",
      ],
    },
    {
      version: "1.2.0",
      date: "2026-12-30",
      edition: "Expense Claims PDF Auto-Tally, Initial GridCraft & Warehouse Suite",
      download_url: RELEASE_V120_URL,
      title:
        "FerroDesk v1.2.0 — Expense Claims PDF Auto-Tally, Initial Built-In GridCraft & Full Warehouse Suite",
      stage:
        "Internal Milestone — Claims, GridCraft & Warehouse Foundation (Dual AI AMD + NVIDIA)",
      frameworks: [
        "Initial GridCraft-compatible pure-Rust formula engine (crediting ArtCraft storytold/gridcraft, MIT OR Apache-2.0)",
        "Pure-Rust FlateDecode PDF claim_form.pdf parser & deterministic integer-sen tally verifier",
        "Full Warehouse & Stock Inventory tables with manual photo upload, Batch, Perishable Mfg/Exp FEFO & Serialized S/N tracking",
      ],
      ui_ux: [
        "Expense Claims Auto-Tally Inspector & Warehouse Card/Table toggle with Pick from Warehouse in FilingBuilderModal",
      ],
      fixes_qos: [
        "Fixed legacy claim workbook formula/range defects & added /temp/, Claims/, inventory_images/, claims_archive/ to .gitignore",
      ],
    },
    {
      version: "1.1.1",
      date: "2026-12-26",
      edition: "Dual-Framework Edition (AMD + NVIDIA)",
      download_url: RELEASE_V111_URL,
      title:
        "FerroDesk v1.1.1 — Dual-Framework Edition (AMD + NVIDIA) & Full Non-IT Clean Mode",
      stage:
        "Dual-Framework Release — AMD Lemonade + NVIDIA CUDA (--features ai-lemonade,ai-cuda); Intel OpenVINO upcoming",
      frameworks: [
        "Dual-Framework Windows FerroDesk.exe & Setup.exe (--no-default-features --features ai-lemonade,ai-cuda) supporting BOTH AMD Lemonade / Ryzen AI XDNA 1 NPU and NVIDIA CUDA with hardware-aware auto-routing",
        "NVIDIA CUDA llama-server auto-downloader into %LOCALAPPDATA%\\FerroDesk\\bin\\llama-cuda with deterministic clean-exit VRAM release on shutdown",
        "Streaming Hugging Face GGUF model downloader into %LOCALAPPDATA%\\FerroDesk\\models\\gguf with resumable verification and live progress telemetry",
        "Optional Python cuda_worker powered by PyTorch CUDA and ONNX Runtime GPU alongside the AMD npu_worker (VitisAIExecutionProvider)",
      ],
      ui_ux: [
        "Full Non-IT Clean Mode when Developer Mode is OFF: plain-English Recommended / Available / Not supported model badges, friendly Local AI Engine card, unsupported-model download guardrail, and zero CUDA/Lemonade/VRAM/CLI jargon across views",
        "Full technical detail preserved when Developer Mode is ON with hardware-adaptive Settings & Analytics views",
        "Multi-GPU ? hover tooltip distinguishing GPU0 Dedicated vs GPU1 Integrated APU with per-adapter VRAM details",
        "Live GGUF download progress bar & instant persisted model selection synced across Settings, Analytics AI, and Chat tabs",
      ],
      fixes_qos: [
        "Fixed Windows \\bNPU\\b regex false-positive matching USB Input Device during hardware auto-detection",
        "Virtual display adapter priority filtering excluding Meta Virtual Monitor and extension Graphics Adapter in favor of real discrete/integrated GPUs",
        "Concise RTX3080 accelerator tag formatting for cleaner hardware status badges",
        "Serialized IPC race-condition fixes preventing state conflicts during rapid model or framework switching",
      ],
    },
    {
      version: "0.1.0",
      date: "2026-12-24",
      edition: "AMD Hardware Edition",
      download_url: RELEASE_V010_URL,
      title:
        "FerroDesk First Public Baseline — AMD Edition, Onboarding, Hybrid XLSX Studio & Ethical Installer",
      stage:
        "AMD-Only Release (--features ai-lemonade) • v1.0.0 merges OpenVINO + CUDA + Lemonade online",
      frameworks: [
        "Live Windows Hardware Check (CPU, GPU/VRAM, NPU, RAM & installed runtimes)",
        "Modular pluggable AiBackendAdapter architecture: AMD Lemonade / Ryzen AI live in v0.1.0; NVIDIA CUDA & Intel OpenVINO isolated via Cargo feature flags",
        "Pure-Rust zero-COM OOXML engine preserving workbook styles, formulas, sharedStrings parity, and calcChain integrity",
        "Ethical Windows Setup.exe (Admin UAC, custom Templates folder + narrow ACL grant) and two-mode Uninstall.exe (Keep Data vs Wipe All with 1-click ZIP backup)",
      ],
      ui_ux: [
        "Startup Splash / Loading Screen with live initialization stages & smooth fade-out",
        "4-Step First-Timer Company Setup & optional Logo entrance wizard (empty logo by default) with Restore Existing Backup support",
        "Hybrid XLSX Studio (in-app multi-sheet grid editor + one-click Open in Excel / LibreOffice + Reload & Sync)",
        "Curved glossy glass shell with live City Window Scenery, Dark & Light modes, and clickable v0.1.0 What's New viewer",
      ],
      fixes_qos: [
        "Event-driven calm-weather canvas idle pause eliminating ~40% idle iGPU load behind frosted glass",
        "Clean Non-IT Mode hiding kernel/hardware telemetry unless Developer Mode is enabled",
        "Isolated temp-SQLite Rust test suite (30/30 passing on fresh GitHub clones) & 0-PII release hardening",
      ],
    },
  ];

  const FALLBACK_README_MD = `# FerroDesk — Business Automation Suite (v1.3.2 Dual-Framework AMD + NVIDIA)

> Offline-first Windows desktop business automation built with **Rust**, **Tauri v2**, **React 19**, **SQLite WAL**, pure-Rust **OOXML**, **GridCraft** (MIT/Apache-2.0), and modular **Edge AI** (AMD Lemonade + NVIDIA CUDA live in v1.3.2).

## Quick Links
- **Download Installer (\`Ferrodesk_installation.exe\`):** [v1.3.2 Installer](${REPO_BASE}/releases/download/v1.3.2/Ferrodesk_installation.exe)
- **Download Portable (\`Ferrodesk-temporary.exe\`):** [v1.3.2 Portable](${REPO_BASE}/releases/download/v1.3.2/Ferrodesk-temporary.exe)
- **Verify Checksums (\`SHA256SUMS.txt\`):** [v1.3.2 Checksums](${REPO_BASE}/releases/download/v1.3.2/SHA256SUMS.txt)
- **Release Notes:** [GitHub Release v1.3.2](${RELEASE_V132_URL}) • [v1.3.1](${RELEASE_V131_URL}) • [v1.3.0](${RELEASE_V130_URL}) • [v1.2.0](${RELEASE_V120_URL}) • [v1.1.1](${RELEASE_V111_URL}) • [v0.1.0](${RELEASE_V010_URL})
- **Source Repository:** [github.com/${REPO_OWNER}/${REPO_NAME}](${REPO_BASE})
- **Edit This README:** [Modify README.md on GitHub](${REPO_BASE}/edit/${REPO_BRANCH}/README.md)

## Key Capabilities
1. **GridCraft Studio (90%+ Excel Parity):** 9-tab Ribbon, 55+ formulas, native Excel 365 **Place in Cell** / **Place over Cells** image rendering, \`Ctrl+V\` paste, and floating toggle button.
2. **Smart Dual-Logo & Hybrid A4 Overflow Claims:** Landscape/Square auto-ratio matching with native RichData placement + 6-sheet \`Claim_Form_Template.xlsx\`, \`FlateDecode\` \`claim_form.pdf\` auto-tally, and live sync of \`SUBMITTED\` claims into Document Filing Records.
3. **Full Warehouse Suite (\`v1.2.0\`):** Inventory tracking (\`Batch\`, \`Perishable\` FEFO, \`Serialized S/N\`, photos).
4. **Dual-Framework Hardware-Aware Edge AI:** Unified **AMD Ryzen iGPU / Lemonade + XDNA 1 NPU** and **NVIDIA GeForce RTX / CUDA** with Full Non-IT Clean Mode.

*(Offline preview rendered. Click "Reload Live README" when online to pull the full README.md from GitHub.)*`;

  const SOURCE_FILES = [
    // Frontend
    {
      path: "Automation/src/App.tsx",
      category: "Frontend",
      summary:
        "Root React 19 shell: SplashScreen boot sequence, OnboardingWizard gate, workspace navigation, and modals.",
    },
    {
      path: "Automation/src/components/SplashScreen.tsx",
      category: "Frontend",
      summary:
        "Glassmorphic startup loading overlay with live boot stages, progress bar, and smooth fade-out.",
    },
    {
      path: "Automation/src/components/OnboardingWizard.tsx",
      category: "Frontend",
      summary:
        "4-step First-Timer Company Setup & optional empty-by-default Logo wizard with Restore Backup drawer.",
    },
    {
      path: "Automation/src/views/XlsxStudioView.tsx",
      category: "Frontend",
      summary:
        "Hybrid XLSX Studio: workbook explorer, import/create/duplicate, Save to .xlsx, Direct Excel edit & Reload/Sync.",
    },
    {
      path: "Automation/src/components/XlsxGridEditor.tsx",
      category: "Frontend",
      summary:
        "Interactive multi-sheet spreadsheet grid with formula bar, sticky headers, keyboard nav, and unsaved cell highlights.",
    },
    {
      path: "Automation/src/components/CityWindowScenery.tsx",
      category: "Frontend",
      summary:
        "Live weather/time office window scenery with QoS event-driven calm-weather canvas idle pause.",
    },
    {
      path: "Automation/src/lib/hardwareUi.ts",
      category: "Frontend",
      summary:
        "Deterministic AMD/NVIDIA/Cloud model compatibility scoring (Recommended / Available / Not supported) and Full Non-IT Clean Mode UI helpers.",
    },
    {
      path: "Automation/src/views/SettingsView.tsx",
      category: "Frontend",
      summary:
        "Hardware-adaptive Settings: Full Non-IT Clean Mode Local AI Engine card, multi-GPU ? tooltip, Accessibility, QoS tiers, and Company Setup trigger.",
    },
    {
      path: "Automation/src/views/FilingsView.tsx",
      category: "Frontend",
      summary:
        "QT/INV/LO/SO ledger with one-click conversion, Edit in Studio, Direct Excel Edit, and PDF export.",
    },
    {
      path: "Automation/src/components/WhatsNewModal.tsx",
      category: "Frontend",
      summary:
        "In-app version timeline and v[Framework].[MajorUI].[FixQoS] category filter modal.",
    },
    {
      path: "Automation/src/data/versions.ts",
      category: "Frontend",
      summary:
        "Typed release notes metadata and systematic versioning legend consumed by the desktop UI.",
    },

    // Rust Backend
    {
      path: "Automation/src-tauri/src/lib.rs",
      category: "Rust Backend",
      summary:
        "Tauri v2 application entry point registering all 55 IPC commands and Rust modules.",
    },
    {
      path: "Automation/src-tauri/src/commands.rs",
      category: "Rust Backend",
      summary:
        "Tauri IPC command surface bridging React views to SQLite, OOXML, hardware probe, and AI runtimes.",
    },
    {
      path: "Automation/src-tauri/src/hardware.rs",
      category: "Rust Backend",
      summary:
        "Hidden-console Windows CIM/Registry CPU, GPU/VRAM, NPU, RAM, and runtime auto-detector.",
    },
    {
      path: "Automation/src-tauri/src/workspace.rs",
      category: "Rust Backend",
      summary:
        "Workspace pointer resolver (%PROGRAMDATA%/FerroDesk/workspace.json), DB discovery, and ZIP backup restore.",
    },
    {
      path: "Automation/src-tauri/src/db.rs",
      category: "Rust Backend",
      summary:
        "SQLite WAL initializer, idempotent schema migrations, and clean neutral demo seeding.",
    },
    {
      path: "Automation/src-tauri/src/company.rs",
      category: "Rust Backend",
      summary:
        "Company profile persistence, document sequence prefixes, logo storage, and template synchronization.",
    },
    {
      path: "Automation/src-tauri/src/xlsx_studio.rs",
      category: "Rust Backend",
      summary:
        "Path-safe .xlsx file listing, workbook XML parsing, formula/cell patching, import, and SQLite sync.",
    },
    {
      path: "Automation/src-tauri/src/excel.rs",
      category: "Rust Backend",
      summary:
        "Pure-Rust zero-COM OOXML engine preserving styles, sharedStrings count/uniqueCount, calcChain, and logo drawings.",
    },
    {
      path: "Automation/src-tauri/src/cuda_runtime.rs",
      category: "Rust Backend",
      summary:
        "NVIDIA CUDA llama-server auto-downloader (%LOCALAPPDATA%/FerroDesk/bin/llama-cuda), streaming Hugging Face GGUF downloader, and clean-exit VRAM release.",
    },
    {
      path: "Automation/src-tauri/src/ai_backends/lemonade.rs",
      category: "Rust Backend",
      summary:
        "AMD Lemonade / Ryzen AI backend adapter (live in v1.1.1 Dual-Framework Edition & v0.1.0 AMD baseline).",
    },
    {
      path: "Automation/src-tauri/src/ai_backends/cuda.rs",
      category: "Rust Backend",
      summary:
        "NVIDIA CUDA backend adapter (live in v1.1.1 Dual-Framework Edition via --features ai-cuda).",
    },
    {
      path: "Automation/src-tauri/src/ai_backends/openvino.rs",
      category: "Rust Backend",
      summary:
        "Feature-gated Intel OpenVINO backend adapter (--features ai-openvino, upcoming).",
    },

    // AI Workers
    {
      path: "Automation/cuda_worker/cuda_server.py",
      category: "AI Workers",
      summary:
        "Optional Python NVIDIA CUDA worker providing PyTorch CUDA and ONNX Runtime GPU inference/embedding services.",
    },
    {
      path: "Automation/cuda_worker/setup_cuda_worker.ps1",
      category: "AI Workers",
      summary:
        "Windows PowerShell installer creating an isolated virtual environment with PyTorch CUDA and ONNX Runtime GPU.",
    },

    // Installer
    {
      path: "Automation/src-tauri/tauri.conf.json",
      category: "Installer",
      summary:
        "Tauri v2 bundle configuration, perMachine NSIS settings, templates resource map, and FerroDesk identity.",
    },
    {
      path: "Automation/src-tauri/installer/hooks.nsh",
      category: "Installer",
      summary:
        "NSIS custom pages for Templates/Workspace folder + narrow ACL grant, live hardware check, and non-destructive install.",
    },
    {
      path: "Automation/src-tauri/installer/uninstaller/uninstall.nsi",
      category: "Installer",
      summary:
        "Dedicated two-mode Uninstall.exe: Delete App Only (Keep DB) vs Wipe All with 1-click Desktop ZIP backup.",
    },

    // Templates
    {
      path: "Templete/Quotation_Template.xlsx",
      category: "Templates",
      summary:
        "Sanitized logo-free Quotation master workbook (QT-COMP-0000 placeholder).",
    },
    {
      path: "Templete/Invoice_Template.xlsx",
      category: "Templates",
      summary:
        "Sanitized logo-free Invoice master workbook (INV-COMP-0000 placeholder).",
    },
    {
      path: "Templete/Local_Order_Template.xlsx",
      category: "Templates",
      summary:
        "Sanitized logo-free Local Order master workbook (LO-COMP-0000 placeholder).",
    },
    {
      path: "Templete/Service_Order_Itemized_Template.xlsx",
      category: "Templates",
      summary:
        "Sanitized logo-free Service Order (Itemized) master workbook (SO-COMP-0000 placeholder).",
    },
    {
      path: "Templete/Service_Order_Package_Template.xlsx",
      category: "Templates",
      summary:
        "Sanitized logo-free Service Order (Package) master workbook (SO-COMP-0000 placeholder).",
    },

    // AI Context Docs
    {
      path: "AI_CONTEXT.md",
      category: "AI Context Docs",
      summary:
        "Root AI-to-AI architecture map, mistake-prevention invariants, and PII/Git safety gates.",
    },
    {
      path: "Automation/AI_CONTEXT.md",
      category: "AI Context Docs",
      summary:
        "Frontend QoS lessons (WebView2 40% GPU trap, Non-IT mode, curtain scrubbing, XLSX Studio contract).",
    },
    {
      path: "Automation/src-tauri/AI_CONTEXT.md",
      category: "AI Context Docs",
      summary:
        "Rust OOXML parity traps, XDNA 1 4B LLM ceiling, Cargo AI feature flags, and Windows MSVC build rules.",
    },
    {
      path: "Automation/src-tauri/installer/AI_CONTEXT.md",
      category: "AI Context Docs",
      summary:
        "NSIS perMachine hook ordering, narrow Workspace ACLs, pointer schema, and safe uninstall semantics.",
    },
    {
      path: "docs/ai-handoff/SWARM_COMMUNICATION_LOG.md",
      category: "AI Context Docs",
      summary:
        "Multi-agent swarm ownership log, QA PII scan audit trail, and inter-model handoff template.",
    },
  ];

  /* ------------------------------------------------------------------------
     Helpers
     ------------------------------------------------------------------------ */
  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function sanitizeUrl(url) {
    const trimmed = String(url || "").trim();
    if (
      /^https?:\/\//i.test(trimmed) ||
      trimmed.startsWith("./") ||
      trimmed.startsWith("#")
    ) {
      return trimmed;
    }
    return "#";
  }

  function copyText(text, btn) {
    const markCopied = () => {
      const prev = btn.textContent;
      btn.textContent = "Copied!";
      btn.classList.add("copied");
      window.setTimeout(() => {
        btn.textContent = prev;
        btn.classList.remove("copied");
      }, 1600);
    };

    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(markCopied).catch(() => {
        fallbackCopy(text, markCopied);
      });
    } else {
      fallbackCopy(text, markCopied);
    }
  }

  function fallbackCopy(text, onDone) {
    const area = document.createElement("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    try {
      document.execCommand("copy");
      onDone();
    } catch (_) {
      // Ignore copy failure in restricted contexts
    }
    document.body.removeChild(area);
  }

  /* ------------------------------------------------------------------------
     1. Dark / Light Theme Toggle
     ------------------------------------------------------------------------ */
  function initTheme() {
    const root = document.documentElement;
    const toggleBtn = document.getElementById("theme-toggle");
    const iconEl = document.getElementById("theme-icon");
    const labelEl = document.getElementById("theme-label");

    let saved = "dark";
    try {
      const stored = window.localStorage.getItem(THEME_STORAGE_KEY);
      if (stored === "light" || stored === "dark") saved = stored;
    } catch (_) {
      // Ignore storage access errors
    }

    const applyTheme = (mode) => {
      if (mode === "dark") {
        root.classList.add("dark");
        if (iconEl) iconEl.textContent = "☀";
        if (labelEl) labelEl.textContent = "Light";
      } else {
        root.classList.remove("dark");
        if (iconEl) iconEl.textContent = "☾";
        if (labelEl) labelEl.textContent = "Dark";
      }
      try {
        window.localStorage.setItem(THEME_STORAGE_KEY, mode);
      } catch (_) {
        // Ignore storage errors
      }
    };

    applyTheme(saved);

    if (toggleBtn) {
      toggleBtn.addEventListener("click", () => {
        const next = root.classList.contains("dark") ? "light" : "dark";
        applyTheme(next);
      });
    }
  }

  /* ------------------------------------------------------------------------
     2. Copy Buttons (Static + Dynamic)
     ------------------------------------------------------------------------ */
  function initCopyButtons() {
    document.addEventListener("click", (ev) => {
      const btn = ev.target.closest(".copy-btn");
      if (!btn) return;

      const targetId = btn.getAttribute("data-copy-target");
      if (targetId) {
        const target = document.getElementById(targetId);
        if (target) copyText(target.textContent || "", btn);
        return;
      }

      const wrap = btn.closest(".md-code-wrap");
      if (wrap) {
        const code = wrap.querySelector("pre code");
        if (code) copyText(code.textContent || "", btn);
      }
    });
  }

  /* ------------------------------------------------------------------------
     3. Multi-Version & What's New Hub
     ------------------------------------------------------------------------ */
  let loadedReleases = FALLBACK_RELEASES;
  let activeVersionFilter = "all";

  function normalizeReleasesPayload(raw) {
    const list = Array.isArray(raw)
      ? raw
      : raw && Array.isArray(raw.releases)
        ? raw.releases
        : [];
    if (list.length === 0) return FALLBACK_RELEASES;

    return list.map((item) => ({
      version: String(item.version || "1.1.1"),
      date: String(item.date || "2026-12-26"),
      edition: item.edition
        ? String(item.edition)
        : "Dual-Framework Edition (AMD + NVIDIA)",
      download_url: sanitizeUrl(
        item.release_url || item.download_url || RELEASE_V111_URL
      ),
      title: String(item.title || "FerroDesk Release"),
      stage: String(item.stage || ""),
      frameworks: Array.isArray(item.frameworks) ? item.frameworks : [],
      ui_ux: Array.isArray(item.ui_ux) ? item.ui_ux : [],
      fixes_qos: Array.isArray(item.fixes_qos) ? item.fixes_qos : [],
    }));
  }

  function updateFilterCounts() {
    let fwCount = 0;
    let uiCount = 0;
    let qosCount = 0;
    loadedReleases.forEach((rel) => {
      fwCount += rel.frameworks.length;
      uiCount += rel.ui_ux.length;
      qosCount += rel.fixes_qos.length;
    });
    const counts = {
      all: fwCount + uiCount + qosCount,
      frameworks: fwCount,
      ui_ux: uiCount,
      fixes_qos: qosCount,
    };
    Object.keys(counts).forEach((key) => {
      const el = document.querySelector(`[data-count="${key}"]`);
      if (el) el.textContent = String(counts[key]);
    });
  }

  function renderReleaseCards() {
    const container = document.getElementById("release-cards");
    if (!container) return;

    const showFw =
      activeVersionFilter === "all" || activeVersionFilter === "frameworks";
    const showUi =
      activeVersionFilter === "all" || activeVersionFilter === "ui_ux";
    const showQos =
      activeVersionFilter === "all" || activeVersionFilter === "fixes_qos";

    container.innerHTML = loadedReleases
      .map((rel) => {
        const buckets = [];
        if (showFw && rel.frameworks.length) {
          buckets.push(`
            <div class="release-bucket bucket-fw">
              <h4>Frameworks &amp; Integrations (${rel.frameworks.length})</h4>
              <ul>${rel.frameworks.map((i) => `<li>${escapeHtml(i)}</li>`).join("")}</ul>
            </div>
          `);
        }
        if (showUi && rel.ui_ux.length) {
          buckets.push(`
            <div class="release-bucket bucket-ui">
              <h4>Major UI &amp; UX (${rel.ui_ux.length})</h4>
              <ul>${rel.ui_ux.map((i) => `<li>${escapeHtml(i)}</li>`).join("")}</ul>
            </div>
          `);
        }
        if (showQos && rel.fixes_qos.length) {
          buckets.push(`
            <div class="release-bucket bucket-qos">
              <h4>QoS &amp; Fixes (${rel.fixes_qos.length})</h4>
              <ul>${rel.fixes_qos.map((i) => `<li>${escapeHtml(i)}</li>`).join("")}</ul>
            </div>
          `);
        }

        return `
          <article class="glass-card release-card">
            <div class="release-top">
              <div>
                <div class="release-badges">
                  <span class="status-badge status-live">Live Release</span>
                  <span class="mono-badge">v${escapeHtml(rel.version)}</span>
                  <span class="mono-tag">${escapeHtml(rel.edition)}</span>
                  <span class="muted-note">${escapeHtml(rel.date)}</span>
                </div>
                <h3>${escapeHtml(rel.title)}</h3>
                ${rel.stage ? `<p class="release-stage">${escapeHtml(rel.stage)}</p>` : ""}
              </div>
              <a
                href="${escapeHtml(rel.download_url)}"
                target="_blank"
                rel="noopener noreferrer"
                class="btn btn-primary btn-sm"
              >
                ⬇ Download v${escapeHtml(rel.version)}
              </a>
            </div>
            <div class="release-buckets">${buckets.join("")}</div>
          </article>
        `;
      })
      .join("");
  }

  function initVersionsHub() {
    const statusEl = document.getElementById("versions-source-status");
    const pills = document.querySelectorAll("[data-version-filter]");

    pills.forEach((pill) => {
      pill.addEventListener("click", () => {
        activeVersionFilter = pill.getAttribute("data-version-filter") || "all";
        pills.forEach((p) => {
          const active = p === pill;
          p.classList.toggle("is-active", active);
          p.setAttribute("aria-selected", active ? "true" : "false");
        });
        renderReleaseCards();
      });
    });

    updateFilterCounts();
    renderReleaseCards();

    fetch("./releases/versions.json", { cache: "no-cache" })
      .then((res) => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return res.json();
      })
      .then((data) => {
        loadedReleases = normalizeReleasesPayload(data);
        updateFilterCounts();
        renderReleaseCards();
        if (statusEl) {
          statusEl.textContent = "Synced live from ./releases/versions.json";
        }
      })
      .catch(() => {
        if (statusEl) {
          statusEl.textContent = "Showing embedded v1.1.1 release feed (offline-ready)";
        }
      });
  }

  /* ------------------------------------------------------------------------
     4. Main Source Code Explorer (Direct View & Modify Links)
     ------------------------------------------------------------------------ */
  function initSourceExplorer() {
    const searchInput = document.getElementById("source-search");
    const tabsWrap = document.getElementById("source-category-tabs");
    const tbody = document.getElementById("source-table-body");
    const countEl = document.getElementById("source-count");
    if (!tabsWrap || !tbody) return;

    const categories = [
      "All",
      "Frontend",
      "Rust Backend",
      "AI Workers",
      "Installer",
      "Templates",
      "AI Context Docs",
    ];
    let activeCategory = "All";
    let searchTerm = "";

    const renderTabs = () => {
      tabsWrap.innerHTML = categories
        .map((cat) => {
          const active = cat === activeCategory;
          return `
            <button
              type="button"
              class="cat-tab ${active ? "is-active" : ""}"
              data-cat="${escapeHtml(cat)}"
              role="tab"
              aria-selected="${active ? "true" : "false"}"
            >
              ${escapeHtml(cat)}
            </button>
          `;
        })
        .join("");
    };

    const renderRows = () => {
      const q = searchTerm.trim().toLowerCase();
      const filtered = SOURCE_FILES.filter((entry) => {
        if (activeCategory !== "All" && entry.category !== activeCategory) {
          return false;
        }
        if (!q) return true;
        return (
          entry.path.toLowerCase().includes(q) ||
          entry.category.toLowerCase().includes(q) ||
          entry.summary.toLowerCase().includes(q)
        );
      });

      if (countEl) {
        countEl.textContent = `Showing ${filtered.length} of ${SOURCE_FILES.length} core files`;
      }

      if (filtered.length === 0) {
        tbody.innerHTML = `
          <tr>
            <td colspan="4" class="muted-note" style="text-align:center; padding: 1.5rem;">
              No source files matched "${escapeHtml(searchTerm)}". Try clearing your search filter.
            </td>
          </tr>
        `;
        return;
      }

      tbody.innerHTML = filtered
        .map((file) => {
          const encodedPath = file.path
            .split("/")
            .map((seg) => encodeURIComponent(seg))
            .join("/");
          const viewUrl = `${REPO_BASE}/blob/${REPO_BRANCH}/${encodedPath}`;
          const editUrl = `${REPO_BASE}/edit/${REPO_BRANCH}/${encodedPath}`;
          return `
            <tr>
              <td class="file-path-cell"><code>${escapeHtml(file.path)}</code></td>
              <td><span class="cat-badge">${escapeHtml(file.category)}</span></td>
              <td>${escapeHtml(file.summary)}</td>
              <td class="col-actions">
                <div class="row-actions">
                  <a
                    href="${viewUrl}"
                    target="_blank"
                    rel="noopener noreferrer"
                    class="btn btn-ghost btn-xs"
                  >
                    View
                  </a>
                  <a
                    href="${editUrl}"
                    target="_blank"
                    rel="noopener noreferrer"
                    class="btn btn-secondary btn-xs"
                  >
                    Modify
                  </a>
                </div>
              </td>
            </tr>
          `;
        })
        .join("");
    };

    tabsWrap.addEventListener("click", (ev) => {
      const btn = ev.target.closest("[data-cat]");
      if (!btn) return;
      activeCategory = btn.getAttribute("data-cat") || "All";
      renderTabs();
      renderRows();
    });

    if (searchInput) {
      searchInput.addEventListener("input", () => {
        searchTerm = searchInput.value || "";
        renderRows();
      });
    }

    renderTabs();
    renderRows();
  }

  /* ------------------------------------------------------------------------
     5. Lightweight Safe Markdown Renderer + Interactive Guide Tabs
     ------------------------------------------------------------------------ */
  function renderInlineMarkdown(text) {
    let out = escapeHtml(text);

    // Inline code first so brackets/asterisks inside code stay literal
    const codeTokens = [];
    out = out.replace(/`([^`]+)`/g, (_, code) => {
      const idx = codeTokens.length;
      codeTokens.push(`<code>${code}</code>`);
      return `\u0000CODE${idx}\u0000`;
    });

    // Links [label](url)
    out = out.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, label, href) => {
      const safe = sanitizeUrl(href.replace(/&amp;/g, "&"));
      const external = /^https?:\/\//i.test(safe)
        ? ' target="_blank" rel="noopener noreferrer"'
        : "";
      return `<a href="${escapeHtml(safe)}"${external}>${label}</a>`;
    });

    // Bold & italic
    out = out.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
    out = out.replace(/\*([^*]+)\*/g, "<em>$1</em>");

    // Restore inline code
    out = out.replace(/\u0000CODE(\d+)\u0000/g, (_, i) => codeTokens[Number(i)]);
    return out;
  }

  function renderMarkdownToHtml(md) {
    const lines = String(md || "").replace(/\r\n/g, "\n").split("\n");
    const html = [];
    let i = 0;

    while (i < lines.length) {
      const line = lines[i];

      // Fenced code blocks
      const fenceMatch = line.match(/^```([\w-]*)/);
      if (fenceMatch) {
        const lang = fenceMatch[1] || "text";
        const codeLines = [];
        i += 1;
        while (i < lines.length && !lines[i].startsWith("```")) {
          codeLines.push(lines[i]);
          i += 1;
        }
        i += 1; // skip closing fence
        html.push(
          `<div class="md-code-wrap"><button type="button" class="copy-btn md-copy-btn">Copy</button><pre><code class="lang-${escapeHtml(
            lang
          )}">${escapeHtml(codeLines.join("\n"))}</code></pre></div>`
        );
        continue;
      }

      // Skip raw HTML badge/details tags gracefully
      if (/^\s*<\/?(div|p|img|details|summary|a|br|hr)\b/i.test(line)) {
        i += 1;
        continue;
      }

      // Horizontal rule
      if (/^\s*(-{3,}|\*{3,}|_{3,})\s*$/.test(line)) {
        html.push("<hr />");
        i += 1;
        continue;
      }

      // Headings
      const headingMatch = line.match(/^(#{1,4})\s+(.+)$/);
      if (headingMatch) {
        const level = headingMatch[1].length;
        html.push(
          `<h${level}>${renderInlineMarkdown(headingMatch[2].trim())}</h${level}>`
        );
        i += 1;
        continue;
      }

      // Blockquote
      if (line.trim().startsWith(">")) {
        const quoteLines = [];
        while (i < lines.length && lines[i].trim().startsWith(">")) {
          quoteLines.push(lines[i].trim().replace(/^>\s?/, ""));
          i += 1;
        }
        html.push(
          `<blockquote><p>${renderInlineMarkdown(quoteLines.join(" "))}</p></blockquote>`
        );
        continue;
      }

      // Markdown table
      if (
        line.includes("|") &&
        i + 1 < lines.length &&
        /^\s*\|?[\s:-]+\|[\s|:-]+\s*$/.test(lines[i + 1])
      ) {
        const splitRow = (row) =>
          row
            .trim()
            .replace(/^\|/, "")
            .replace(/\|$/, "")
            .split("|")
            .map((cell) => cell.trim());

        const headers = splitRow(line);
        i += 2;
        const bodyRows = [];
        while (i < lines.length && lines[i].includes("|") && lines[i].trim()) {
          bodyRows.push(splitRow(lines[i]));
          i += 1;
        }
        html.push(
          `<table><thead><tr>${headers
            .map((h) => `<th>${renderInlineMarkdown(h)}</th>`)
            .join("")}</tr></thead><tbody>${bodyRows
            .map(
              (r) =>
                `<tr>${r
                  .map((c) => `<td>${renderInlineMarkdown(c)}</td>`)
                  .join("")}</tr>`
            )
            .join("")}</tbody></table>`
        );
        continue;
      }

      // Unordered list
      if (/^\s*[-*]\s+/.test(line)) {
        const items = [];
        while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) {
          items.push(lines[i].replace(/^\s*[-*]\s+/, ""));
          i += 1;
        }
        html.push(
          `<ul>${items.map((it) => `<li>${renderInlineMarkdown(it)}</li>`).join("")}</ul>`
        );
        continue;
      }

      // Ordered list
      if (/^\s*\d+\.\s+/.test(line)) {
        const items = [];
        while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
          items.push(lines[i].replace(/^\s*\d+\.\s+/, ""));
          i += 1;
        }
        html.push(
          `<ol>${items.map((it) => `<li>${renderInlineMarkdown(it)}</li>`).join("")}</ol>`
        );
        continue;
      }

      // Empty line
      if (!line.trim()) {
        i += 1;
        continue;
      }

      // Paragraph
      const paraLines = [];
      while (
        i < lines.length &&
        lines[i].trim() &&
        !/^(#{1,4}\s|```|>\s?|\s*[-*]\s+|\s*\d+\.\s+|\s*<\/?(div|details|summary)\b)/i.test(
          lines[i]
        )
      ) {
        paraLines.push(lines[i].trim());
        i += 1;
      }
      if (paraLines.length) {
        html.push(`<p>${renderInlineMarkdown(paraLines.join(" "))}</p>`);
      }
    }

    return html.join("\n");
  }

  function loadLiveReadme() {
    const statusEl = document.getElementById("readme-fetch-status");
    const renderEl = document.getElementById("readme-render");
    if (!renderEl) return;

    if (statusEl) {
      statusEl.textContent = "Fetching live README.md from GitHub...";
    }

    fetch(RAW_README_URL, { cache: "no-cache" })
      .then((res) => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return res.text();
      })
      .then((text) => {
        renderEl.innerHTML = renderMarkdownToHtml(text);
        if (statusEl) {
          statusEl.textContent =
            "Rendered live from raw.githubusercontent.com/ADMiNZ17/FerroDesk/main/README.md";
        }
      })
      .catch(() => {
        renderEl.innerHTML = renderMarkdownToHtml(FALLBACK_README_MD);
        if (statusEl) {
          statusEl.textContent =
            "Offline / pre-publish fallback active — switches automatically to live README.md once published";
        }
      });
  }

  function initGuideTabs() {
    const tabs = document.querySelectorAll("[data-guide-tab]");
    const panels = document.querySelectorAll(".guide-panel");
    const refreshBtn = document.getElementById("refresh-readme-btn");

    tabs.forEach((tab) => {
      tab.addEventListener("click", () => {
        const key = tab.getAttribute("data-guide-tab");
        tabs.forEach((t) => {
          const active = t === tab;
          t.classList.toggle("is-active", active);
          t.setAttribute("aria-selected", active ? "true" : "false");
        });
        panels.forEach((panel) => {
          panel.classList.toggle("is-active", panel.id === `panel-${key}`);
        });
      });
    });

    if (refreshBtn) {
      refreshBtn.addEventListener("click", loadLiveReadme);
    }

    loadLiveReadme();
  }

  /* ------------------------------------------------------------------------
     Bootstrap
     ------------------------------------------------------------------------ */
  document.addEventListener("DOMContentLoaded", () => {
    initTheme();
    initCopyButtons();
    initVersionsHub();
    initSourceExplorer();
    initGuideTabs();
  });
})();
