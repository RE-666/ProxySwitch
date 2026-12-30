Unicode true
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "0.4.0"
!endif
!ifndef EXE_PATH
  !define EXE_PATH "..\target\release\ProxySwitch-Lite.exe"
!endif
!ifndef ICON_PATH
  !define ICON_PATH "..\src-tauri\icons\icon.ico"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\releases\v${VERSION}\ProxySwitch-Lite_setup.exe"
!endif

!define APP_NAME "ProxySwitch-Lite"
!define APP_EXE "ProxySwitch-Lite.exe"
!define UNINSTALL_REG "Software\Microsoft\Windows\CurrentVersion\Uninstall\ProxySwitch-Lite"
!define RUN_REG "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${APP_NAME} ${VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\${APP_NAME}"
InstallDirRegKey HKCU "${UNINSTALL_REG}" "InstallLocation"
RequestExecutionLevel user
ShowInstDetails show
ShowUnInstDetails show

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "StrFunc.nsh"
${StrStr}
${UnStrStr}

!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_PATH}"
!define MUI_UNICON "${ICON_PATH}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "启动 ${APP_NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "CompanyName" "ProxySwitch"
VIAddVersionKey "FileDescription" "${APP_NAME} Installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT License - ProxySwitch"

Section "MainSection" SEC01
  SetOutPath "$INSTDIR"

  nsExec::ExecToStack 'taskkill /F /IM ${APP_EXE}'
  Pop $0
  Pop $1
  Sleep 350

  Delete "$INSTDIR\${APP_EXE}.bak"
  File "/oname=${APP_EXE}" "${EXE_PATH}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\卸载 ${APP_NAME}.lnk" "$INSTDIR\uninstall.exe"
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}"

  ; Reconcile autostart only when it already points to ProxySwitch-Lite.exe
  ReadRegStr $R0 HKCU "${RUN_REG}" "ProxySwitch"
  ${If} $R0 != ""
    ${StrStr} $R2 $R0 "${APP_EXE}"
    ${If} $R2 != ""
      ${StrStr} $R1 $R0 "--minimized"
      ${If} $R1 != ""
        WriteRegStr HKCU "${RUN_REG}" "ProxySwitch" '"$INSTDIR\${APP_EXE}" --minimized'
      ${Else}
        WriteRegStr HKCU "${RUN_REG}" "ProxySwitch" '"$INSTDIR\${APP_EXE}"'
      ${EndIf}
    ${EndIf}
  ${EndIf}

  WriteRegStr HKCU "${UNINSTALL_REG}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_REG}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_REG}" "Publisher" "ProxySwitch"
  WriteRegStr HKCU "${UNINSTALL_REG}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_REG}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINSTALL_REG}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_REG}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_REG}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_REG}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  nsExec::ExecToStack 'taskkill /F /IM ${APP_EXE}'
  Pop $0
  Pop $1
  Sleep 350

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\${APP_EXE}.bak"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\卸载 ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  ; Clean up Lite WebView2 profile cache (preserve shared config.json in %APPDATA%)
  RMDir /r "$LOCALAPPDATA\com.proxyswitch.desktop\WebView2Lite"

  ; Remove autostart only if it points to ProxySwitch-Lite.exe
  ReadRegStr $R0 HKCU "${RUN_REG}" "ProxySwitch"
  ${If} $R0 != ""
    ${UnStrStr} $R2 $R0 "${APP_EXE}"
    ${If} $R2 != ""
      DeleteRegValue HKCU "${RUN_REG}" "ProxySwitch"
    ${EndIf}
  ${EndIf}

  DeleteRegKey HKCU "${UNINSTALL_REG}"
SectionEnd
