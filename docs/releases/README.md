# FerroDesk Release Documentation & "What's New" Framework

This directory maintains structured, human- and machine-readable release notes for **FerroDesk** (`ferro-desk`).

## Systematic Versioning Contract

Every release uses the 3-bucket format:

```text
v<Frameworks/Integrations>.<Major UI/UX>.<Minor Fix & QoS>
```

| Bucket | Position | Meaning | Examples |
| :--- | :--- | :--- | :--- |
| **Frameworks / Integrations** | `MAJOR` (`vX.0.0`) | Modular AI runtime integrations (`OpenVINO`, `CUDA`, `Lemonade`), Online Resource Manifest, installer distribution merges, or major external protocols. | `v0.x.x` = standalone multi-framework preview; `v1.0.0` = unified online modular resource downloader. |
| **Major UI / UX** | `MINOR` (`v0.Y.0`) | Major UI/UX changes, redesigns, new views, or onboarding/editor suites. | `v0.1.0` = baseline suite; `v0.2.0` = major UI/UX evolution. |
| **Minor Fix & QoS** | `PATCH` (`v0.1.Z`) | Minor bug fixes, OOXML edge-case patches, GPU/CPU efficiency tuning, and QoS polish. | `v0.1.1` = QoS / bug fix patch. |

## Files in This Directory

- `versions.json` — Canonical JSON feed mirroring `Automation/src/data/versions.ts` (used by the in-app **What's New** modal).
- `vX.Y.Z.md` — Detailed release notes page per tagged version (attached to GitHub Releases).

## `versions.json` Schema

Keep entries ordered **newest first**:

```json
[
  {
    "version": "0.1.1",
    "date": "YYYY-MM-DD",
    "title": "Short release headline",
    "stage": "Multi-Framework Preview",
    "frameworks": [
      "Framework, runtime, or installer integration changes"
    ],
    "ui_ux": [
      "Major UI or workflow changes"
    ],
    "fixes_qos": [
      "Bug fixes, performance tuning, and quality-of-service polish"
    ]
  }
]
```

## Planned Release Progression

| Version | Focus | Notes |
| :--- | :--- | :--- |
| **`v1.3.2`** *(current)* | All-6 Template Logo Auto-Placement Patch | Adds structural empty `D3:E6` & `A1:B4`/`A1:B3` logo-box fallback detection in `excel.rs`, always restores `"COMPANY LOGO"` on clear/normalize, and standardizes all 6 clean, zero-PII master templates (including embedded portable templates) to uniform `COMPANY LOGO` boxes. |
| `v1.3.1` *(released)* | Embedded Blank Templates Patch | Embeds all 5 clean blank QT/INV/LO/SO templates (~71 KB) directly into the Rust binary (`include_bytes!`) so standalone `Ferrodesk-temporary.exe` seeds all 6/6 templates offline + upgrade auto-sync + 1-click Restore Missing Templates UI. |
| `v1.3.0` *(released)* | GridCraft 90% Excel Parity & Overflow Claims | Dual AI (AMD + NVIDIA) binaries (`Ferrodesk_installation.exe` & `Ferrodesk-temporary.exe`) + GridCraft Studio (90%+ Excel parity, native RichData `Place in Cell` / `Place over Cells` toggle) + Smart Dual-Logo engine + 6-sheet Hybrid A4 Overflow Claim Form & Filing sync. |
| `v1.2.0` *(milestone)* | Claims, GridCraft & Warehouse Foundation | Expense Claims `claim_form.pdf` Auto-Tally, initial GridCraft Studio (MIT/Apache-2.0 attribution), and Full Warehouse Inventory (`Batch`, `Perishable` Mfg/Exp, `Serialized S/N`, photos). |
| `v1.1.1` *(released)* | Dual-Framework Edition (AMD + NVIDIA) | Unified AMD Lemonade + NVIDIA CUDA (`ai-lemonade,ai-cuda`), streaming GGUF downloader, Python `cuda_worker`, Full Non-IT Clean Mode. |
| `v0.1.0` *(released)* | Baseline Multi-Framework Preview | Standalone Cargo feature flags (`ai-lemonade`, `ai-cuda`, `ai-openvino`), Onboarding Wizard, Hybrid XLSX Studio, Ethical NSIS installer/uninstaller. |
| `v2.0.0` *(planned)* | 3-Vendor Online Merge | Adds Intel OpenVINO (`ai-openvino`) + unified Online Resource Manifest with delta downloads. |

## Checklist for Cutting a New Release

1. Decide the next version using `v[Framework].[MajorUI].[FixQoS]`.
2. Update version numbers in:
   - `Automation/package.json`
   - `Automation/src-tauri/Cargo.toml`
   - `Automation/src-tauri/tauri.conf.json`
3. Prepend the new release entry to both:
   - `docs/releases/versions.json`
   - `Automation/src/data/versions.ts`
4. Add a matching section to `CHANGELOG.md` and create `docs/releases/vX.Y.Z.md` from the template below.
5. Run a PII/secret scan across tracked files before committing or tagging.
6. Build release installers via CI or locally and publish binaries to **GitHub Releases** (never commit `.exe` or `.msi` files to Git).

## Multi-Version "What's New" Template (`docs/releases/vX.Y.Z.md`)

```markdown
# FerroDesk vX.Y.Z

**Release Date:** YYYY-MM-DD  
**Stage:** Multi-Framework Preview | Unified Release  
**Previous Version:** vA.B.C

## Highlights
- One-sentence summary of what matters most to business owners, programmers, and engineers.

## Frameworks / Integrations
- ...

## Major UI / UX
- ...

## Minor Fixes & QoS
- ...

## Upgrade & Data Safety Notes
- Upgrading via `Setup.exe` preserves existing `Database/`, `Templete/`, and generated filings.
- Recommended: create a backup snapshot before major `vX.0.0` migrations.

## Verification
- [ ] `npm run build` (`tsc && vite build`) passes
- [ ] `cargo test` passes for default and modular feature flags (`ai-lemonade`, `ai-cuda`, `ai-openvino`)
- [ ] Installer & two-mode uninstaller smoke-tested
- [ ] PII audit passed (no live DB, bank details, phone numbers, real client names, or API keys)
```
