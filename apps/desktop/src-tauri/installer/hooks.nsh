; Included by Tauri's installer script before its pages. Changes two macros of
; NSIS's "Modern UI 2" (zlib/libpng license), nothing of the installation.

; No language question: an update passes the language of the app
; (/LANGUAGE=1055 or 1033, app_update.rs); otherwise the language of the last
; installation, then the one of Windows, then English (the first in
; tauri.conf.json).
!macroundef MUI_LANGDLL_DISPLAY
!macro MUI_LANGDLL_DISPLAY
  !insertmacro MUI_LANGDLL_VARIABLES
  ReadRegStr $mui.LangDLL.RegistryLanguage "${MUI_LANGDLL_REGISTRY_ROOT}" "${MUI_LANGDLL_REGISTRY_KEY}" "${MUI_LANGDLL_REGISTRY_VALUENAME}"
  ${If} $mui.LangDLL.RegistryLanguage != ""
    StrCpy $LANGUAGE $mui.LangDLL.RegistryLanguage
  ${EndIf}
  ${GetOptions} $CMDLINE "/LANGUAGE=" $0
  ${If} $0 == "1055"
  ${OrIf} $0 == "1033"
    StrCpy $LANGUAGE $0
  ${EndIf}
!macroend

; During an update (/P) only the progress is shown: its buttons do nothing
; there, so they are hidden.
!macroundef MUI_PAGE_INSTFILES
!macro MUI_PAGE_INSTFILES
  !define MUI_PAGE_CUSTOMFUNCTION_SHOW GTAForgeProgressOnly
  !insertmacro MUI_PAGE_INIT
  !insertmacro MUI_PAGEDECLARATION_INSTFILES
  Function GTAForgeProgressOnly
    ${If} $PassiveMode = 1
      GetDlgItem $0 $HWNDPARENT 1 ; Next
      ShowWindow $0 ${SW_HIDE}
      GetDlgItem $0 $HWNDPARENT 2 ; Cancel
      ShowWindow $0 ${SW_HIDE}
      GetDlgItem $0 $HWNDPARENT 3 ; Back
      ShowWindow $0 ${SW_HIDE}
      ShowWindow $mui.InstFilesPage.ShowLogButton ${SW_HIDE}
    ${EndIf}
  FunctionEnd
!macroend
