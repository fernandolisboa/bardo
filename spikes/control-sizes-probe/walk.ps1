# Runs the probe on Windows and photographs each of its steps, as the look
# job photographs the showcase walk. The menu steps are Linux only (walk.sh).
param(
    [Parameter(Mandatory)][string]$Probe,
    [Parameter(Mandatory)][string]$Fonts,
    [Parameter(Mandatory)][string]$Out
)

$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot '../../e2e/windows/Window.psm1') -Force

$Out = (New-Item -ItemType Directory -Force $Out).FullName
$Fonts = (Resolve-Path $Fonts).Path
# Only what a walk writes: the folder is the caller's.
Get-ChildItem $Out -File | Where-Object { $_.Extension -in '.json', '.png', '.partial', '.log' } | Remove-Item
$log = Join-Path $Out 'probe.log'
$errors = Join-Path $Out 'probe.err.log'
$process = Start-Process -FilePath $Probe -ArgumentList "`"$Out`"", "`"$Fonts`"" -PassThru `
    -RedirectStandardOutput $log -RedirectStandardError $errors
try {
    $handle = Get-BardoWindowHandle $process.Id
    $deadline = (Get-Date).AddMinutes(8)
    while (-not $process.HasExited -and (Get-Date) -lt $deadline) {
        $ready = @(Get-ChildItem $Out -Filter '*.json' |
            Where-Object {
                $_.BaseName -notin 'finished', 'stopped' -and
                $_.BaseName -notlike '*.after' -and
                -not (Test-Path (Join-Path $Out "$($_.BaseName).png"))
            })
        foreach ($file in $ready) {
            [BardoWindowWin32]::Front($handle)
            Start-Sleep -Milliseconds 250
            $partial = Join-Path $Out "$($file.BaseName).partial.png"
            Save-BardoWindow $handle $partial
            Move-Item $partial (Join-Path $Out "$($file.BaseName).png")
        }
        Start-Sleep -Milliseconds 100
    }
    if (-not $process.HasExited) {
        throw 'the probe did not end within 8 minutes'
    }
    if (-not (Test-Path (Join-Path $Out 'finished.json'))) {
        throw 'the probe stopped before its last step'
    }
}
catch {
    foreach ($file in $errors, (Join-Path $Out 'stopped.json')) {
        if (Test-Path $file) { Get-Content $file | Write-Host }
    }
    throw
}
finally {
    if (-not $process.HasExited) { $process.Kill() }
}
Write-Host "steps photographed: $(@(Get-ChildItem $Out -Filter '*.png').Count)"
exit 0
