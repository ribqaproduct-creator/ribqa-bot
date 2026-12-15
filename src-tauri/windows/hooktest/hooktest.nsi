; How to run (Windows, from this folder):
;   1. Put Tauri's utils.nsh next to this file. It is part of the NSIS
;      template inside the Tauri CLI (@tauri-apps/cli 2.12.x, bundler
;      src/bundle/windows/nsis/utils.nsh); it holds IsShortcutTarget and
;      SetLnkAppUserModelId, which the hooks use.
;   2. "%LOCALAPPDATA%\tauri\NSIS\makensis.exe" -DHOOKS=..\installer-hooks.nsh hooktest.nsi
;   3. powershell -File run-hooktest.ps1   (prints PASS/FAIL, exit code = failures)
; It writes only test keys (HKCU\Software\ribqa-hooktest-*, an Uninstall
; entry "ribqa hooktest old") and folders under this one, and removes them.
; Test harness for src-tauri/windows/installer-hooks.nsh. Mirrors the Tauri
; installer's order: SetOutPath $INSTDIR, PREINSTALL hook, files, the new
; keys, POSTINSTALL hook. Test-only names; nothing of the real app is touched.
Unicode true
RequestExecutionLevel user
SilentInstall silent
!include MUI2.nsh
!include FileFunc.nsh
!include x64.nsh
!include WordFunc.nsh
!include LogicLib.nsh
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"
!include "utils.nsh"

!define PRODUCTNAME "ribqa hooktest"
!define MAINBINARYNAME "aleph-edge"
!define BUNDLEID "com.ribqa.hooktest"
!define MANUKEY "Software\ribqa-hooktest-new"
!define MANUPRODUCTKEY "${MANUKEY}\${PRODUCTNAME}"
!define INSTALLMODE "currentUser"
!define ARCH "x64"
!define RIBQA_OLD_PRODUCTNAME "ribqa hooktest old"
!define RIBQA_OLD_MANUKEY "Software\ribqa-hooktest-old"
!define RIBQA_SMPROGRAMS "$EXEDIR\smprograms"
!define RIBQA_DESKTOP "$EXEDIR\desktop"
!define RIBQA_DEFAULT_INSTDIR "$EXEDIR\newdefault\${PRODUCTNAME}"
!include "${HOOKS}"

Name "${PRODUCTNAME}"
OutFile "hooktest.exe"
InstallDir "$EXEDIR\newdefault\${PRODUCTNAME}"

Function .onInit
  SetShellVarContext current
FunctionEnd

Section Install
  SetOutPath $INSTDIR
  !insertmacro NSIS_HOOK_PREINSTALL
  FileOpen $9 "$INSTDIR\${MAINBINARYNAME}.exe" w
  FileWrite $9 "new"
  FileClose $9
  WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" $INSTDIR
  !insertmacro NSIS_HOOK_POSTINSTALL
SectionEnd
