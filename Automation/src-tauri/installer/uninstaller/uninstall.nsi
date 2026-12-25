; ============================================================================
; FerroDesk v0.1.0 — Dedicated Two-Mode Uninstaller (Uninstall.exe)
; Publisher: ADMNZ (Windows installer metadata only)
; Build via `build_uninstaller.ps1` (requires NSIS `makensis.exe`).
;
; Self-Deletion Safety:
;   When launched from `$AppFolder\Uninstall.exe`, Stage 1 copies itself to
;   `$TEMP\FerroDesk_Uninstaller_Tmp.exe`, relaunches with `/UNINST_STAGE2
;   /APPDIR="$EXEDIR"`, and exits immediately so Windows releases the file lock
;   on `$AppFolder\Uninstall.exe`. Stage 2 cleanly removes `$AppFolder\Uninstall.exe`
;   (and `$AppFolder` when empty / wiped) and schedules post-exit temp cleanup.
;
; Modes:
;   Mode 1 (Default / Safe): Delete App Only (Keep Database & Setup)
;     - Removes app binaries, bundled resources, shortcuts, and Uninstall registry entry
;     - Preserves Database\, company setup/logo, Templete\, generated filings,
;       and workspace.json so reinstalling resumes with zero data loss
;   Mode 2 (Destructive): Wipe All (Factory Reset)
;     - Prominent "PLEASE BACK UP FIRST" warning
;     - 1-click "Create ZIP Backup to Desktop" button
;       (`FerroDesk_Backup_YYYYMMDD_HHMMSS.zip` via PowerShell Compress-Archive)
;     - Mandatory confirmation checkbox that keeps Wipe All disabled until checked
;     - Cleanly removes app files, workspace data, %PROGRAMDATA%\FerroDesk,
;       %LOCALAPPDATA%\FerroDesk, shortcuts, and registry keys
; ============================================================================

Unicode true
Name "FerroDesk Uninstaller"
OutFile "Uninstall.exe"
RequestExecutionLevel admin
ManifestDPIAware true
InstallButtonText "&Uninstall"

!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "LogicLib.nsh"
!include "WordFunc.nsh"
!include "FileFunc.nsh"

!define PRODUCT_NAME "FerroDesk"
!define UNINST_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"

!define MUI_ABORTWARNING
!define MUI_ICON "..\..\icons\icon.ico"
!define MUI_INSTFILESPAGE_FINISHHEADER_TEXT "Uninstallation Complete"
!define MUI_INSTFILESPAGE_FINISHHEADER_SUBTEXT "FerroDesk has been removed according to your chosen mode."
!define MUI_FINISHPAGE_TITLE "FerroDesk Uninstalled"
!define MUI_FINISHPAGE_TEXT "Uninstallation completed successfully. Click Finish to close this wizard."

Var AppFolder
Var WorkspaceFolder
Var UninstallMode ; 1 = Delete App Only (Safe), 2 = Wipe All (Factory Reset)
Var RunningFromTemp

Var Dialog
Var RadioSafe
Var RadioWipe
Var WarningLabel
Var BtnBackup
Var BackupStatusLabel
Var ConfirmCheckbox
Var NextButton

Page custom UninstChoiceCreate UninstChoiceLeave
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_LANGUAGE "English"

; ----------------------------------------------------------------------------
; Stage 1 -> Stage 2 temp relaunch (avoids Windows file lock on Uninstall.exe),
; then locate installed App Folder & Workspace Folder from Registry + workspace.json
; ----------------------------------------------------------------------------
Function .onInit
  StrCpy $UninstallMode 1
  StrCpy $RunningFromTemp 0

  ; Check whether already running as Stage 2 temp copy
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UNINST_STAGE2" $R1
  ${If} ${Errors}
    ; Stage 1: copy ourselves to $TEMP and relaunch so $AppFolder\Uninstall.exe is unlocked
    StrCpy $R2 "$TEMP\FerroDesk_Uninstaller_Tmp.exe"
    CopyFiles /SILENT "$EXEPATH" "$R2"
    ${If} ${FileExists} "$R2"
      ${If} ${Silent}
        Exec '"$R2" /S /UNINST_STAGE2 /APPDIR="$EXEDIR"'
      ${Else}
        Exec '"$R2" /UNINST_STAGE2 /APPDIR="$EXEDIR"'
      ${EndIf}
      Quit
    ${EndIf}
  ${Else}
    StrCpy $RunningFromTemp 1
    ; Give Stage 1 process a moment to exit and release its file handle
    Sleep 500
    ClearErrors
    ${GetOptions} $R0 "/APPDIR=" $AppFolder
  ${EndIf}

  ; 1. Resolve App Folder from /APPDIR= or HKLM Uninstall registry or current EXE directory
  ${If} $AppFolder == ""
    SetRegView 64
    ReadRegStr $AppFolder HKLM "${UNINST_REG_KEY}" "InstallLocation"
    ${If} $AppFolder == ""
      SetRegView 32
      ReadRegStr $AppFolder HKLM "${UNINST_REG_KEY}" "InstallLocation"
      SetRegView 64
    ${EndIf}
  ${EndIf}
  ; Strip surrounding quotes if present
  ${WordReplace} "$AppFolder" '"' "" "+" $AppFolder
  ${If} $AppFolder == ""
    StrCpy $AppFolder "$EXEDIR"
  ${EndIf}

  ; 2. Resolve Workspace Folder from %PROGRAMDATA%\FerroDesk\workspace.json
  ;    (fallback: %LOCALAPPDATA%\FerroDesk\workspace.json, then $AppFolder\Workspace)
  InitPluginsDir
  FileOpen $R0 "$PLUGINSDIR\read_ws.ps1" w
  FileWrite $R0 `$$ErrorActionPreference='SilentlyContinue'$\r$\n`
  FileWrite $R0 `$$paths=@((Join-Path $$env:PROGRAMDATA 'FerroDesk\workspace.json'),(Join-Path $$env:LOCALAPPDATA 'FerroDesk\workspace.json'),(Join-Path $$env:PROGRAMDATA 'ADMNZ_SSM\workspace.json'))$\r$\n`
  FileWrite $R0 `$$ws=''$\r$\n`
  FileWrite $R0 `foreach($$p in $$paths){if(Test-Path $$p){$$j=Get-Content $$p -Raw|ConvertFrom-Json;if($$j.workspace_root){$$ws=$$j.workspace_root;break}}}$\r$\n`
  FileWrite $R0 `if($$ws){Set-Content -Path '$PLUGINSDIR\ws_dir.txt' -Value $$ws -Encoding ASCII}$\r$\n`
  FileClose $R0

  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File "$PLUGINSDIR\read_ws.ps1"'
  Pop $0

  ${If} ${FileExists} "$PLUGINSDIR\ws_dir.txt"
    FileOpen $R1 "$PLUGINSDIR\ws_dir.txt" r
    FileRead $R1 $WorkspaceFolder
    FileClose $R1
    ${WordReplace} "$WorkspaceFolder" "$\r" "" "+" $WorkspaceFolder
    ${WordReplace} "$WorkspaceFolder" "$\n" "" "+" $WorkspaceFolder
  ${EndIf}

  ${If} $WorkspaceFolder == ""
    StrCpy $WorkspaceFolder "$AppFolder\Workspace"
  ${EndIf}
FunctionEnd

; ----------------------------------------------------------------------------
; Custom Two-Mode Uninstall Choice Page
; ----------------------------------------------------------------------------
Function UninstChoiceCreate
  !insertmacro MUI_HEADER_TEXT "Uninstall ${PRODUCT_NAME}" "Choose whether to keep your business database & setup or perform a full factory reset."

  nsDialogs::Create 1018
  Pop $Dialog
  ${If} $Dialog == error
    Abort
  ${EndIf}

  GetDlgItem $NextButton $HWNDPARENT 1

  ${NSD_CreateLabel} 0 0 100% 10u "App Directory: $AppFolder"
  Pop $0

  ${NSD_CreateLabel} 0 12u 100% 10u "Data & Templates Directory: $WorkspaceFolder"
  Pop $0

  ${NSD_CreateRadioButton} 0 28u 100% 12u "Delete App Only (Keep Database & Setup)  [Default — Safe]"
  Pop $RadioSafe
  ${NSD_Check} $RadioSafe
  ${NSD_OnClick} $RadioSafe UpdateModeUiState

  ${NSD_CreateLabel} 14u 41u 95% 18u "Deletes binaries, shortcuts, and Uninstall registry entry while leaving your SQLite database, company setup/logo, templates, generated filings, and workspace.json intact."
  Pop $0

  ${NSD_CreateRadioButton} 0 62u 100% 12u "Wipe All (Factory Reset — Permanently Delete App + Database + Templates)"
  Pop $RadioWipe
  ${NSD_OnClick} $RadioWipe UpdateModeUiState

  ${NSD_CreateLabel} 14u 75u 95% 18u "PLEASE BACK UP FIRST: Wipe All permanently deletes your Database, Company Setup, Templates, and Generated Filings! This cannot be undone."
  Pop $WarningLabel
  SetCtlColors $WarningLabel 0xB91C1C transparent

  ${NSD_CreateButton} 14u 95u 175u 16u "Create ZIP Backup to Desktop"
  Pop $BtnBackup
  ${NSD_OnClick} $BtnBackup RunDesktopZipBackup

  ${NSD_CreateLabel} 195u 97u 105u 14u ""
  Pop $BackupStatusLabel

  ${NSD_CreateCheckbox} 14u 116u 95% 14u "I have backed up my data and confirm permanent Wipe All (Factory Reset)."
  Pop $ConfirmCheckbox
  ${NSD_OnClick} $ConfirmCheckbox UpdateModeUiState

  Call UpdateModeUiState
  nsDialogs::Show
FunctionEnd

Function UpdateModeUiState
  ${NSD_GetState} $RadioWipe $0
  ${If} $0 == ${BST_CHECKED}
    StrCpy $UninstallMode 2
    EnableWindow $BtnBackup 1
    EnableWindow $ConfirmCheckbox 1
    ${NSD_GetState} $ConfirmCheckbox $1
    ${If} $1 == ${BST_CHECKED}
      EnableWindow $NextButton 1
    ${Else}
      EnableWindow $NextButton 0
    ${EndIf}
  ${Else}
    StrCpy $UninstallMode 1
    EnableWindow $BtnBackup 1
    EnableWindow $ConfirmCheckbox 0
    ${NSD_Uncheck} $ConfirmCheckbox
    EnableWindow $NextButton 1
  ${EndIf}
FunctionEnd

; ----------------------------------------------------------------------------
; 1-Click Desktop ZIP Backup (FerroDesk_Backup_YYYYMMDD_HHMMSS.zip)
; ----------------------------------------------------------------------------
Function RunDesktopZipBackup
  ${NSD_SetText} $BackupStatusLabel "Creating backup..."
  EnableWindow $BtnBackup 0

  InitPluginsDir
  FileOpen $R0 "$PLUGINSDIR\make_backup.ps1" w
  FileWrite $R0 `param([string]$$WsDir)$\r$\n`
  FileWrite $R0 `$$ErrorActionPreference='Stop'$\r$\n`
  FileWrite $R0 `$$desktop=[Environment]::GetFolderPath('Desktop')$\r$\n`
  FileWrite $R0 `$$ts=Get-Date -Format 'yyyyMMdd_HHMMss'$\r$\n`
  FileWrite $R0 `$$zipPath=Join-Path $$desktop "FerroDesk_Backup_$$ts.zip"$\r$\n`
  FileWrite $R0 `$$targets=@('Database','Templete','Quatation','Quotations','Invoice','Local Order','Service Order')|ForEach-Object{Join-Path $$WsDir $$_}|Where-Object{Test-Path $$_}$\r$\n`
  FileWrite $R0 `if($$targets.Count -eq 0){throw 'No workspace data folders found to back up.'}$\r$\n`
  FileWrite $R0 `Compress-Archive -Path $$targets -DestinationPath $$zipPath -Force$\r$\n`
  FileWrite $R0 `Set-Content -Path '$PLUGINSDIR\backup_out.txt' -Value $$zipPath -Encoding ASCII$\r$\n`
  FileClose $R0

  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File "$PLUGINSDIR\make_backup.ps1" -WsDir "$WorkspaceFolder"'
  Pop $0

  EnableWindow $BtnBackup 1

  ${If} $0 == 0
    ${If} ${FileExists} "$PLUGINSDIR\backup_out.txt"
      FileOpen $R1 "$PLUGINSDIR\backup_out.txt" r
      FileRead $R1 $R2
      FileClose $R1
      ${WordReplace} "$R2" "$\r" "" "+" $R2
      ${WordReplace} "$R2" "$\n" "" "+" $R2
    ${EndIf}
    ${NSD_SetText} $BackupStatusLabel "Backup saved!"
    MessageBox MB_OK|MB_ICONINFORMATION "ZIP backup created successfully:$\r$\n$R2"
  ${Else}
    ${NSD_SetText} $BackupStatusLabel "Backup failed."
    MessageBox MB_OK|MB_ICONEXCLAMATION "Could not create ZIP backup from:$\r$\n$WorkspaceFolder$\r$\nPlease copy your Database and Templete folders manually before wiping."
  ${EndIf}
FunctionEnd

Function UninstChoiceLeave
  ${If} $UninstallMode == 2
    ${NSD_GetState} $ConfirmCheckbox $0
    ${If} $0 != ${BST_CHECKED}
      MessageBox MB_OK|MB_ICONEXCLAMATION "Please check the confirmation box before proceeding with Wipe All."
      Abort
    ${EndIf}
  ${EndIf}
FunctionEnd

; ----------------------------------------------------------------------------
; Standalone Uninstaller Execution Section
; Silent mode (/S) always uses Mode 1 (Delete App Only / Safe) and never
; silently wipes user business data.
; ----------------------------------------------------------------------------
Section "PerformUninstall"
  ; Ensure app process is closed cleanly before deleting binaries
  nsExec::ExecToLog 'taskkill /F /IM ferrodesk.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM admnz_ssm_automation.exe'
  Pop $0

  ; Remove shortcuts (All Users & Current User)
  SetShellVarContext all
  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}.lnk"
  RMDir /r "$SMPROGRAMS\${PRODUCT_NAME}"

  SetShellVarContext current
  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}.lnk"
  RMDir /r "$SMPROGRAMS\${PRODUCT_NAME}"

  ; Remove HKLM Uninstall registry entries (64-bit and 32-bit views)
  SetRegView 64
  DeleteRegKey HKLM "${UNINST_REG_KEY}"
  SetRegView 32
  DeleteRegKey HKLM "${UNINST_REG_KEY}"
  SetRegView 64

  ; Remove app binaries & bundled static resources ONLY (NEVER recursively delete $AppFolder\Workspace in Mode 1!)
  ; Because Stage 2 runs from $TEMP, $AppFolder\Uninstall.exe is unlocked; /REBOOTOK acts as fallback.
  Delete /REBOOTOK "$AppFolder\ferrodesk.exe"
  Delete /REBOOTOK "$AppFolder\admnz_ssm_automation.exe"
  Delete /REBOOTOK "$AppFolder\WebView2Loader.dll"
  Delete /REBOOTOK "$AppFolder\uninstall.exe"
  Delete /REBOOTOK "$AppFolder\Uninstall.exe"
  RMDir /r "$AppFolder\templates"
  RMDir /r "$AppFolder\installer"
  RMDir /r "$AppFolder\resources"

  ${If} $UninstallMode == 2
    ; Mode 2: Destructive Factory Reset (only after explicit confirmation checkbox)
    DetailPrint "Wipe All selected: removing Workspace folder and FerroDesk pointer files..."
    ${If} $WorkspaceFolder != ""
      RMDir /r /REBOOTOK "$WorkspaceFolder"
    ${EndIf}
    RMDir /r /REBOOTOK "$AppFolder"

    SetShellVarContext all
    RMDir /r "$APPDATA\FerroDesk"

    SetShellVarContext current
    RMDir /r "$LOCALAPPDATA\FerroDesk"
  ${Else}
    ; Mode 1 (Safe Default): Remove $AppFolder ONLY if empty (preserves $AppFolder\Workspace!)
    DetailPrint "Safe Uninstall: preserving Workspace ($WorkspaceFolder) and workspace.json."
    RMDir /REBOOTOK "$AppFolder"
  ${EndIf}

  ; Ensure Stage 2 temp executable is also scheduled for cleanup in silent (/S) mode
  ${If} $RunningFromTemp == 1
    Delete /REBOOTOK "$EXEPATH"
  ${EndIf}
SectionEnd

; Schedule hidden post-exit cleanup of the Stage 2 temporary executable in $TEMP
Function .onGUIEnd
  ${If} $RunningFromTemp == 1
    Delete /REBOOTOK "$EXEPATH"
    ExecShell "" "cmd.exe" '/C ping 127.0.0.1 -n 3 >NUL & del /F /Q "$EXEPATH"' SW_HIDE
  ${EndIf}
FunctionEnd
