; What OpenDictate's installer does besides what Tauri's does. (See tauri.windows.conf.json.)
;
; Before Tauri replaces opendictate.exe it asks Windows who uses that file, and gives up when one of
; them can't be ended: a virus scanner that has just read it, or the service that translates programs
; for ARM chips. An update then stops halfway and leaves OpenDictate closed.
; (https://github.com/tauri-apps/tauri/issues/16809) They let the file be renamed, though, and nobody
; uses one that isn't there.

; What NSIS says of itself is about closing every program and starting the computer again. Neither is needed.
!define MUI_WELCOMEPAGE_TITLE "Welcome to OpenDictate"
!define MUI_WELCOMEPAGE_TEXT "Dictate into any app, and get the record of your meetings.$\r$\n$\r$\nIt takes a moment, and is only for you: nobody else on this computer is affected.$\r$\n$\r$\nClick Next to go on."
!define MUI_FINISHPAGE_TITLE "OpenDictate is installed"
!define MUI_FINISHPAGE_TEXT "It lives next to the clock, and keeps itself up to date.$\r$\n$\r$\nClick Finish to open it."
; A list of the files that were copied is nothing to stop at.
!macro NSIS_HOOK_PREFINISHPAGE
  !undef MUI_FINISHPAGE_NOAUTOCLOSE
!macroend

; An update is begun by OpenDictate, which ends right after that, and with it the helper that runs
; models. Waits for them, but not forever.
!macro OD_WAIT_FOR name
  StrCpy $R9 0
  ${Do}
    nsis_tauri_utils::FindProcessCurrentUser "${name}"
    Pop $R8
    ${If} $R8 <> 0
      ${ExitDo}
    ${EndIf}
    ${If} $R9 >= 40
      nsis_tauri_utils::KillProcessCurrentUser "${name}"
      Pop $R8
      Sleep 500
      ${ExitDo}
    ${EndIf}
    Sleep 250
    IntOp $R9 $R9 + 1
  ${Loop}
!macroend

!macro OD_OUT_OF_THE_WAY
  nsis_tauri_utils::FindProcessCurrentUser "opendictate.exe"
  Pop $R8
  ; While it runs, Tauri asks the user to close it.
  ${If} $R8 <> 0
    Delete "$INSTDIR\opendictate.old"
    Rename "$INSTDIR\opendictate.exe" "$INSTDIR\opendictate.old"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ${If} $UpdateMode = 1
    !insertmacro OD_WAIT_FOR "opendictate.exe"
    !insertmacro OD_WAIT_FOR "opendictate-engine.exe"
  ${EndIf}
  !insertmacro OD_OUT_OF_THE_WAY
!macroend

; Somebody may have gone on without a file that couldn't be written.
!macro NSIS_HOOK_POSTINSTALL
  ${If} ${FileExists} "$INSTDIR\opendictate.exe"
    Delete "$INSTDIR\opendictate.old"
  ${Else}
    Rename "$INSTDIR\opendictate.old" "$INSTDIR\opendictate.exe"
  ${EndIf}
  ; Windows keeps icons in memory, and would go on showing the one of the version before. (SHCNE_ASSOCCHANGED, SHCNF_FLUSH)
  System::Call "shell32::SHChangeNotify(i,i,i,i) (0x08000000, 0x1000, 0, 0)"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro OD_OUT_OF_THE_WAY
  Delete "$INSTDIR\opendictate.old"
!macroend

; Rather the old version than none at all.
Function .onInstFailed
  ${If} ${FileExists} "$INSTDIR\opendictate.old"
    Delete "$INSTDIR\opendictate.exe"
    Rename "$INSTDIR\opendictate.old" "$INSTDIR\opendictate.exe"
  ${EndIf}
FunctionEnd
