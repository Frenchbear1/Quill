; Quill installer hooks.
; On uninstall, undo "Make Quill my default" so folders open in Explorer again.
; Only keys that point at this copy of Quill are removed.

!macro NSIS_HOOK_PREUNINSTALL
  ReadRegStr $0 HKCU "Software\Classes\Directory\shell\open\command" ""
  StrCmp $0 '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"' 0 quill_default_done
    DeleteRegKey HKCU "Software\Classes\Directory\shell\open"
    DeleteRegKey HKCU "Software\Classes\Drive\shell\open"
    DeleteRegKey HKCU "Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}"
  quill_default_done:
!macroend
