!macro NSIS_HOOK_POSTUNINSTALL
  ; Remove ProxySwitch autostart entry on real uninstall (skip during in-place upgrades)
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ProxySwitch"
  ${EndIf}
!macroend
