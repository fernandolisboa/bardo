# TEMPORARY (issue #501): reports the runner's state every 20 seconds to a
# check run of its own, outside the machine, so that a job whose machine or
# runner freezes still shows what came just before. Started outside the
# step's process tree (through WMI), so the step's end does not end it.
# Stops when `Stop` exists or after 25 minutes.

param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][string]$Out,
    [Parameter(Mandatory)][string]$TokenFile,
    [Parameter(Mandatory)][string]$Repository,
    [Parameter(Mandatory)][string]$Sha,
    [Parameter(Mandatory)][string]$Stop
)

$ErrorActionPreference = 'Continue'
$headers = @{
    Authorization = "Bearer $((Get-Content -Raw $TokenFile).Trim())"
    Accept        = 'application/vnd.github+json'
}
Remove-Item $TokenFile -ErrorAction SilentlyContinue
$api = "https://api.github.com/repos/$Repository/check-runs"
$log = Join-Path $env:TEMP "monitor-$Name.log"

function Send {
    param([string]$Method, [string]$Uri, [hashtable]$Body)
    try {
        Invoke-RestMethod -Method $Method -Uri $Uri -Headers $headers -TimeoutSec 15 -Body ($Body | ConvertTo-Json -Depth 5)
    } catch {
        Add-Content $log "$(Get-Date -Format o) $Method failed: $($_.Exception.Message)"
    }
}

$defender = try { $status = Get-MpComputerStatus; "Defender real-time $($status.RealTimeProtectionEnabled), mode $($status.AMRunningMode)" } catch { "Defender status unreadable: $($_.Exception.Message)" }
$check = Send Post $api @{ name = "monitor: $Name"; head_sha = $Sha; status = 'in_progress'; output = @{ title = 'starting'; summary = 'starting' } }
if (-not $check) { exit 1 }
$uri = "$api/$($check.id)"
$started = Get-Date
$cpu = @{}
$last = Get-Date

function Tail {
    param([string]$Path, [int]$Count, [string]$Skip = '^$')
    if (-not (Test-Path $Path)) { return @() }
    try {
        $stream = [IO.FileStream]::new($Path, 'Open', 'Read', 'ReadWrite, Delete')
        try {
            $from = [Math]::Max(0, $stream.Length - 65536)
            [void]$stream.Seek($from, 'Begin')
            $text = [IO.StreamReader]::new($stream).ReadToEnd()
        } finally { $stream.Dispose() }
        return @($text -split "`r?`n" | Where-Object { $_ -and $_ -notmatch $Skip } | Select-Object -Last $Count)
    } catch { return @("unreadable: $($_.Exception.Message)") }
}

while (-not (Test-Path $Stop) -and ((Get-Date) - $started).TotalMinutes -lt 25) {
    $lines = [Collections.Generic.List[string]]::new()
    $title = ''
    try {
        $now = Get-Date
        $span = ($now - $last).TotalSeconds
        $last = $now
        $lines.Add("$($now.ToString('HH:mm:ss')) UTC$(([TimeZoneInfo]::Local.BaseUtcOffset).TotalHours), $([int]($now - $started).TotalSeconds) s in")
        $os = Get-CimInstance Win32_OperatingSystem -OperationTimeoutSec 10
        $free = [int]($os.FreePhysicalMemory / 1024)
        $lines.Add("memory free $free MB of $([int]($os.TotalVisibleMemorySize / 1024)) MB; virtual free $([int]($os.FreeVirtualMemory / 1024)) MB; processes $($os.NumberOfProcesses)")
        $load = Get-CimInstance Win32_Processor -OperationTimeoutSec 10 | Measure-Object -Property LoadPercentage -Average
        $lines.Add("processor $([int]$load.Average)%; $defender")
        foreach ($disk in Get-CimInstance Win32_LogicalDisk -Filter 'DriveType = 3' -OperationTimeoutSec 10) {
            $lines.Add("disk $($disk.DeviceID) free $([int]($disk.FreeSpace / 1MB)) MB")
        }
        $stage = @(Tail (Join-Path $Out 'stages.txt') 1)
        $title = "$($stage -join '') | free $free MB | cpu $([int]$load.Average)%"
        $lines.Add('')
        $lines.Add('stages:')
        foreach ($line in Tail (Join-Path $Out 'stages.txt') 3) { $lines.Add("  $line") }
        $lines.Add('run.log (no trace):')
        foreach ($line in Tail (Join-Path $Out 'run.log') 6 '^DEBUG: ') { $lines.Add("  $line") }
        $lines.Add('run.log (trace):')
        foreach ($line in Tail (Join-Path $Out 'run.log') 3) { $lines.Add("  $($line.Substring(0, [Math]::Min(200, $line.Length)))") }
        foreach ($setupLog in Get-ChildItem $Out -Filter '*.log' -ErrorAction SilentlyContinue | Where-Object Name -notmatch '^run' | Sort-Object LastWriteTime | Select-Object -Last 1) {
            $lines.Add("$($setupLog.Name) (written $($setupLog.LastWriteTime.ToString('HH:mm:ss'))):")
            foreach ($line in Tail $setupLog.FullName 3) { $lines.Add("  $line") }
        }
        $lines.Add('')
        $lines.Add('busiest processes since the last report (cpu s, working set MB, handles, threads):')
        $rows = foreach ($process in Get-Process) {
            $total = try { $process.TotalProcessorTime.TotalSeconds } catch { 0 }
            $before = if ($cpu.ContainsKey($process.Id)) { $cpu[$process.Id] } else { $total }
            $cpu[$process.Id] = $total
            [pscustomobject]@{ P = $process; Delta = $total - $before }
        }
        foreach ($row in $rows | Sort-Object Delta -Descending | Select-Object -First 8) {
            $p = $row.P
            $lines.Add(("  {0,-24} {1,6} {2,7:0.0} s {3,6} MB {4,6} h {5,4} t" -f $p.ProcessName, $p.Id, $row.Delta, [int]($p.WorkingSet64 / 1MB), $p.HandleCount, $p.Threads.Count))
        }
        $lines.Add('')
        $lines.Add('runner, shells, Bardo, installers (threads by state):')
        foreach ($p in Get-Process | Where-Object { $_.ProcessName -match '^(Runner\.|pwsh|bardo|Bardo-Setup|unins|_iu|schtasks|WerFault|MsMpEng|MpDefender|TiWorker|TrustedInstaller)' }) {
            $states = $p.Threads | Group-Object { if ($_.ThreadState -eq 'Wait') { "Wait:$($_.WaitReason)" } else { "$($_.ThreadState)" } } |
                ForEach-Object { "$($_.Name)=$($_.Count)" }
            $cpuTotal = try { $p.TotalProcessorTime.TotalSeconds.ToString('0.0') } catch { '?' }
            $lines.Add("  $($p.ProcessName) $($p.Id): $cpuTotal s, $([int]($p.WorkingSet64 / 1MB)) MB, $($states -join ' ')")
        }
        $hung = foreach ($p in Get-Process | Where-Object MainWindowHandle -ne 0) {
            if (-not $p.Responding) { "$($p.ProcessName) $($p.Id) '$($p.MainWindowTitle)'" }
        }
        $lines.Add("windows not responding: $(@($hung) -join '; ')")
    } catch {
        $lines.Add("error: $($_.Exception.Message)")
    }
    $summary = '```' + "`n" + ($lines -join "`n") + "`n" + '```'
    [void](Send Patch $uri @{ output = @{ title = $(if ($title) { $title } else { 'report' }); summary = $summary } })
    # Closer together while an installer runs, where the freezes came.
    $installing = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -match '^(Bardo-Setup|unins|_iu)' }).Count -gt 0
    Start-Sleep -Seconds $(if ($installing) { 5 } else { 20 })
}
[void](Send Patch $uri @{ status = 'completed'; conclusion = 'neutral' })
