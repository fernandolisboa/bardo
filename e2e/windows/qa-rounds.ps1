# Fetches what the earlier rounds of a pull request came to, for
# `bardo-e2e journeys plan --after`: `$Out/<workflow run>/plan.json` and
# `verdicts.json`, as their summary left them. A round with none is passed
# over, and so is every trouble on the way: the plan then plays more.

param(
    [Parameter(Mandatory)][string]$Repository,
    [Parameter(Mandatory)][string]$Branch,
    [Parameter(Mandatory)][string]$Out
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
New-Item -ItemType Directory -Force $Out | Out-Null

$asked = "repos/$Repository/actions/workflows/qa.yml/runs?event=pull_request&per_page=20&branch=$([uri]::EscapeDataString($Branch))"
$answer = gh api $asked
if ($LASTEXITCODE -ne 0) { Write-Host 'the earlier rounds cannot be listed'; exit 0 }
# A fork may have a branch of the same name, whose word is not ours.
$rounds = ($answer | ConvertFrom-Json).workflow_runs |
    Where-Object { $_.head_repository.full_name -eq $Repository -and "$($_.id)" -ne $env:GITHUB_RUN_ID }

foreach ($round in $rounds | Select-Object -First 8) {
    $to = Join-Path $Out $round.id
    gh run download $round.id --repo $Repository --name qa-verdicts --dir $to 2>&1 | Out-Null
    if ($LASTEXITCODE -eq 0 -and (Test-Path "$to/plan.json") -and (Test-Path "$to/verdicts.json")) { Write-Host "round $($round.id), at $($round.head_sha)" }
    elseif (Test-Path $to) { Remove-Item -Recurse -Force $to }
}
exit 0
