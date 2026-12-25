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
| **`v0.1.0`** *(current)* | Baseline Multi-Framework Preview | Standalone Cargo feature flags (`ai-lemonade`, `ai-cuda`, `ai-openvino`), Onboarding Wizard, Hybrid XLSX Studio, Ethical NSIS installer/uninstaller. |
| **`v0.1.1`** *(template)* | Minor Bug Fixes & QoS | OOXML edge cases, accessibility tweaks, GPU/CPU idle polish. |
| **`v0.2.0`** *(template)* | Major UI / UX | Upgraded dashboards, multi-company profiles, reporting polish. |
| **`v1.0.0`** *(planned)* | Unified Frameworks Release | Online Resource Manifest merging verified OpenVINO + CUDA + Lemonade bundles with delta downloads. |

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
