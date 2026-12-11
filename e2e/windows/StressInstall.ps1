# TEMPORARY (issue #501): installs and uninstalls one installer silently,
# again and again, to tell whether installing it is what freezes the
# machine.
param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$Out,
    [int]$Times = 8
)
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'Watchdog.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'Bardo.psm1') -Force
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$Setup = (Resolve-Path $Setup).Path
foreach ($i in 1..$Times) {
    Enter-Stage "install $i ($(Split-Path -Leaf (Split-Path $Setup)))"
    $code = Install-Bardo $Setup 'backgroundagent' "$Out\install-$i.log"
    Write-Host "install $i exit $code"
    Enter-Stage "uninstall $i"
    $code = Uninstall-Bardo "$Out\uninstall-$i.log"
    Write-Host "uninstall $i exit $code"
    Remove-Item -Recurse -Force (Get-BardoPaths).Roaming, (Get-BardoPaths).Local -ErrorAction SilentlyContinue
}
Enter-Stage 'done'
exit 0
