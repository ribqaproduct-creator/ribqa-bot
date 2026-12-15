; NSIS installer hooks (tauri.conf.json > bundle > windows > nsis > installerHooks).
;
; 0.3.24 renamed the product from "Aleph Edge" to "ribqa bot" and the
; publisher from "Sentinel Aleph" to "ribqa.com". Tauri's installer keys
; the install folder, the Add/Remove Programs entry and the shortcuts on
; those names, so without these hooks the 0.3.23 updater would install
; 0.3.24 into a second folder (%LOCALAPPDATA%\ribqa bot), leave a second
; Programs entry, and keep the Start menu and desktop shortcuts pointing at
; the old 0.3.23 copy.
;
; What they do, only on the first install of the new name over an old one:
; - PREINSTALL: install into the old folder (%LOCALAPPDATA%\Aleph Edge),
;   unless the user picked another folder in the installer. The folder name
;   stays "Aleph Edge" from then on; the exe name (aleph-edge.exe) never
;   changed, so pinned taskbar shortcuts keep working.
; - POSTINSTALL: rename the old Start menu and desktop shortcuts that point
;   at this exe to the new name (with the app's AppUserModelID, which
;   Windows notifications use), then remove the old Programs entry and the
;   old install-location key.
;
; The app data (%APPDATA%\com.sentinelaleph.edge), the keychain entries and
; the updater key follow the bundle identifier, which did not change.
;
; KEEP THESE HOOKS IN EVERY LATER RELEASE (0.3.25 and on). A user can skip
; 0.3.24 and update straight from 0.3.23 or older to any later version; that
; installer must do the same migration. Remove them only once no installed
; copy can still carry the old name.
;
; The names below can be overridden by a test harness
; (docs/RELEASE_0324_NOTES.md describes the run).

!ifndef RIBQA_OLD_PRODUCTNAME
  !if "${PRODUCTNAME}" == "ribqa bot TESTNET"
    !define RIBQA_OLD_PRODUCTNAME "Aleph Edge TESTNET"
  !else
    !define RIBQA_OLD_PRODUCTNAME "Aleph Edge"
  !endif
!endif
!define /ifndef RIBQA_OLD_MANUKEY "Software\Sentinel Aleph"
!define /ifndef RIBQA_SMPROGRAMS "$SMPROGRAMS"
!define /ifndef RIBQA_DESKTOP "$DESKTOP"
!define /ifndef RIBQA_DEFAULT_INSTDIR "$LOCALAPPDATA\${PRODUCTNAME}"
!define RIBQA_OLD_PRODUCTKEY "${RIBQA_OLD_MANUKEY}\${RIBQA_OLD_PRODUCTNAME}"
!define RIBQA_OLD_UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${RIBQA_OLD_PRODUCTNAME}"

; The old install folder when this run migrates it, else empty.
Var RibqaOldDir

!macro NSIS_HOOK_PREINSTALL
  StrCpy $RibqaOldDir ""
  ; Only while no install under the new name is recorded.
  ReadRegStr $R9 SHCTX "${MANUPRODUCTKEY}" ""
  ${If} $R9 == ""
    ReadRegStr $R8 SHCTX "${RIBQA_OLD_PRODUCTKEY}" ""
    ${If} $R8 != ""
    ${AndIf} ${FileExists} "$R8\${MAINBINARYNAME}.exe"
    ${AndIf} $INSTDIR == "${RIBQA_DEFAULT_INSTDIR}"
      ; SetOutPath already made the new default folder: remove it while it
      ; is still empty, then install over the old copy.
      SetOutPath "$TEMP"
      RMDir "$INSTDIR"
      StrCpy $INSTDIR $R8
      SetOutPath $INSTDIR
      StrCpy $RibqaOldDir $R8
    ${EndIf}
  ${EndIf}
!macroend

!macro RIBQA_RENAME_SHORTCUT dir
  !insertmacro IsShortcutTarget "${dir}\${RIBQA_OLD_PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 = 1
    Delete "${dir}\${RIBQA_OLD_PRODUCTNAME}.lnk"
    CreateShortcut "${dir}\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "${dir}\${PRODUCTNAME}.lnk"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $RibqaOldDir != ""
    !insertmacro RIBQA_RENAME_SHORTCUT "${RIBQA_SMPROGRAMS}"
    !insertmacro RIBQA_RENAME_SHORTCUT "${RIBQA_DESKTOP}"
    ; The old Programs entry points at this folder's uninstaller, which is
    ; now the new one: drop the entry, keep only the new. Tauri writes the
    ; location quoted; older templates or other tools may not, or may add a
    ; trailing backslash (the comparison ignores case).
    ReadRegStr $1 SHCTX "${RIBQA_OLD_UNINSTKEY}" "InstallLocation"
    ${If} $1 == "$\"$INSTDIR$\""
    ${OrIf} $1 == "$\"$INSTDIR\$\""
    ${OrIf} $1 == "$INSTDIR"
    ${OrIf} $1 == "$INSTDIR\"
      DeleteRegKey SHCTX "${RIBQA_OLD_UNINSTKEY}"
    ${EndIf}
    DeleteRegKey SHCTX "${RIBQA_OLD_PRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${RIBQA_OLD_MANUKEY}"
  ${EndIf}
!macroend
