# Automation/src-tauri/installer/AI_CONTEXT.md — Windows Installer & Uninstaller Context (FerroDesk)

This file documents the ethical packaging, ACL, NSIS hook ordering, and uninstall-safety invariants for **FerroDesk** on Windows.

## Ethical `perMachine` NSIS Installer Design

- Configured with `installMode: "perMachine"` in `tauri.conf.json` so installation explicitly requests standard Windows Admin UAC once.
- **No silent bloat:** Installer hooks (`hooks.nsh`) must never silently download multi-gigabyte AI models during `v0.1.0` setup; they only probe hardware and pre-select the recommended AI framework.
- **Hardware check:** Run a lightweight hidden PowerShell CIM probe during install to display CPU/GPU/NPU/RAM and pre-select `LEMONADE_AMD`, `CUDA_NVIDIA`, `OPENVINO_INTEL`, or `CLOUD_ONLY` (always user-overridable).

## Tauri v2 NSIS Hook Ordering Trap

- `installerHooks` is `!include`d **before** `MUI_PAGE_WELCOME`/`MUI_PAGE_DIRECTORY` **and** before `Var PassiveMode`/`Var UpdateMode`.
- Place custom post-install pages inside `!macro NSIS_HOOK_PREFINISHPAGE` and avoid referencing undeclared later variables (use `${GetParameters}`/`${GetOptions}` or expand functions inside the macro).

## Narrow `Program Files` Write-ACL Grant

- Standard daily app launches must **never** trigger UAC elevation prompts.
- Only when the user chooses a workspace folder inside `$INSTDIR` / `Program Files`, grant Modify permissions **strictly on that `Workspace` subfolder** (never on the binary root or system folders):

```text
icacls "$TemplatesDir" /grant "*S-1-5-32-545:(OI)(CI)M" /T /C
```

(`*S-1-5-32-545` is the locale-independent built-in `Users` group SID.)

## Workspace Pointer Schema (`%PROGRAMDATA%\ADMNZ_SSM\workspace.json`)

Written by `NSIS_HOOK_POSTINSTALL` and read first by `workspace::resolve_ssm_root()` (internal folder name retained for backward compatibility):

```json
{
  "workspace_root": "C:\\Program Files\\FerroDesk\\Workspace",
  "templates_dir": "C:\\Program Files\\FerroDesk\\Workspace\\Templete",
  "installed_mode": true,
  "ai_framework": "LEMONADE_AMD"
}
```

Resolution priority in `workspace.rs`:
1. `%PROGRAMDATA%\ADMNZ_SSM\workspace.json`
2. `%LOCALAPPDATA%\ADMNZ_SSM\workspace.json`
3. Portable/dev ancestor scan (`Templete/` + `Database/`)
4. Safe default `<AppExeDir>\Workspace`

## Non-Destructive Reinstall Invariant

- `NSIS_HOOK_POSTINSTALL` creates `Templete`, `Database`, `Quatation`, `Invoice`, `Local Order`, `Service Order`, and `Claims` if missing.
- Bundled blank `.xlsx` templates (6 normalized master templates in `Templete/`, zero media/drawings/RichData) are copied **ONLY if the target file does not already exist** — reinstalling or upgrading must **never** overwrite customized user templates or live SQLite databases.
- Release distribution (`v1.3.0`) ships both **`Ferrodesk_installation.exe`** (NSIS `perMachine` installer embedding two-mode `Uninstall.exe`) and **`Ferrodesk-temporary.exe`** (standalone portable/direct-run binary).

## Two-Mode `Uninstall.exe` Safety Contract & Self-Delete Pattern

`HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\...` registers our dedicated two-mode `Uninstall.exe` showing both the **App Folder** and the **Database / Templates Folder**:

1. **Mode 1 — Delete App Only (Default / Safe):** Removes `$INSTDIR` binaries, shortcuts, and uninstall registry entry while **preserving** `Database\`, `Templete\`, generated filings, and `workspace.json`.
2. **Mode 2 — Wipe All (Factory Reset / Destructive):** Displays a prominent **WARNING**, provides a **1-click "Create ZIP Backup to Desktop first"** button (`ADMNZ_SSM_Backup_YYYYMMDD_HHMMSS.zip`), and keeps Wipe All **disabled** until the user checks a confirmation checkbox.
3. **Windows self-deleting executable rule:** A running `Uninstall.exe` cannot delete itself from `$AppFolder` due to Windows file locking. Use Stage 1 → Stage 2 self-copy to `$TEMP\...` relaunch (`/UNINST_STAGE2 /APPDIR=`) + `/REBOOTOK` and delayed hidden `cmd.exe` cleanup in `.onGUIEnd`.

## PowerShell 5.1 & Build Tooling Notes

- Install NSIS 3.x (`makensis.exe`) on the build machine before running `Automation/src-tauri/installer/uninstaller/build_uninstaller.ps1` and `npx tauri build --bundles nsis`.
- Use `;` and `$LASTEXITCODE` in PowerShell 5.1 build scripts (never `&&` or `||`).
