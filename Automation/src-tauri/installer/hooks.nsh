; ============================================================================
; FerroDesk v1.3.0 — Ethical Windows NSIS Installer Hooks
; Publisher: ADMNZ (Windows installer metadata only)
; Included by Tauri v2 NSIS bundler via `bundle.windows.nsis.installerHooks`.
;
; Page & Hook Flow (Tauri v2 compatible):
;   1. Welcome -> License -> Install Dir ($INSTDIR) -> InstFiles (binaries & templates)
;   2. NSIS_HOOK_POSTINSTALL:
;        - Embeds & registers dedicated two-mode Uninstall.exe (if prebuilt)
;        - In silent/passive/update mode (where custom pages are skipped), finalizes
;          default workspace, templates, narrow ACLs, and workspace.json immediately
;   3. NSIS_HOOK_PREFINISHPAGE (runs right after InstFiles, once $INSTDIR is known):
;        - Custom Page 1: Templates & Workspace Folder Picker (default: $INSTDIR\Workspace)
;        - Custom Page 2: Live Hidden PowerShell CIM Hardware Check & AI Framework Selector
;          (OpenVINO Intel / CUDA NVIDIA / Lemonade AMD / Cloud-Only)
;        - On leave of Page 2: runs FerroFinalizeWorkspace to create workspace tree,
;          non-destructively copy missing .xlsx templates, apply narrow Modify ACL
;          (*S-1-5-32-545) if under $INSTDIR/Program Files, and write
;          %PROGRAMDATA%\FerroDesk\workspace.json
;   4. Finish Page (Launch FerroDesk)
; ============================================================================

!include "nsDialogs.nsh"
!include "LogicLib.nsh"

; Custom installer state variables
Var FerroWorkspaceDir
Var FerroTemplatesDir
Var FerroAiFramework
Var FerroHwSummary
Var FerroHwRecommended
Var FerroWsDialog
Var FerroWsTextCtrl
Var FerroWsBrowseBtn
Var FerroHwDialog
Var FerroHwRadioOpenVino
Var FerroHwRadioCuda
Var FerroHwRadioLemonade
Var FerroHwRadioCloud
Var FerroUnattended

; ----------------------------------------------------------------------------
; Helper: Detect /S (silent), /P (passive), or /UPDATE via FileFunc.nsh
; ----------------------------------------------------------------------------
Function FerroCheckUnattended
  Push $0
  Push $1
  StrCpy $FerroUnattended "0"
  ${If} ${Silent}
    StrCpy $FerroUnattended "1"
  ${Else}
    ${GetParameters} $0
    ClearErrors
    ${GetOptions} $0 "/P" $1
    ${IfNot} ${Errors}
      StrCpy $FerroUnattended "1"
    ${EndIf}
    ClearErrors
    ${GetOptions} $0 "/UPDATE" $1
    ${IfNot} ${Errors}
      StrCpy $FerroUnattended "1"
    ${EndIf}
  ${EndIf}
  Pop $1
  Pop $0
FunctionEnd

; ----------------------------------------------------------------------------
; Helper: Escape backslashes and quotes for valid JSON string values
; Input:  top of stack = raw string
; Output: top of stack = JSON-escaped string
; ----------------------------------------------------------------------------
Function FerroJsonEscape
  Exch $R0 ; input string
  Push $R1 ; output accumulator
  Push $R2 ; index
  Push $R3 ; length
  Push $R4 ; current char

  StrCpy $R1 ""
  StrLen $R3 $R0
  StrCpy $R2 0

  ${While} $R2 < $R3
    StrCpy $R4 $R0 1 $R2
    ${If} $R4 == "\"
      StrCpy $R1 "$R1\\"
    ${ElseIf} $R4 == '"'
      StrCpy $R1 '$R1\"'
    ${Else}
      StrCpy $R1 "$R1$R4"
    ${EndIf}
    IntOp $R2 $R2 + 1
  ${EndWhile}

  StrCpy $R0 $R1
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Exch $R0
FunctionEnd

; ----------------------------------------------------------------------------
; Helper: Non-destructively copy all bundled *.xlsx templates from
; $INSTDIR\templates\ into $FerroTemplatesDir ONLY if missing.
; Never overwrites customized user templates on reinstall or upgrade!
; ----------------------------------------------------------------------------
Function FerroCopyMissingTemplates
  Push $0
  Push $1

  ClearErrors
  FindFirst $0 $1 "$INSTDIR\templates\*.xlsx"
  ${DoWhile} $1 != ""
    ${IfNot} ${FileExists} "$FerroTemplatesDir\$1"
      CopyFiles /SILENT "$INSTDIR\templates\$1" "$FerroTemplatesDir\$1"
    ${EndIf}
    FindNext $0 $1
  ${Loop}
  FindClose $0

  Pop $1
  Pop $0
FunctionEnd

; ----------------------------------------------------------------------------
; Helper: Read existing workspace_root from %PROGRAMDATA%\FerroDesk\workspace.json
; (or legacy %PROGRAMDATA%\ADMNZ_SSM\workspace.json) so upgrades/reinstalls
; preserve the user's previously chosen workspace folder.
; ----------------------------------------------------------------------------
Function FerroLoadExistingWorkspaceDefault
  InitPluginsDir
  FileOpen $R0 "$PLUGINSDIR\read_existing_ws.ps1" w
  FileWrite $R0 `$$ErrorActionPreference='SilentlyContinue'$\r$\n`
  FileWrite $R0 `$$candidates=@((Join-Path $$env:PROGRAMDATA 'FerroDesk\workspace.json'),(Join-Path $$env:PROGRAMDATA 'ADMNZ_SSM\workspace.json'))$\r$\n`
  FileWrite $R0 `foreach($$p in $$candidates){if(Test-Path $$p){$$j=Get-Content $$p -Raw|ConvertFrom-Json;if($$j.workspace_root){Set-Content -Path '$PLUGINSDIR\existing_ws.txt' -Value $$j.workspace_root -Encoding ASCII};if($$j.ai_framework){Set-Content -Path '$PLUGINSDIR\existing_fw.txt' -Value $$j.ai_framework -Encoding ASCII};break}}$\r$\n`
  FileClose $R0

  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File "$PLUGINSDIR\read_existing_ws.ps1"'
  Pop $0

  ${If} ${FileExists} "$PLUGINSDIR\existing_ws.txt"
    FileOpen $R1 "$PLUGINSDIR\existing_ws.txt" r
    FileRead $R1 $FerroWorkspaceDir
    FileClose $R1
    ${WordReplace} "$FerroWorkspaceDir" "$\r" "" "+" $FerroWorkspaceDir
    ${WordReplace} "$FerroWorkspaceDir" "$\n" "" "+" $FerroWorkspaceDir
  ${EndIf}

  ${If} ${FileExists} "$PLUGINSDIR\existing_fw.txt"
    FileOpen $R2 "$PLUGINSDIR\existing_fw.txt" r
    FileRead $R2 $FerroAiFramework
    FileClose $R2
    ${WordReplace} "$FerroAiFramework" "$\r" "" "+" $FerroAiFramework
    ${WordReplace} "$FerroAiFramework" "$\n" "" "+" $FerroAiFramework
  ${EndIf}
FunctionEnd

; ----------------------------------------------------------------------------
; Helper: Idempotently create workspace dirs, copy missing templates, apply
; narrow Program Files ACL (*S-1-5-32-545), and write workspace.json
; ----------------------------------------------------------------------------
Function FerroFinalizeWorkspace
  ${If} $FerroWorkspaceDir == ""
    StrCpy $FerroWorkspaceDir "$INSTDIR\Workspace"
  ${EndIf}
  StrCpy $FerroTemplatesDir "$FerroWorkspaceDir\Templete"
  ${If} $FerroAiFramework == ""
    StrCpy $FerroAiFramework "CLOUD_ONLY"
  ${EndIf}

  ; 1. Create workspace directory tree (safe if folders already exist)
  CreateDirectory "$FerroWorkspaceDir"
  CreateDirectory "$FerroTemplatesDir"
  CreateDirectory "$FerroWorkspaceDir\Database"
  CreateDirectory "$FerroWorkspaceDir\Database\backups"
  CreateDirectory "$FerroWorkspaceDir\Database\chat_logs"
  CreateDirectory "$FerroWorkspaceDir\Database\receipts"
  CreateDirectory "$FerroWorkspaceDir\Database\branding"
  CreateDirectory "$FerroWorkspaceDir\Database\inventory_images"
  CreateDirectory "$FerroWorkspaceDir\Database\claims_archive"
  CreateDirectory "$FerroWorkspaceDir\Quatation"
  CreateDirectory "$FerroWorkspaceDir\Invoice"
  CreateDirectory "$FerroWorkspaceDir\Local Order"
  CreateDirectory "$FerroWorkspaceDir\Service Order"
  CreateDirectory "$FerroWorkspaceDir\Claims"

  ; 2. Copy bundled blank .xlsx templates ONLY if missing (never overwrite user templates!)
  Call FerroCopyMissingTemplates

  ; 3. Narrow ACL grant ONLY when workspace is inside $INSTDIR or Program Files
  ;    Uses locale-independent built-in Users SID (*S-1-5-32-545) so standard users
  ;    can write SQLite DB & XLSX filings daily without UAC prompts.
  StrCpy $R5 0
  ${StrLoc} $R6 "$FerroWorkspaceDir" "$INSTDIR" ">"
  ${If} $R6 == "0"
    StrCpy $R5 1
  ${EndIf}
  ${StrLoc} $R6 "$FerroWorkspaceDir" "$PROGRAMFILES" ">"
  ${If} $R6 == "0"
    StrCpy $R5 1
  ${EndIf}
  ${StrLoc} $R6 "$FerroWorkspaceDir" "$PROGRAMFILES64" ">"
  ${If} $R6 == "0"
    StrCpy $R5 1
  ${EndIf}
  ${If} $R5 == 1
    nsExec::ExecToLog 'icacls "$FerroWorkspaceDir" /grant "*S-1-5-32-545:(OI)(CI)M" /T /C'
    Pop $0
  ${EndIf}

  ; 4. Write machine-wide workspace pointer (%PROGRAMDATA%\FerroDesk\workspace.json)
  SetShellVarContext all
  CreateDirectory "$APPDATA\FerroDesk"
  nsExec::ExecToLog 'icacls "$APPDATA\FerroDesk" /grant "*S-1-5-32-545:(OI)(CI)M" /T /C'
  Pop $0

  Push "$FerroWorkspaceDir"
  Call FerroJsonEscape
  Pop $R7

  Push "$FerroTemplatesDir"
  Call FerroJsonEscape
  Pop $R8

  FileOpen $R9 "$APPDATA\FerroDesk\workspace.json" w
  FileWrite $R9 '{$\r$\n'
  FileWrite $R9 '  "workspace_root": "$R7",$\r$\n'
  FileWrite $R9 '  "templates_dir": "$R8",$\r$\n'
  FileWrite $R9 '  "ai_framework": "$FerroAiFramework",$\r$\n'
  FileWrite $R9 '  "installed_mode": true$\r$\n'
  FileWrite $R9 '}$\r$\n'
  FileClose $R9
FunctionEnd

; ----------------------------------------------------------------------------
; Custom Page 1: Templates & Workspace Folder Picker
; Runs AFTER MUI_PAGE_DIRECTORY & InstFiles so $INSTDIR is finalized.
; ----------------------------------------------------------------------------
Function FerroPageWorkspaceCreate
  ; Skip custom pages in silent (/S), passive (/P), or auto-update (/UPDATE) flows
  Call FerroCheckUnattended
  ${If} $FerroUnattended == "1"
    Abort
  ${EndIf}

  ${If} $FerroWorkspaceDir == ""
    Call FerroLoadExistingWorkspaceDefault
  ${EndIf}
  ${If} $FerroWorkspaceDir == ""
    StrCpy $FerroWorkspaceDir "$INSTDIR\Workspace"
  ${EndIf}

  !insertmacro MUI_HEADER_TEXT "Templates & Workspace Folder" "Choose where FerroDesk stores your SQLite database, Excel templates, and generated filings."

  nsDialogs::Create 1018
  Pop $FerroWsDialog
  ${If} $FerroWsDialog == error
    Abort
  ${EndIf}

  ; Disable Back button so user does not re-enter completed InstFiles page
  GetDlgItem $0 $HWNDPARENT 3
  EnableWindow $0 0

  ${NSD_CreateLabel} 0 0 100% 28u "Select the folder for your Database, Excel Templates (Templete\), Quotations, Invoices, Local Orders, and Service Orders. Existing data and customized templates in this folder will never be overwritten."
  Pop $0

  ${NSD_CreateLabel} 0 36u 100% 12u "Workspace Folder (default: $INSTDIR\Workspace):"
  Pop $0

  ${NSD_CreateText} 0 50u 235u 14u "$FerroWorkspaceDir"
  Pop $FerroWsTextCtrl

  ${NSD_CreateBrowseButton} 240u 49u 55u 16u "Browse..."
  Pop $FerroWsBrowseBtn
  ${NSD_OnClick} $FerroWsBrowseBtn FerroOnBrowseWorkspace

  ${NSD_CreateLabel} 0 76u 100% 34u "Tip: Keeping the default folder inside Program Files automatically grants standard-user Modify access strictly to the Workspace subfolder so daily launches never prompt for UAC."
  Pop $0

  nsDialogs::Show
FunctionEnd

Function FerroOnBrowseWorkspace
  ${NSD_GetText} $FerroWsTextCtrl $0
  nsDialogs::SelectFolderDialog "Select FerroDesk Workspace Folder" "$0"
  Pop $1
  ${If} $1 != error
  ${AndIf} $1 != ""
    ${NSD_SetText} $FerroWsTextCtrl "$1"
  ${EndIf}
FunctionEnd

Function FerroPageWorkspaceLeave
  ${NSD_GetText} $FerroWsTextCtrl $FerroWorkspaceDir
  ${If} $FerroWorkspaceDir == ""
    StrCpy $FerroWorkspaceDir "$INSTDIR\Workspace"
  ${EndIf}
  StrCpy $FerroTemplatesDir "$FerroWorkspaceDir\Templete"
FunctionEnd

; ----------------------------------------------------------------------------
; Custom Page 2: Live Hardware Check & AI Framework Selection
; ----------------------------------------------------------------------------
Function FerroRunHardwareProbe
  InitPluginsDir
  StrCpy $FerroHwRecommended "CLOUD_ONLY"
  StrCpy $FerroHwSummary "Hardware probe unavailable. You can manually select your preferred AI framework below."

  ; Write lightweight CIM hardware probe script to temp plugins dir (hidden execution, zero bloat downloads)
  FileOpen $R0 "$PLUGINSDIR\hw_probe.ps1" w
  FileWrite $R0 `$$ErrorActionPreference='SilentlyContinue'$\r$\n`
  FileWrite $R0 `$$cpu=(Get-CimInstance Win32_Processor|Select-Object -First 1);$$cs=(Get-CimInstance Win32_ComputerSystem|Select-Object -First 1)$\r$\n`
  FileWrite $R0 `$$ram=[math]::Round(($$cs.TotalPhysicalMemory/1GB),1)$\r$\n`
  FileWrite $R0 `$$gpus=@(Get-CimInstance Win32_VideoController|ForEach-Object{$$_.Name})$\r$\n`
  FileWrite $R0 `$$npu=(Get-CimInstance Win32_PnPEntity|Where-Object{$$_.PNPClass -eq 'ComputeAccelerator' -or $$_.Name -match 'NPU|IPU Device|AI Boost|XDNA|Hexagon'}|Select-Object -First 1).Name$\r$\n`
  FileWrite $R0 `$$gstr=($$gpus -join ', ');$$rec='CLOUD_ONLY'$\r$\n`
  FileWrite $R0 `if($$gstr -match 'NVIDIA|GeForce|RTX|GTX|Quadro'){$$rec='CUDA_NVIDIA'}elseif($$ram -ge 8 -and ($$npu -match 'AMD|XDNA|IPU' -or $$gstr -match 'AMD|Radeon')){$$rec='LEMONADE_AMD'}elseif($$ram -ge 8 -and ($$npu -match 'Intel|AI Boost' -or $$gstr -match 'Intel|Arc|Iris|UHD')){$$rec='OPENVINO_INTEL'}$\r$\n`
  FileWrite $R0 `$$npuDisp=if($$npu){$$npu}else{'None detected'}$\r$\n`
  FileWrite $R0 `Set-Content -Path '$PLUGINSDIR\hw_rec.txt' -Value $$rec -Encoding ASCII$\r$\n`
  FileWrite $R0 `Set-Content -Path '$PLUGINSDIR\hw_sum.txt' -Value "CPU: $$($$cpu.Name) | RAM: $$ram GB | GPU: $$gstr | NPU: $$npuDisp" -Encoding ASCII$\r$\n`
  FileClose $R0

  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File "$PLUGINSDIR\hw_probe.ps1"'
  Pop $0

  ${If} ${FileExists} "$PLUGINSDIR\hw_rec.txt"
    FileOpen $R1 "$PLUGINSDIR\hw_rec.txt" r
    FileRead $R1 $FerroHwRecommended
    FileClose $R1
    ${WordReplace} "$FerroHwRecommended" "$\r" "" "+" $FerroHwRecommended
    ${WordReplace} "$FerroHwRecommended" "$\n" "" "+" $FerroHwRecommended
  ${EndIf}

  ${If} ${FileExists} "$PLUGINSDIR\hw_sum.txt"
    FileOpen $R2 "$PLUGINSDIR\hw_sum.txt" r
    FileRead $R2 $FerroHwSummary
    FileClose $R2
    ${WordReplace} "$FerroHwSummary" "$\r" "" "+" $FerroHwSummary
    ${WordReplace} "$FerroHwSummary" "$\n" "" "+" $FerroHwSummary
  ${EndIf}
FunctionEnd

Function FerroPageHardwareAiCreate
  Call FerroCheckUnattended
  ${If} $FerroUnattended == "1"
    Abort
  ${EndIf}

  Call FerroRunHardwareProbe

  ${If} $FerroAiFramework == ""
    StrCpy $FerroAiFramework "$FerroHwRecommended"
  ${EndIf}

  !insertmacro MUI_HEADER_TEXT "Hardware Check & AI Framework" "Detected local compute hardware and recommended AI backend (no large models downloaded during setup)."

  nsDialogs::Create 1018
  Pop $FerroHwDialog
  ${If} $FerroHwDialog == error
    Abort
  ${EndIf}

  ${NSD_CreateLabel} 0 0 100% 34u "Detected Hardware: $FerroHwSummary"
  Pop $0

  ${NSD_CreateLabel} 0 38u 100% 12u "Recommended AI Framework: $FerroHwRecommended (you may override below):"
  Pop $0

  ${NSD_CreateRadioButton} 8u 54u 95% 12u "OpenVINO (Intel) — Intel Core Ultra NPU / Arc / CPU (AUTO:NPU,GPU,CPU)"
  Pop $FerroHwRadioOpenVino

  ${NSD_CreateRadioButton} 8u 70u 95% 12u "CUDA (NVIDIA) — NVIDIA GeForce / Workstation GPU (Ollama / llama-server)"
  Pop $FerroHwRadioCuda

  ${NSD_CreateRadioButton} 8u 86u 95% 12u "Lemonade (AMD) — AMD Radeon iGPU + Ryzen AI XDNA NPU"
  Pop $FerroHwRadioLemonade

  ${NSD_CreateRadioButton} 8u 102u 95% 12u "Cloud-Only — Gemini / OpenAI API (0% local GPU/NPU footprint)"
  Pop $FerroHwRadioCloud

  ${If} $FerroAiFramework == "OPENVINO_INTEL"
    ${NSD_Check} $FerroHwRadioOpenVino
  ${ElseIf} $FerroAiFramework == "CUDA_NVIDIA"
    ${NSD_Check} $FerroHwRadioCuda
  ${ElseIf} $FerroAiFramework == "LEMONADE_AMD"
    ${NSD_Check} $FerroHwRadioLemonade
  ${Else}
    ${NSD_Check} $FerroHwRadioCloud
  ${EndIf}

  ${NSD_CreateLabel} 0 120u 100% 16u "Ethical Installer Guarantee: AI models are downloaded only on-demand from inside FerroDesk."
  Pop $0

  nsDialogs::Show
FunctionEnd

Function FerroPageHardwareAiLeave
  ${NSD_GetState} $FerroHwRadioOpenVino $0
  ${If} $0 == ${BST_CHECKED}
    StrCpy $FerroAiFramework "OPENVINO_INTEL"
  ${Else}
    ${NSD_GetState} $FerroHwRadioCuda $0
    ${If} $0 == ${BST_CHECKED}
      StrCpy $FerroAiFramework "CUDA_NVIDIA"
    ${Else}
      ${NSD_GetState} $FerroHwRadioLemonade $0
      ${If} $0 == ${BST_CHECKED}
        StrCpy $FerroAiFramework "LEMONADE_AMD"
      ${Else}
        StrCpy $FerroAiFramework "CLOUD_ONLY"
      ${EndIf}
    ${EndIf}
  ${EndIf}

  ; Finalize workspace directories, missing templates, narrow ACLs, and workspace.json
  Call FerroFinalizeWorkspace
FunctionEnd

; ----------------------------------------------------------------------------
; NSIS_HOOK_PREFINISHPAGE: Insert our 2 custom setup pages AFTER Welcome,
; License, Install Dir ($INSTDIR), and InstFiles — right before Finish.
; ----------------------------------------------------------------------------
!macro NSIS_HOOK_PREFINISHPAGE
  Page custom FerroPageWorkspaceCreate FerroPageWorkspaceLeave
  Page custom FerroPageHardwareAiCreate FerroPageHardwareAiLeave
!macroend

; ----------------------------------------------------------------------------
; NSIS_HOOK_POSTINSTALL: Register dedicated two-mode Uninstall.exe, and
; finalize workspace automatically for silent/passive/update installs.
; ----------------------------------------------------------------------------
!macro NSIS_HOOK_POSTINSTALL
  ; 1. Install and register dedicated two-mode Uninstall.exe when built
  !if /FileExists "${TAURIDIR}\installer\uninstaller\Uninstall.exe"
    SetOutPath "$INSTDIR"
    File "/oname=Uninstall.exe" "${TAURIDIR}\installer\uninstaller\Uninstall.exe"
    WriteRegStr HKLM "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\Uninstall.exe$\""
    WriteRegStr HKLM "${UNINSTKEY}" "QuietUninstallString" "$\"$INSTDIR\Uninstall.exe$\" /S"
  !endif

  ; 2. In silent, passive, or auto-update installs, custom pages are skipped,
  ;    so preserve any existing workspace.json or default to $INSTDIR\Workspace now.
  Call FerroCheckUnattended
  ${If} $FerroUnattended == "1"
    Call FerroLoadExistingWorkspaceDefault
    Call FerroFinalizeWorkspace
  ${EndIf}
!macroend
