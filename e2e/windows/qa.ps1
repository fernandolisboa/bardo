# One job's share of the AI QA (docs/spec/ai-qa.md, ADR-0059): installs
# Bardo, puts the QA build in the installed program's place with `bardo-e2e`
# beside it, cuts both off the network and has the runner
# (`crates/e2e/qa-runner`) play the journeys the plan gives this shard.
#
# It leaves the installed program answering from recordings, changes the
# screen and types: only on a throwaway machine.

param(
    # The folder of the workflow's `qa-build` artifact.
    [Parameter(Mandatory)][string]$Build,
    [Parameter(Mandatory)][string]$Shard,
    [Parameter(Mandatory)][string]$Out
)

$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'Bardo.psm1') -Force

$Build = (Resolve-Path $Build).Path
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$repository = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$paths = Get-BardoPaths

# Windows' firewall, on whatever the runner's image leaves off, with a rule
# for each program. A copy of curl under the same rule shows that it holds:
# one that never blocked would look just like recordings that all matched.
function Block-Network {
    param([Parameter(Mandatory)][string[]]$Programs)
    Set-NetFirewallProfile -All -Enabled True -DefaultOutboundAction Allow
    $curl = (Get-Command curl.exe).Source
    $blocked = Join-Path $env:RUNNER_TEMP 'curl-blocked.exe'
    Copy-Item $curl $blocked
    foreach ($program in $Programs + $blocked) {
        New-NetFirewallRule -DisplayName "QA: $(Split-Path -Leaf $program)" -Direction Outbound -Program $program -Action Block | Out-Null
    }
    $reach = { param($with) & $with -sS -o NUL --max-time 15 https://api.github.com/zen 2>&1 | Out-Null; $LASTEXITCODE -eq 0 }
    if (-not (& $reach $curl)) { throw 'the runner itself does not reach the network, so nothing shows that the rule holds' }
    if (& $reach $blocked) { throw 'the firewall let a blocked program through' }
}

# A journey may run it again (`machine set-up`).
$env:BARDO_QA_SETUP = (Get-ChildItem "$Build/Bardo-Setup-*.exe" | Select-Object -First 1).FullName
$code = Install-Bardo $env:BARDO_QA_SETUP '' "$Out/install.log"
if ($code -ne 0) { throw "the install failed with $code" }
Copy-Item "$Build/bardo.exe", "$Build/bardo-e2e.exe", "$Build/claude-standin.exe" $paths.Program -Force
# The browser that Bardo's links open shows their address at once.
New-Item -Force HKLM:\SOFTWARE\Policies\Microsoft\Edge | Out-Null
Set-ItemProperty HKLM:\SOFTWARE\Policies\Microsoft\Edge HideFirstRunExperience 1 -Type DWord
Block-Network $paths.Exe, (Join-Path $paths.Program 'bardo-e2e.exe')

# For the Windows user, too: Task Scheduler starts the background agent
# outside this process' environment.
$cassettes = Join-Path $env:RUNNER_TEMP 'qa-cassettes'
$env:BARDO_QA_CASSETTES = $cassettes
[Environment]::SetEnvironmentVariable('BARDO_QA_CASSETTES', $cassettes, 'User')

& "$Build/runner/qa-runner.exe" "$Build/plan.json" $Shard $paths.Program $repository $cassettes $Out
$played = $LASTEXITCODE
Save-Screen "$Out/harness/shard-$Shard-last-screen.png" | Out-Null
exit $played
