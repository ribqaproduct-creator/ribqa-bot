# Runs hooktest.exe in three scenarios and checks the result. Test-only
# registry keys and folders; everything is removed at the end.
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$old = Join-Path $here "olddir\Aleph Edge"
$newDefault = Join-Path $here "newdefault\ribqa hooktest"
$sm = Join-Path $here "smprograms"
$desk = Join-Path $here "desktop"
$oldKey = "HKCU:\Software\ribqa-hooktest-old\ribqa hooktest old"
$oldManu = "HKCU:\Software\ribqa-hooktest-old"
$newManu = "HKCU:\Software\ribqa-hooktest-new"
$newKey = "$newManu\ribqa hooktest"
$uninst = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\ribqa hooktest old"
$shell = New-Object -ComObject WScript.Shell
$fails = 0
function Check($ok, $what) { if ($ok) { "PASS $what" } else { "FAIL $what"; $script:fails++ } }
function Clean {
  foreach ($k in @($oldManu, $newManu, $uninst)) { if (Test-Path $k) { Remove-Item $k -Recurse -Force } }
  foreach ($d in @("olddir", "newdefault", "smprograms", "desktop")) { $p = Join-Path $here $d; if (Test-Path $p) { Remove-Item $p -Recurse -Force } }
}
function Lnk($path, $target) { $s = $shell.CreateShortcut($path); $s.TargetPath = $target; $s.Save() }
function Run { $p = Start-Process -FilePath (Join-Path $here "hooktest.exe") -ArgumentList "/S" -PassThru -Wait; $p.ExitCode }

# 1. An installed "old" copy with its shortcuts, Programs entry and keys.
#    The Programs entry's InstallLocation in each form an installer may have
#    written: quoted (Tauri), unquoted, with a trailing backslash.
foreach ($form in @("quoted", "plain", "plain-backslash", "quoted-backslash")) {
"-- InstallLocation $form"
$loc = switch ($form) { "quoted" { "`"$old`"" } "plain" { $old } "plain-backslash" { "$old\" } "quoted-backslash" { "`"$old\`"" } }
Clean
New-Item -ItemType Directory -Force $old, $sm, $desk | Out-Null
Set-Content (Join-Path $old "aleph-edge.exe") "old"
New-Item -Force $oldKey | Out-Null; Set-ItemProperty $oldKey -Name "(default)" -Value $old
New-Item -Force $uninst | Out-Null; Set-ItemProperty $uninst -Name "InstallLocation" -Value $loc
Lnk (Join-Path $sm "ribqa hooktest old.lnk") (Join-Path $old "aleph-edge.exe")
Lnk (Join-Path $desk "ribqa hooktest old.lnk") (Join-Path $old "aleph-edge.exe")
Run | Out-Null
Check ((Get-Content (Join-Path $old "aleph-edge.exe")) -eq "new") "update lands in the old folder"
Check (-not (Test-Path $newDefault)) "no second folder under the new name"
Check (-not (Test-Path (Join-Path $sm "ribqa hooktest old.lnk"))) "old Start menu shortcut removed"
Check (-not (Test-Path (Join-Path $desk "ribqa hooktest old.lnk"))) "old desktop shortcut removed"
$n1 = Join-Path $sm "ribqa hooktest.lnk"; $n2 = Join-Path $desk "ribqa hooktest.lnk"
Check ((Test-Path $n1) -and ($shell.CreateShortcut($n1).TargetPath -eq (Join-Path $old "aleph-edge.exe"))) "new Start menu shortcut targets the same exe"
Check ((Test-Path $n2) -and ($shell.CreateShortcut($n2).TargetPath -eq (Join-Path $old "aleph-edge.exe"))) "new desktop shortcut targets the same exe"
Check (-not (Test-Path $uninst)) "old Programs entry removed"
Check (-not (Test-Path $oldManu)) "old install-location key removed"
Check ((Get-ItemProperty $newKey)."(default)" -eq $old) "new install-location key names the old folder"
}

# 1b. A Programs entry for another folder is left alone.
Clean
New-Item -ItemType Directory -Force $old, $sm, $desk | Out-Null
Set-Content (Join-Path $old "aleph-edge.exe") "old"
New-Item -Force $oldKey | Out-Null; Set-ItemProperty $oldKey -Name "(default)" -Value $old
New-Item -Force $uninst | Out-Null; Set-ItemProperty $uninst -Name "InstallLocation" -Value "C:\elsewhere"
Run | Out-Null
Check (Test-Path $uninst) "a Programs entry for another folder is kept"

# 2. Already migrated: the hook leaves an old-named key and shortcut alone.
Clean
New-Item -ItemType Directory -Force $old, $sm, $desk | Out-Null
Set-Content (Join-Path $old "aleph-edge.exe") "old"
New-Item -Force $newKey | Out-Null; Set-ItemProperty $newKey -Name "(default)" -Value $old
New-Item -Force $oldKey | Out-Null; Set-ItemProperty $oldKey -Name "(default)" -Value $old
Lnk (Join-Path $sm "ribqa hooktest old.lnk") (Join-Path $old "aleph-edge.exe")
Run | Out-Null
Check (Test-Path $oldKey) "a recorded new install skips the migration (key kept)"
Check (Test-Path (Join-Path $sm "ribqa hooktest old.lnk")) "a recorded new install skips the migration (shortcut kept)"

# 3. A fresh install: default folder, nothing else touched.
Clean
New-Item -ItemType Directory -Force $sm, $desk | Out-Null
Run | Out-Null
Check ((Get-Content (Join-Path $newDefault "aleph-edge.exe")) -eq "new") "fresh install goes to the default folder"
Check (@(Get-ChildItem $sm).Count -eq 0) "fresh install creates no shortcut from the hook"

Clean
"failures: $fails"
exit $fails
