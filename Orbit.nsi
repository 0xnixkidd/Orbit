Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "Sections.nsh"
!include "FileFunc.nsh"
!include "x64.nsh"

!define PRODUCT_VERSION "0.5.0"
!define INSTALL_PATH "$LOCALAPPDATA\Programs\OrbitTV"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\OrbitTV"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define RUN_COMMAND '"$INSTDIR\Orbit.exe" --autostart'
!define WV_KEY "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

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
!define MUI_COMPONENTSPAGE_TEXT_TOP "Для браузера, YouTube и плеера нужен WebView2. Если он отсутствует, установщик предложит загрузить его с сайта Microsoft."
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Orbit готов к запуску"
!define MUI_FINISHPAGE_TEXT "Теперь Orbit можно открыть из меню «Пуск»."
!define MUI_FINISHPAGE_RUN "$INSTDIR\Orbit.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Запустить Orbit"
!insertmacro MUI_PAGE_FINISH

!define MUI_UNCONFIRMPAGE_TEXT_TOP "Игры, фильмы и музыка останутся на диске. Если Orbit заменяет Проводник, сначала верните стандартную оболочку."
!insertmacro MUI_UNPAGE_CONFIRM
!define MUI_COMPONENTSPAGE_TEXT_TOP "Список игр и настройки сохранятся, если не отметить второй пункт. Удаление данных необратимо."
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Orbit удалён"
!define MUI_FINISHPAGE_TEXT "Игры, фильмы и музыка остались на диске. Общий компонент Microsoft WebView2 не удалялся."
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "Russian"

VIProductVersion "0.5.0.0"
VIFileVersion "0.5.0.0"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "ProductName" "Orbit"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "CompanyName" "Orbit"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "LegalCopyright" "© Orbit"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "FileDescription" "Установка Orbit для Windows x64"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "ProductVersion" "${PRODUCT_VERSION}"
VIAddVersionKey /LANG=${LANG_RUSSIAN} "FileVersion" "0.5.0.0"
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
  File "ThirdPartyNotices.txt"
  File "README.md"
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

Section "WebView2 для браузера, YouTube и плеера" SEC_WEB
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "assets\MicrosoftEdgeWebview2Setup.exe"
  ClearErrors
  ExecWait '"$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe" /silent /install' $0
  IfErrors web_failed
  IntCmp $0 0 web_done
  web_failed:
    MessageBox MB_ICONEXCLAMATION|MB_OK "Не удалось установить WebView2. Игровое меню будет работать. Для просмотра установите WebView2 Runtime с сайта Microsoft и откройте Orbit заново." /SD IDOK
  web_done:
  SetOutPath "$INSTDIR"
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
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_WEB} "Загрузить и установить Evergreen WebView2 Runtime через загрузчик Microsoft. Для этого нужен интернет."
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
  SetRegView 32
  ReadRegStr $0 HKLM "${WV_KEY}" "pv"
  ReadRegStr $1 HKCU "${WV_KEY}" "pv"
  SetRegView 64
  ${If} $0 == "0.0.0.0"
    StrCpy $0 ""
  ${EndIf}
  ${If} $1 == "0.0.0.0"
    StrCpy $1 ""
  ${EndIf}
  ${If} $0 != ""
  ${OrIf} $1 != ""
    !insertmacro UnselectSection ${SEC_WEB}
    SectionSetText ${SEC_WEB} ""
  ${EndIf}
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
  ${GetParameters} $1
  ClearErrors
  ${GetOptions} $1 "/FROMORBIT" $2
  IfErrors check_now
  ; Orbit launched this process after a confirmation in its own settings.
  StrCpy $3 120
  wait_close:
    FindWindow $0 "OrbitTvMainWindow"
    StrCmp $0 0 releasing
    Sleep 50
    IntOp $3 $3 - 1
    IntCmp $3 0 check_now check_now wait_close
  releasing:
    Sleep 350
  check_now:
  !insertmacro RequireOrbitClosed
FunctionEnd

Section "un.Orbit, ярлыки и автозапуск" UNSEC_APP
  SectionIn RO
  !insertmacro RequireOrbitClosed
  ClearErrors
  Delete "$INSTDIR\Orbit.exe"
  IfFileExists "$INSTDIR\Orbit.exe" 0 removed_main
    MessageBox MB_ICONSTOP|MB_OK "Файл Orbit.exe занят. Закройте Orbit и повторите удаление." /SD IDOK
    SetErrorLevel 1
    Abort
  removed_main:
  !insertmacro ClearOwnStartup
  Delete "$SMPROGRAMS\Orbit.lnk"
  Delete "$DESKTOP\Orbit.lnk"
  Delete "$INSTDIR\orbit.ico"
  Delete "$INSTDIR\ThirdPartyNotices.txt"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\Uninstall.exe"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  ; No recursive removal. Leave the directory alone if it contains other files.
  RMDir "$INSTDIR"
SectionEnd

Section /o "un.Также удалить данные Orbit" UNSEC_DATA
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "target\release\OrbitData.exe"
  ClearErrors
  ExecWait '"$PLUGINSDIR\OrbitData.exe" --remove-orbit-data' $0
  IfErrors partial
  IntCmp $0 0 data_done
  partial:
    MessageBox MB_ICONEXCLAMATION|MB_OK "Программа удалена, но некоторые данные Orbit заняты и остались в $LOCALAPPDATA\OrbitTV." /SD IDOK
    SetErrorLevel 2
  data_done:
SectionEnd

!insertmacro MUI_UNFUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${UNSEC_APP} "Удалить приложение, ярлыки и его собственную команду автозапуска."
  !insertmacro MUI_DESCRIPTION_TEXT ${UNSEC_DATA} "Удалить настройки, список игр, профили браузера и YouTube, историю загрузок и кеш плеера. Скачанные файлы останутся на диске."
!insertmacro MUI_UNFUNCTION_DESCRIPTION_END
