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

; Deletes the scheduled tasks of "Run as administrator", also EcoPaste's, which Plico never runs
; (names: `admin/windows.rs` ADMIN_TASK_NAMES). When the plain delete leaves one
; (a task an elevated Plico made, and this installer is not elevated), asks for elevation once
; (UAC) and deletes them from an elevated cmd; a silent run cannot ask and leaves them. Full
; paths: the elevated cmd would look for schtasks in the current folder first. /d skips the
; user's AutoRun commands, which would otherwise run elevated too. The outer quotes are the pair
; cmd /c strips when the line holds more than two.
!macro PLICO_DELETE_ADMIN_TASKS
  StrCpy $1 0
  !insertmacro PLICO_DELETE_TASK "PlicoAdminLaunch"
  !insertmacro PLICO_DELETE_TASK "PlicoAdminLogin"
  !insertmacro PLICO_DELETE_TASK "PlicoAdmin"
  !insertmacro PLICO_DELETE_TASK "EcoPasteAdmin"

  ${If} $1 = 1
  ${AndIfNot} ${Silent}
    ExecShellWait "runas" "$SYSDIR\cmd.exe" '/d /c ""$SYSDIR\schtasks.exe" /Delete /TN PlicoAdminLaunch /F & "$SYSDIR\schtasks.exe" /Delete /TN PlicoAdminLogin /F & "$SYSDIR\schtasks.exe" /Delete /TN PlicoAdmin /F & "$SYSDIR\schtasks.exe" /Delete /TN EcoPasteAdmin /F"' SW_HIDE
  ${EndIf}
!macroend

; Deletes the firewall rule of LAN sharing (name: `lan/firewall/rules.rs` RULE_NAME), only for the
; executable of this install: another Plico on this computer keeps its own. Only an administrator
; can delete it, so an uninstaller that is not elevated asks once (UAC), and only when a rule with
; that name is there (netsh cannot look for one by program). A silent run cannot ask and leaves it,
; and so does a declined prompt: the rule then names a program that is gone.
!macro PLICO_DELETE_FIREWALL_RULE
  nsExec::Exec '"$SYSDIR\netsh.exe" advfirewall firewall delete rule name="Plico LAN sharing" program="$INSTDIR\${MAINBINARYNAME}.exe"'
  Pop $0
  nsExec::Exec '"$SYSDIR\netsh.exe" advfirewall firewall show rule name="Plico LAN sharing"'
  Pop $1
  ; String compare: nsExec returns "error" when netsh cannot run. $0 is "0" when the rule of this
  ; install was deleted and the one left belongs to another Plico.
  ${If} $1 == "0"
  ${AndIf} $0 != "0"
  ${AndIfNot} ${Silent}
    ExecShellWait "runas" "$SYSDIR\netsh.exe" 'advfirewall firewall delete rule name="Plico LAN sharing" program="$INSTDIR\${MAINBINARYNAME}.exe"' SW_HIDE
  ${EndIf}
!macroend

; After installing for the current user only, delete the tasks of "Run as administrator" an
; earlier version left: Plico is then in a folder the user's programs can change, and any of them
; could replace it and run a task to get administrator rights without a prompt. Plico does not
; keep them for an executable the user can change (`admin/exe_trust.rs`), and cannot delete them
; without an elevated start, which may never come. Also on an in-app update (passive); with no
; task there is nothing to do and no prompt. A per-machine install keeps them: its folder is
; protected.
!macro NSIS_HOOK_POSTINSTALL
  ${If} $MultiUser.InstallMode == "CurrentUser"
    !insertmacro PLICO_DELETE_ADMIN_TASKS
  ${EndIf}
!macroend

; On uninstall, remove what Plico itself registered outside its install folder: the firewall rule
; of LAN sharing, the scheduled tasks of "Run as administrator", the launch-at-login approval
; value (the template already deletes the `Run` value) and the `plico://` link of the update
; notification. Names must match `src-tauri/src/admin/task_xml.rs` (TASK_NAME, LOGIN_TASK_NAME) and `admin/windows.rs`
; (PREVIOUS_TASK_NAME, LEGACY_TASK_NAME), and the app name the autostart module registers
; (`productName`).
;
; The tasks run Plico's executable with the highest privileges, and Plico only keeps them when
; that executable is in a folder only administrators can change (`admin/exe_trust.rs`). Left
; behind, they would start whatever is later placed at that path without a prompt: see
; PLICO_DELETE_ADMIN_TASKS.
;
; The in-app updater installs without running the uninstaller, and an uninstaller started with
; /UPDATE removes nothing here. A manual install over Plico runs it when the user picks "uninstall
; first": Plico registers launch at login again at its next launch (from the settings) and the tasks
; at the next elevated launch, after one UAC prompt. LAN sharing does not listen until the user
; allows the firewall rule again in Preferences.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    !insertmacro PLICO_DELETE_FIREWALL_RULE
    !insertmacro PLICO_DELETE_ADMIN_TASKS

    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "Plico"
    ; The plico:// link the update notification opens (`update_notice/toast.rs`).
    DeleteRegKey HKCU "Software\Classes\plico"
  ${EndIf}
!macroend
