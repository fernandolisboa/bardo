# Installs the Bardo of `Build` (the end-to-end workflow's `bardo-build`
# artifact), seeds the showcase's data beside its showcase build, and asks
# the probe each of `Ask`. Every question starts Bardo again.
#
# It installs a program, changes the screen's size and scale and types, and a
# question that fails puts nothing back: only on a throwaway machine, and one
# question on each.

param(
    [Parameter(Mandatory)][string]$Build,
    [Parameter(Mandatory)][string]$Probe,
    [Parameter(Mandatory)][string]$Out,
    [Parameter(Mandatory)][string[]]$Ask
)

$ErrorActionPreference = 'Stop'
$scripts = Join-Path $PSScriptRoot '../../e2e/windows'
Import-Module (Join-Path $scripts 'Bardo.psm1') -Force

$Out = (New-Item -ItemType Directory -Force $Out).FullName
$dev = (New-Item -ItemType Directory -Force (Join-Path $env:RUNNER_TEMP 'bardo-probe')).FullName
$setup = (Get-ChildItem (Join-Path $Build 'Bardo-Setup-*.exe') | Select-Object -First 1).FullName
$code = Install-Bardo $setup '' "$Out\install.log"
if ($code -ne 0) { throw "the install failed with $code" }
Copy-Item (Join-Path $Build 'showcase/bardo.exe'), (Join-Path $Build 'bardo-e2e.exe') $dev
$env:BARDO_FFMPEG_DIR = Join-Path (Get-BardoPaths).Program 'ffmpeg'
$ffmpeg = (Get-ChildItem -Recurse $env:BARDO_FFMPEG_DIR -Filter ffmpeg.exe | Select-Object -First 1).FullName
$harness = Join-Path $dev 'bardo-e2e.exe'
Invoke-Harness $harness seed-showcase | Out-Null
Invoke-Harness $harness render youtube | Out-Null

$failed = 0
foreach ($question in $Ask) {
    Write-Host "::group::$question"
    $folder = (New-Item -ItemType Directory -Force (Join-Path $Out $question)).FullName
    $third = if ($question -eq 'tree') { 'bancada' } else { $ffmpeg }
    & $Probe $question (Join-Path $dev 'bardo.exe') $folder $third
    if ($LASTEXITCODE -ne 0) {
        $failed++
        Save-Screen (Join-Path $folder 'failed.png') | Out-Null
    }
    Stop-BardoAll
    Write-Host '::endgroup::'
}
Write-Host "$failed of $($Ask.Count) questions failed or got a wrong answer"
if ($failed -gt 0) { exit 1 } else { exit 0 }
