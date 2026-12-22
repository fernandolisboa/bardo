param($Setup,$Harness,[int]$Minutes=22)
$ErrorActionPreference='Continue'
Import-Module "$PSScriptRoot/../windows/Bardo.psm1" -Force
$p=Get-BardoPaths; $h=Join-Path $p.Program 'bardo-e2e.exe'
Install-Bardo $Setup '' "$PWD\install.log" | Out-Null
Copy-Item $Harness $p.Program
$work=Join-Path $env:RUNNER_TEMP w; New-Item -ItemType Directory -Force $work|Out-Null
$end=(Get-Date).AddMinutes($Minutes); $n=0; $bad=0; $cut=0
while((Get-Date) -lt $end){
  $n++
  Stop-BardoAll
  Remove-Item -Recurse -Force $p.Roaming,$p.Local -ErrorAction SilentlyContinue
  Start-BardoWindow|Out-Null
  # As the script: from "the process exists" to a few seconds up.
  Start-Sleep -Milliseconds (Get-Random -Minimum 1000 -Maximum 6000)
  Stop-BardoWindow
  $a=python "$PSScriptRoot/dump.py" first
  Invoke-Harness $h save-keys|Out-Null
  Invoke-Harness $h state|Out-Null
  Invoke-Harness $h agent on|Out-Null
  $pr=Join-Path $p.Projects 'e2e-project'; New-Item -ItemType Directory -Force $pr|Out-Null
  Set-Content (Join-Path $pr 'clip.mp4') x
  $b0=python "$PSScriptRoot/dump.py" before-backup
  $zip=Join-Path $work 'b.zip'
  Invoke-Harness $h backup $zip media|Out-Null
  $b=python "$PSScriptRoot/dump.py" backup
  Start-BardoWindow|Out-Null
  while(@(Get-BardoProcesses Window).Count -lt 1){}
  Start-Sleep -Milliseconds (Get-Random -Minimum 4500 -Maximum 5500)
  Invoke-Harness $h window-lock|Out-Null
  $c0=python "$PSScriptRoot/dump.py" window-open
  Stop-BardoWindow
  $c=python "$PSScriptRoot/dump.py" closed
  Invoke-Harness $h window-lock|Out-Null
  $r=Invoke-Harness $h restore $zip
  $d=python "$PSScriptRoot/dump.py" refused
  if(($a+$b0+$b+$c) -match '"running"'){ $cut++; if($cut -le 3){"~~~ iteration $n left a job running"; $a;$b0;$b;$c0;$c} }
  if(-not $r.started){ $bad++; "=== iteration $n REFUSED $($r|ConvertTo-Json -Compress)"; $a;$b0;$b;$c0;$c;$d; Get-Content (Join-Path $p.Logs 'bardo.log'),(Join-Path $p.Logs 'agent.log') -ErrorAction SilentlyContinue }
  if($n -eq 1){"--- sample"; $a;$b0;$b;$c0;$c;$d; Get-Content (Join-Path $p.Logs 'bardo.log')}
}
"TOTAL iterations=$n refused=$bad left-running=$cut"
Stop-BardoAll
exit 0
