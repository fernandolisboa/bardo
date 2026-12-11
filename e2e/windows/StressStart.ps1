# TEMPORARY (issue #501): installs one installer, starts Bardo as the
# upgrade scenario does (Start-Process right after a silent install), lets
# it run, ends it and uninstalls, again and again: whether a first start
# is what freezes the machine, and with which build and agent setting.
param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$Out,
    [Parameter(Mandatory)][string]$Agent,
    [int]$Times = 6
)
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'Checks.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'Watchdog.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'Bardo.psm1') -Force
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$Setup = (Resolve-Path $Setup).Path
$tasks = if ($Agent -eq 'on') { 'backgroundagent' } else { '' }
$paths = Get-BardoPaths
foreach ($i in 1..$Times) {
    Enter-Stage "install $i"
    $code = Install-Bardo $Setup $tasks "$Out\install-$i.log"
    Enter-Stage "first start $i"
    Start-BardoWindow | Out-Null
    $up = Wait-Until { @(Get-BardoProcesses Window).Count -ge 1 } 30
    Start-Sleep -Seconds 15
    Write-Host "start $i window $up, processes $(@(Get-BardoProcesses Any).Count)"
    Enter-Stage "stop $i"
    Stop-BardoAll
    $code = Uninstall-Bardo "$Out\uninstall-$i.log"
    Remove-Item -Recurse -Force $paths.Roaming, $paths.Local -ErrorAction SilentlyContinue
}
Enter-Stage 'done'
exit 0
