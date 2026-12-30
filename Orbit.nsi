Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "Sections.nsh"
!include "x64.nsh"

!define PRODUCT_VERSION "0.1.0"
!define INSTALL_PATH "$LOCALAPPDATA\Programs\OrbitTV"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\OrbitTV"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define RUN_COMMAND '"$INSTDIR\Orbit.exe" --autostart'

Name "Orbit"
OutFile "Orbit-Setup-x64.exe"
InstallDir "${INSTALL_PATH}"
BrandingText "Orbit  ${PRODUCT_VERSION}  •  x64"
ShowInstDetails nevershow
ShowUninstDetails nevershow

!define MUI_ICON "assets\orbit.ico"
!define MUI_UNICON "assets\orbit.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Добро пожаловать в Orbit"
!define MUI_WELCOMEPAGE_TEXT "Orbit объединяет игры, фильмы и музыку в меню для телевизора.$\r$\n$\r$\nПрограмма установится только для вашей учётной записи Windows. Права администратора не нужны.$\r$\n$\r$\nНа следующем шаге вы сможете настроить автозапуск и ярлык на рабочем столе."
!insertmacro MUI_PAGE_WELCOME
!define MUI_COMPONENTSPAGE_TEXT_TOP "Выберите, как запускать Orbit. Затем нажмите «Установить»."
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Orbit готов к запуску"
!define MUI_FINISHPAGE_TEXT "Теперь Orbit можно открыть из меню «Пуск»."
!define MUI_FINISHPAGE_RUN "$INSTDIR\Orbit.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Запустить Orbit"
!insertmacro MUI_PAGE_FINISH

!define MUI_UNCONFIRMPAGE_TEXT_TOP "Orbit будет удалён из вашей учётной записи. Игры, медиафайлы и настройки сохранятся."
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Orbit удалён"
!define MUI_FINISHPAGE_TEXT "Ваши игры, медиафайлы и настройки сохранены."
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "Russian"

VIProductVersion "0.1.0.0"
VIFileVersion "0.1.0.0"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "ProductName" "Orbit"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "CompanyName" "Orbit"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "LegalCopyright" "© Orbit"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "FileDescription" "Установка Orbit для Windows x64"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "ProductVersion" "${PRODUCT_VERSION}"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "FileVersion" "0.1.0.0"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "OriginalFilename" "Orbit-Setup-x64.exe"

; Recheck after the wizard pages in case Orbit was opened in the meantime.
!macro RequireOrbitClosed
  check_window:
    FindWindow $0 "OrbitTvMainWindow"
    StrCmp $0 0 window_closed
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Закройте Orbit и нажмите «Повторить»." /SD IDCANCEL IDRETRY check_window
    SetErrorLevel 1
    Abort
  window_closed:
!macroend

!macro ClearOwnStartup
  ReadRegStr $0 HKCU "${RUN_KEY}" "OrbitTV"
  StrCmp $0 '${RUN_COMMAND}' 0 +2
    DeleteRegValue HKCU "${RUN_KEY}" "OrbitTV"
!macroend

Section "Orbit и ярлык в меню «Пуск»" SEC_MAIN
  SectionIn RO
  !insertmacro RequireOrbitClosed
  SetOutPath "$INSTDIR"
  File "target\release\Orbit.exe"
  File "assets\orbit.ico"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Orbit.lnk" "$INSTDIR\Orbit.exe" "" "$INSTDIR\orbit.ico"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Orbit"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Orbit"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\orbit.ico"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Запускать Orbit при входе в Windows" SEC_AUTO
  WriteRegStr HKCU "${RUN_KEY}" "OrbitTV" '${RUN_COMMAND}'
SectionEnd

Section "Создать ярлык на рабочем столе" SEC_DESKTOP
  CreateShortcut "$DESKTOP\Orbit.lnk" "$INSTDIR\Orbit.exe" "" "$INSTDIR\orbit.ico"
SectionEnd

Section -Finalize
  ; An update may switch off one or both previously selected options.
  ${IfNot} ${SectionIsSelected} ${SEC_AUTO}
    !insertmacro ClearOwnStartup
  ${EndIf}
  ${IfNot} ${SectionIsSelected} ${SEC_DESKTOP}
    Delete "$DESKTOP\Orbit.lnk"
  ${EndIf}
  SectionGetSize ${SEC_MAIN} $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_MAIN} "Установить Orbit и добавить его в меню «Пуск»."
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_AUTO} "Открывать Orbit автоматически после входа в вашу учётную запись."
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_DESKTOP} "Добавить ярлык Orbit на ваш рабочий стол."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP|MB_OK "Для Orbit требуется 64-разрядная версия Windows." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  SetShellVarContext current
  SetRegView 64
  StrCpy $INSTDIR "${INSTALL_PATH}"
  !insertmacro RequireOrbitClosed
  ; Fresh installs select both options. Updates remember the user's choices.
  IfFileExists "$INSTDIR\Orbit.exe" 0 init_done
  ReadRegStr $0 HKCU "${RUN_KEY}" "OrbitTV"
  ${If} $0 != '${RUN_COMMAND}'
    !insertmacro UnselectSection ${SEC_AUTO}
  ${EndIf}
  ${IfNot} ${FileExists} "$DESKTOP\Orbit.lnk"
    !insertmacro UnselectSection ${SEC_DESKTOP}
  ${EndIf}
  init_done:
FunctionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64
  StrCpy $INSTDIR "${INSTALL_PATH}"
  !insertmacro RequireOrbitClosed
FunctionEnd

Section "Uninstall"
  !insertmacro RequireOrbitClosed
  !insertmacro ClearOwnStartup
  Delete "$SMPROGRAMS\Orbit.lnk"
  Delete "$DESKTOP\Orbit.lnk"
  Delete "$INSTDIR\Orbit.exe"
  Delete "$INSTDIR\orbit.ico"
  Delete "$INSTDIR\Uninstall.exe"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  ; No recursive removal. Leave the directory alone if it contains other files.
  RMDir "$INSTDIR"
SectionEnd
