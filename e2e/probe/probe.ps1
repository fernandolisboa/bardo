param($Setup,$Harness)
$w=Join-Path $env:RUNNER_TEMP 'windows'; Copy-Item -Recurse "$PSScriptRoot/../windows" $w
$s=Get-Content -Raw "$w/app.ps1"
$d="$PSScriptRoot/dump.py"; $c="$PSScriptRoot/cut.py"
$s=$s.Replace("    # Keys (S3.06, S3.08).","    python '$c' | Out-Host`n    # Keys (S3.06, S3.08).")
$s=$s.Replace("function Installed { Invoke-Harness (Join-Path `$paths.Program 'bardo-e2e.exe') @args }",
 "function Installed { `$r = Invoke-Harness (Join-Path `$paths.Program 'bardo-e2e.exe') @args; python '$d' `"after-`$(`$args[0])-`$(`$args[1])`" | Out-Host; `$r }")
$s=$s.Replace("    `$restore = Installed restore `$backupZip`n    Test-Check 'S13.11' 'the restore waits","    python '$d' before-restore | Out-Host`n    `$restore = Installed restore `$backupZip`n    Test-Check 'S13.11' 'the restore waits")
$s=$s.Replace("    Test-Check 'S13.11' 'the agent stops while","    Get-Content (Join-Path `$paths.Logs 'bardo.log'); throw 'probe done'`n    Test-Check 'S13.11' 'the agent stops while")
Set-Content "$w/app.ps1" $s
Select-String -Path "$w/app.ps1" -Pattern 'dump.py|cut.py|probe done' | ForEach-Object { $_.LineNumber }
& "$w/app.ps1" -Setup $Setup -Harness $Harness -Out e2e-out
exit 0
