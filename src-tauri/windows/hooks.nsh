; Plico hooks for the Tauri NSIS installer (`bundle.windows.nsis.installerHooks`).

; Deletes one scheduled task, then sets $1 to 1 if the task is still there (a task made by an
; elevated Plico cannot be deleted by an uninstaller that is not elevated).
!macro PLICO_DELETE_TASK NAME
  nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /TN "${NAME}" /F'
  Pop $0
  nsExec::Exec '"$SYSDIR\schtasks.exe" /Query /TN "${NAME}"'
  Pop $0
  ; String compare: nsExec returns "error" when schtasks cannot run.
  ${If} $0 == "0"
    StrCpy $1 1
  ${EndIf}
!macroend

; On uninstall, remove what Plico itself registered outside its install folder: the scheduled
; tasks of "Run as administrator", the launch-at-login approval value (the template already
; deletes the `Run` value) and the `plico://` link of the update notification. Names must match
; `src-tauri/src/admin/task_xml.rs` (TASK_NAME, LOGIN_TASK_NAME) and `admin/windows.rs`
; (PREVIOUS_TASK_NAME), and the app name the autostart module registers (`productName`).
;
; The tasks run Plico's executable with the highest privileges, and Plico only keeps them when
; that executable is in a folder only administrators can change (`admin/exe_trust.rs`). Left
; behind, they would start whatever is later placed at that path without a prompt. So when the
; plain delete leaves one, the uninstaller asks for elevation once (UAC) to delete them; a silent
; uninstall cannot ask and leaves them.
;
; The in-app updater installs without running the uninstaller, and an uninstaller started with
; /UPDATE removes nothing here. A manual install over Plico runs it when the user picks "uninstall
; first": Plico registers both again at its next launch (launch at login from the settings, the
; tasks at the next elevated launch, after one UAC prompt).
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    StrCpy $1 0
    !insertmacro PLICO_DELETE_TASK "PlicoAdminLaunch"
    !insertmacro PLICO_DELETE_TASK "PlicoAdminLogin"
    !insertmacro PLICO_DELETE_TASK "PlicoAdmin"

    ${If} $1 = 1
    ${AndIfNot} ${Silent}
      ; Full paths: the elevated cmd would look for schtasks in the current folder first. The
      ; outer quotes are the pair cmd /c strips when the line holds more than two.
      ExecShellWait "runas" "$SYSDIR\cmd.exe" '/c ""$SYSDIR\schtasks.exe" /Delete /TN PlicoAdminLaunch /F & "$SYSDIR\schtasks.exe" /Delete /TN PlicoAdminLogin /F & "$SYSDIR\schtasks.exe" /Delete /TN PlicoAdmin /F"' SW_HIDE
    ${EndIf}

    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "Plico"
    ; The plico:// link the update notification opens (`update_notice/toast.rs`).
    DeleteRegKey HKCU "Software\Classes\plico"
  ${EndIf}
!macroend
