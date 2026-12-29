; Installer of Cliparium, for the current user only (no administrator rights).
; Build it with installer\build.ps1.

Unicode true
!include MUI2.nsh
!include LogicLib.nsh

!ifndef VERSION
  !error "Use installer\build.ps1"
!endif
; Tests give another name, so they never touch an installed copy.
!ifndef PRODUCT
  !define PRODUCT "Cliparium"
!endif
; Name and window of the versions before 0.5.0.
!ifndef OLD
  !define OLD "Cajones"
!endif
!ifndef PANEL
  !define PANEL "ClipariumPanel"
  !define OLD_PANEL "CajonesPanel"
!endif
!define AUTHOR "Cris9870"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define OLD_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${OLD}"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT}"
!define DATA "$LOCALAPPDATA\com.cajones.app"
; MSG_QUIT in src\ui\main_window.rs: WM_APP + 4.
!define MSG_QUIT 0x8004

Name "${PRODUCT}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\${PRODUCT}"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true

VIProductVersion "${VERSION}.0"
VIAddVersionKey "CompanyName" "${AUTHOR}"
VIAddVersionKey "ProductName" "${PRODUCT}"
VIAddVersionKey "FileDescription" "${PRODUCT} Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 ${AUTHOR}. MIT License."
VIAddVersionKey "Comments" "https://github.com/Cris9870/cliparium"

!define MUI_ICON "..\icons\icon.ico"
!define MUI_UNICON "..\icons\icon.ico"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "$(RUN)"
!define MUI_FINISHPAGE_RUN_FUNCTION StartApp
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
; NSIS follows the language of Windows. The first one is for any other language.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Spanish"

LangString RUN ${LANG_ENGLISH} "Open ${PRODUCT}"
LangString RUN ${LANG_SPANISH} "Abrir ${PRODUCT}"
LangString NOT_STARTED ${LANG_ENGLISH} "${PRODUCT} is installed, but it didn't start. Windows Security or your antivirus may have blocked it: look at its notifications or its protection history.$\n$\nThe program is here:$\n$INSTDIR\cliparium.exe"
LangString NOT_STARTED ${LANG_SPANISH} "${PRODUCT} está instalado, pero no ha arrancado. Puede que Seguridad de Windows o tu antivirus lo hayan bloqueado: mira sus avisos o su historial de protección.$\n$\nEl programa está aquí:$\n$INSTDIR\cliparium.exe"
LangString STILL_OPEN ${LANG_ENGLISH} "The app is still open. Close it from the tray (Quit) and try again."
LangString STILL_OPEN ${LANG_SPANISH} "La app sigue abierta. Ciérrala desde la bandeja (Salir) y vuelve a intentarlo."
LangString PROGRAM ${LANG_ENGLISH} "Program"
LangString PROGRAM ${LANG_SPANISH} "Programa"
LangString DELETE_HISTORY ${LANG_ENGLISH} "Delete the history too"
LangString DELETE_HISTORY ${LANG_SPANISH} "Borrar también el historial"
LangString DELETE_HISTORY_HELP ${LANG_ENGLISH} "If you leave it unchecked, the history is kept for the next installation."
LangString DELETE_HISTORY_HELP ${LANG_SPANISH} "Si no lo marcas, el historial se conserva para la próxima instalación."
LangString DELETE_HISTORY_CONFIRM ${LANG_ENGLISH} "All the saved history will be deleted. This can't be undone.$\n$\nDelete the history?"
LangString DELETE_HISTORY_CONFIRM ${LANG_SPANISH} "Se borrará todo el historial guardado. No se puede deshacer.$\n$\n¿Borrar el historial?"

; Opens the app and makes sure that it did open: when something blocks a program,
; Windows does not always say so.
Function StartApp
  ClearErrors
  Exec '"$INSTDIR\cliparium.exe" --welcome'
  ${IfNot} ${Errors}
    ${For} $1 1 40
      FindWindow $0 "${PANEL}"
      ${If} $0 = 0
        ; The app itself is saying what went wrong.
        FindWindow $0 "#32770" "Cliparium"
      ${EndIf}
      ${If} $0 <> 0
        Return
      ${EndIf}
      Sleep 250
    ${Next}
  ${EndIf}
  MessageBox MB_OK|MB_ICONEXCLAMATION "$(NOT_STARTED)"
FunctionEnd

; Asks the running app to close, and waits until its file can be replaced.
!macro CloseApp un
Function ${un}CloseApp
  FindWindow $0 "${PANEL}"
  ${If} $0 <> 0
    SendMessage $0 ${MSG_QUIT} 0 0 /TIMEOUT=2000
  ${EndIf}
  Push "$INSTDIR\cliparium.exe"
  Call ${un}WaitFree
FunctionEnd
Function ${un}WaitFree
  Pop $3
  StrCpy $1 0
  ${DoWhile} ${FileExists} "$3"
    ClearErrors
    FileOpen $2 "$3" a
    ${IfNot} ${Errors}
      FileClose $2
      ${ExitDo}
    ${EndIf}
    IntOp $1 $1 + 1
    ${If} $1 > 40
      MessageBox MB_OK|MB_ICONSTOP "$(STILL_OPEN)" /SD IDOK
      Abort
    ${EndIf}
    Sleep 250
  ${Loop}
FunctionEnd
!macroend
!insertmacro CloseApp ""
!insertmacro CloseApp "un."

; Before 0.5.0 the app was called Cajones. The history stays where it is.
Function RemoveOldName
  ReadRegStr $4 HKCU "${OLD_KEY}" "InstallLocation"
  ${If} $4 == ""
    Return
  ${EndIf}
  FindWindow $0 "${OLD_PANEL}"
  ${If} $0 <> 0
    SendMessage $0 ${MSG_QUIT} 0 0 /TIMEOUT=2000
  ${EndIf}
  Push "$4\cajones.exe"
  Call WaitFree
  Delete "$4\cajones.exe"
  Delete "$4\uninstall.exe"
  RMDir "$4"
  Delete "$SMPROGRAMS\${OLD}.lnk"
  DeleteRegKey HKCU "${OLD_KEY}"
  ; The app gives this value its new name the first time it runs.
  ReadRegStr $5 HKCU "${RUN_KEY}" "${OLD}"
  ${If} $5 != ""
    WriteRegStr HKCU "${RUN_KEY}" "${OLD}" '"$INSTDIR\cliparium.exe" --hidden'
  ${EndIf}
FunctionEnd

Section "-Cliparium"
  Call CloseApp
  SetOutPath "$INSTDIR"
  File "/oname=cliparium.exe" "${EXE}"
  Call RemoveOldName
  ; Before 0.6.1 it started with Windows without --hidden.
  ReadRegStr $5 HKCU "${RUN_KEY}" "${PRODUCT}"
  ${If} $5 != ""
    WriteRegStr HKCU "${RUN_KEY}" "${PRODUCT}" '"$INSTDIR\cliparium.exe" --hidden'
  ${EndIf}
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\cliparium.exe"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${AUTHOR}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\cliparium.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://github.com/Cris9870/cliparium"
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0
SectionEnd

Section "un.$(PROGRAM)"
  SectionIn RO
  Call un.CloseApp
  Delete "$INSTDIR\cliparium.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${PRODUCT}.lnk"
  DeleteRegValue HKCU "${RUN_KEY}" "${PRODUCT}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "${PRODUCT}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd

; Not selected: the history stays unless the user asks for the opposite, and a
; silent uninstall never removes it.
Section /o "un.$(DELETE_HISTORY)" SectionHistory
  MessageBox MB_YESNO|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "$(DELETE_HISTORY_CONFIRM)" /SD IDNO IDNO keep
  RMDir /r "${DATA}"
  keep:
SectionEnd

!insertmacro MUI_UNFUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SectionHistory} "$(DELETE_HISTORY_HELP)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END
