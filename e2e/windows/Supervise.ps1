# Runs a Windows end-to-end script in a PowerShell process of its own and
# waits for it with a deadline, so the Checks step always ends, with its
# logs, even when the run cannot (issue #501).
#
# The runner ends a step only once the process it started has exited. A
# run that hung where neither its watchdog nor the runner could end it
# (#214 came back as #501: the step's own timeout did not end it either)
# held the job until GitHub cancelled it, and a cancelled job loses its log
# and never uploads its artifact. Here the step's process is this
# supervisor, which only starts the run, copies its output to the job's
# log, and sleeps: it has nothing that can hang. Past the deadline it
# writes what the run was doing to supervisor.txt (each process, the
# threads of the run's processes and what they wait on, the open windows,
# and the run's .NET stacks), ends the run with everything it started, and
# fails the step.
#
# Usage: Supervise.ps1 -Script <path> -Out <folder> [-Minutes n] [-Trace]
#                      -Parameters @{ Name = 'value'; ... }

param(
    [Parameter(Mandatory)][string]$Script,
    # The script's parameters: each is passed as -Name "value".
    [Parameter(Mandatory)][hashtable]$Parameters,
    [Parameter(Mandatory)][string]$Out,
    # The run's whole budget; a passing installer run takes about 2.5 minutes.
    [int]$Minutes = 10,
    # Runs the script under Set-PSDebug -Trace 1: every line it runs goes to
    # run.log (not to the job's log), so a stuck run shows its last line.
    [switch]$Trace
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$Out = (New-Item -ItemType Directory -Force $Out).FullName
$Script = (Resolve-Path $Script).Path
$log = Join-Path $Out 'run.log'
$errors = Join-Path $Out 'run.err.log'
$report = Join-Path $Out 'supervisor.txt'

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;

public static class BardoSupervisor {
    [StructLayout(LayoutKind.Sequential)]
    struct BasicInformation {
        public IntPtr ExitStatus, PebBaseAddress, AffinityMask, BasePriority, UniqueProcessId, InheritedFromUniqueProcessId;
    }
    [DllImport("ntdll.dll")] static extern int NtQueryInformationProcess(IntPtr process, int infoClass, ref BasicInformation info, int length, out int returned);
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, uint id);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    const uint PROCESS_QUERY_LIMITED_INFORMATION = 0x1000;

    // Each running process's parent's id, by its own id (-1 when it cannot
    // be read).
    public static Dictionary<int, int> Parents() {
        var parents = new Dictionary<int, int>();
        foreach (var process in Process.GetProcesses()) {
            int parent = -1;
            var handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, (uint)process.Id);
            if (handle != IntPtr.Zero) {
                try {
                    var info = new BasicInformation();
                    int returned;
                    if (NtQueryInformationProcess(handle, 0, ref info, Marshal.SizeOf(info), out returned) == 0)
                        parent = info.InheritedFromUniqueProcessId.ToInt32();
                } finally {
                    CloseHandle(handle);
                }
            }
            parents[process.Id] = parent;
            process.Dispose();
        }
        return parents;
    }

    // `root` and every process below it, by parent id.
    public static List<int> Tree(int root, Dictionary<int, int> parents) {
        var tree = new List<int> { root };
        for (int i = 0; i < tree.Count; i++) {
            foreach (var entry in parents) {
                if (entry.Value == tree[i] && entry.Key != tree[i] && !tree.Contains(entry.Key)) tree.Add(entry.Key);
            }
        }
        return tree;
    }
}
'@

# The processes a run leaves behind even once their parent is gone: Bardo
# and its agent, an installer (its loader and the copy it runs from a
# temporary folder), an uninstaller and its temporary copy.
$leftovers = '^(bardo|Bardo-Setup.*|unins\d+|_iu.*)$'

function Write-Report {
    param([string]$Text)
    Add-Content -Encoding utf8 -Path $report -Value $Text
}

# Every process, and for the run's own and the ones it leaves behind, each
# thread with its state and what it waits on: a thread that waits in the
# kernel (Executive, a page fault, a suspended state) is one no kill can
# end until the wait does.
function Write-Processes {
    param([int]$Root, [string]$Why)
    $parents = [BardoSupervisor]::Parents()
    $tree = [BardoSupervisor]::Tree($Root, $parents)
    Write-Report "$((Get-Date).ToString('o')) $Why"
    Write-Report ''
    Write-Report 'Processes (id, parent, name, started, threads; * = the run or what it left):'
    foreach ($process in Get-Process | Sort-Object Id) {
        $mine = $tree.Contains($process.Id) -or $process.ProcessName -match $leftovers
        $started = try { $process.StartTime.ToString('HH:mm:ss') } catch { '?' }
        $parent = if ($parents.ContainsKey($process.Id)) { $parents[$process.Id] } else { -1 }
        $threads = try { $process.Threads.Count } catch { '?' }
        Write-Report ("{0} {1}`t{2}`t{3}`tstarted {4}`t{5} threads" -f $(if ($mine) { '*' } else { ' ' }), $process.Id, $parent, $process.ProcessName, $started, $threads)
        if (-not $mine) { continue }
        try {
            foreach ($thread in $process.Threads) {
                $wait = if ($thread.ThreadState -eq 'Wait') { " on $($thread.WaitReason)" } else { '' }
                $cpu = try { $thread.TotalProcessorTime.TotalSeconds.ToString('0.0') } catch { '?' }
                Write-Report "      thread $($thread.Id) $($thread.ThreadState)$wait, $cpu s of processor"
            }
        } catch {
            Write-Report "      threads unreadable: $($_.Exception.Message)"
        }
    }
    Write-Report ''
    return $tree
}

# Runs `File` with `Arguments` for at most `Seconds`; its output, or why
# there is none. Never waits longer.
function Invoke-Bounded {
    param([string]$File, [string[]]$Arguments, [int]$Seconds)
    $name = [IO.Path]::GetRandomFileName()
    $output = Join-Path ([IO.Path]::GetTempPath()) "$name.out"
    try {
        $process = Start-Process -FilePath $File -ArgumentList $Arguments -NoNewWindow -PassThru `
            -RedirectStandardOutput $output -RedirectStandardError "$output.err"
        if (-not $process.WaitForExit($Seconds * 1000)) {
            $process.Kill($true)
            return "$File did not finish within $Seconds s"
        }
        return ((Get-Content -Raw -ErrorAction SilentlyContinue $output), (Get-Content -Raw -ErrorAction SilentlyContinue "$output.err")) -join "`n"
    } catch {
        return "$File could not run: $($_.Exception.Message)"
    }
}

# The .NET stacks of the run's PowerShell, through dotnet-stack: which
# command it was in, down to the call that did not return.
function Write-Stacks {
    param([int[]]$Ids)
    $dotnet = Get-Command dotnet -ErrorAction SilentlyContinue
    if (-not $dotnet) { Write-Report 'No dotnet on this runner: no .NET stacks.'; return }
    $tools = Join-Path ([IO.Path]::GetTempPath()) 'bardo-supervisor-tools'
    Write-Report (Invoke-Bounded $dotnet.Source @('tool', 'install', 'dotnet-stack', '--tool-path', "`"$tools`"") 120)
    $stack = Join-Path $tools 'dotnet-stack.exe'
    foreach ($id in $Ids) {
        Write-Report "dotnet-stack report -p $($id):"
        if (Test-Path $stack) { Write-Report (Invoke-Bounded $stack @('report', '-p', $id) 60) }
    }
}

# Copies what the run printed since byte `Position` to the job's log,
# leaving out the trace's lines (they stay in run.log); the new position.
# A line still being written waits for the next round.
function Copy-Output {
    param([long]$Position)
    if (-not (Test-Path $log)) { return $Position }
    $stream = [IO.FileStream]::new($log, 'Open', 'Read', 'ReadWrite, Delete')
    try {
        $length = $stream.Length - $Position
        if ($length -le 0) { return $Position }
        $bytes = [byte[]]::new($length)
        [void]$stream.Seek($Position, 'Begin')
        $read = $stream.Read($bytes, 0, $length)
        $end = [Array]::LastIndexOf($bytes, [byte]10, $read - 1)
        if ($end -lt 0) { return $Position }
        $text = [Text.Encoding]::UTF8.GetString($bytes, 0, $end + 1)
        foreach ($line in $text -split "`r?`n") {
            if ($line -and $line -notmatch '^DEBUG: ') { Write-Host $line }
        }
        return $Position + $end + 1
    } finally {
        $stream.Dispose()
    }
}

# The script's command line, each parameter quoted. Traced, the same call
# goes in as an encoded command after Set-PSDebug.
$arguments = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass')
if ($Trace) {
    $call = "& '$($Script -replace "'", "''")'"
    foreach ($entry in $Parameters.GetEnumerator()) {
        $call += " -$($entry.Key) '$("$($entry.Value)" -replace "'", "''")'"
    }
    $command = "`$PSStyle.OutputRendering = 'PlainText'; Set-PSDebug -Trace 1; $call; exit `$LASTEXITCODE"
    # Text: an encoded command otherwise writes its streams as CLIXML.
    $arguments += @('-OutputFormat', 'Text', '-EncodedCommand', [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($command)))
} else {
    $arguments += @('-File', "`"$Script`"")
    foreach ($entry in $Parameters.GetEnumerator()) {
        $arguments += @("-$($entry.Key)", "`"$($entry.Value)`"")
    }
}

$pwsh = (Get-Process -Id $PID).Path
$deadline = (Get-Date).AddMinutes($Minutes)
Write-Host "Supervising $(Split-Path -Leaf $Script) for $Minutes minutes$(if ($Trace) { ', traced into run.log' })."
# Shares this console: a window of its own would show in the screenshots.
$run = Start-Process -FilePath $pwsh -ArgumentList $arguments -NoNewWindow -PassThru `
    -RedirectStandardOutput $log -RedirectStandardError $errors
# Read now: a Process that Start-Process returns keeps its exit code only
# once its handle was opened.
$null = $run.Handle
$position = 0L
while (-not $run.HasExited -and (Get-Date) -lt $deadline) {
    Start-Sleep -Seconds 1
    $position = Copy-Output $position
}

if ($run.HasExited) {
    [void]$run.WaitForExit(10000)
    $position = Copy-Output $position
    if ((Test-Path $errors) -and (Get-Item $errors).Length -gt 0) { Get-Content $errors | Write-Host }
    $code = $run.ExitCode
    Write-Host "The run ended with exit code $code."
    exit $(if ($null -eq $code) { 1 } else { $code })
}

# The deadline passed with the run still going. No part of the report may
# keep the run from being ended: each one that fails says so and the next
# goes on.
$position = Copy-Output $position
Write-Host "::error::The run did not end within $Minutes minutes; supervisor.txt in this job's artifact says what it was doing."
$tree = @($run.Id)
try {
    $tree = @(Write-Processes $run.Id "The run (process $($run.Id)) did not end within $Minutes minutes.")
} catch {
    Write-Report "No process report: $($_.Exception.Message)"
}
try {
    $stages = Join-Path $Out 'stages.txt'
    if (Test-Path $stages) { Write-Report "Stages:`n$(Get-Content -Raw $stages)" }
    if (Test-Path $log) {
        Write-Report "The run's last lines:"
        Get-Content -Tail 40 $log | ForEach-Object { Write-Report "  $_" }
        Write-Report ''
    }
} catch {
    Write-Report "No stages or last lines: $($_.Exception.Message)"
}
try {
    Import-Module (Join-Path $PSScriptRoot 'Watchdog.psm1') -Force
    Save-ProcessReport $report 'Windows when the deadline passed:'
} catch {
    Write-Report "No window report: $($_.Exception.Message)"
}
try {
    Write-Stacks @(Get-Process -Id $tree -ErrorAction SilentlyContinue | Where-Object ProcessName -eq 'pwsh' | ForEach-Object Id)
} catch {
    Write-Report "No .NET stacks: $($_.Exception.Message)"
}

# Ends the run, everything it started, and what it left behind, then
# reports any that did not go: one stuck in the kernel outlives a kill.
$targets = @(Get-Process -Id $tree -ErrorAction SilentlyContinue) +
    @(Get-Process | Where-Object { $_.ProcessName -match $leftovers })
foreach ($process in $targets) {
    try { $process.Kill() } catch { }
}
Start-Sleep -Seconds 15
$left = @($targets | Where-Object { try { -not $_.HasExited } catch { $true } })
if ($left.Count -gt 0) {
    try {
        [void](Write-Processes $run.Id "Still running 15 s after the kill: $(($left | ForEach-Object { "$($_.ProcessName) ($($_.Id))" }) -join ', ').")
    } catch {
        Write-Report "Still running 15 s after the kill: $(($left | ForEach-Object Id) -join ', ')"
    }
}
if (Test-Path $report) { Get-Content -Raw $report | Write-Host }
if ($env:GITHUB_STEP_SUMMARY) {
    "### $(Split-Path -Leaf $Script)`n`nThe run did not end within $Minutes minutes: see supervisor.txt in the artifact." |
        Add-Content -Encoding utf8 $env:GITHUB_STEP_SUMMARY
}
exit 1
