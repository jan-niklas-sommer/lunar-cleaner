# Collect process and adapter observations; never launch/stop the game or touch saves.
[CmdletBinding()]
param(
  [Parameter(Mandatory=$true)][int]$GamePid,
  [Parameter(Mandatory=$true)][string]$Out,
  [string]$ExpectedExe,
  [ValidateRange(1,3600)][int]$Seconds=120,
  [ValidateRange(1,10)][int]$Every=2,
  [ValidateRange(0,15)][int]$GpuIndex=0,
  [switch]$IncludeWddm
)
$ErrorActionPreference='Stop'
if (Test-Path -LiteralPath $Out) {throw 'Collector refuses to overwrite an existing report'}
$proc=Get-Process -Id $GamePid
if ($ExpectedExe) {
  $resolved=(Resolve-Path -LiteralPath $ExpectedExe).Path
  if (!$proc.Path -or ![string]::Equals($resolved,$proc.Path,[StringComparison]::OrdinalIgnoreCase)) {throw 'PID executable does not match -ExpectedExe'}
} elseif ($proc.ProcessName -notlike 'forest_planet*') {throw 'Renamed ForestPlanet benchmark executable requires -ExpectedExe'}
$start=$proc.StartTime
$logical=[Environment]::ProcessorCount
if ($logical -lt 1) {throw 'Logical core count unavailable'}
$clock=[Diagnostics.Stopwatch]::StartNew()
$culture=[Globalization.CultureInfo]::InvariantCulture
function F([object]$v){if ($null -eq $v){return ''};return ([double]$v).ToString('0.###',$culture)}
$writer=[IO.StreamWriter]::new([IO.File]::Open($Out,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::Read))
$nv=Get-Command nvidia-smi.exe -ErrorAction SilentlyContinue
$prevCpu=$null; $prevTime=$null
try {
 $writer.WriteLine('utc,elapsed_s,pid,logical_cores,process_cpu_pct_machine,process_cpu_core_equiv,working_mib,private_mib,gpu_global_pct,gpu_global_memory_pct,gpu_global_used_mib,gpu_global_total_mib,gpu_process_dedicated_mib,gpu_process_shared_mib,gpu_process_engine_max_pct')
 while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
   $p=Get-Process -Id $GamePid -ErrorAction SilentlyContinue
   if (!$p -or $p.StartTime -ne $start) {break}
   $s=$clock.Elapsed.TotalSeconds; $utc=[DateTime]::UtcNow.ToString('o'); $cpu=$p.TotalProcessorTime.TotalSeconds
   $cores=$null; if ($null -ne $prevCpu -and $s -gt $prevTime -and $cpu -ge $prevCpu) {$cores=($cpu-$prevCpu)/($s-$prevTime)}
   $prevTime=$s; $prevCpu=$cpu
   $cpuPct=$null; if ($null -ne $cores){$cpuPct=100*$cores/$logical}
   $gu=$gm=$used=$total=$dedicated=$shared=$engine=$null
   if ($nv) {
      # nvidia-smi is adapter-wide, NOT game-process GPU utilization.
      try {
        $line=@(& $nv.Source '-i' $GpuIndex '--query-gpu=utilization.gpu,utilization.memory,memory.used,memory.total' '--format=csv,noheader,nounits' 2>$null)
        if ($LASTEXITCODE -eq 0 -and $line.Count -eq 1){
          $vals=$line[0].Split(',').Trim(); if($vals.Count -eq 4){
             $parsed=@(foreach($v in $vals){if($v -match '^\d+(\.\d+)?$'){[double]::Parse($v,$culture)}else{$null}})
             if($parsed.Count -eq 4){$gu,$gm,$used,$total=$parsed}
          }
        }
      } catch { }
   }
   # Optional, more expensive, and may be denied by WDDM/CIM. Leave blank, not 0.
   if ($IncludeWddm) {
     try {
        $pattern="pid_${GamePid}_*"
        $mem=@(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -ErrorAction Stop | Where-Object {$_.Name -like $pattern})
        if ($mem.Count -gt 0){
          # Sum distinct adapter memory rows, don't infer the memory from global use.
          $dedicated=($mem | Measure-Object DedicatedUsage -Sum).Sum / 1MB
          $shared=($mem | Measure-Object SharedUsage -Sum).Sum / 1MB
        }
        $eng=@(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -ErrorAction Stop | Where-Object {$_.Name -like $pattern})
        if ($eng.Count -gt 0){$engine=($eng | Measure-Object UtilizationPercentage -Maximum).Maximum}
     } catch { }
   }
   $line=@($utc,(F $s),$GamePid,$logical,(F $cpuPct),(F $cores),(F ($p.WorkingSet64/1MB)),(F ($p.PrivateMemorySize64/1MB)),(F $gu),(F $gm),(F $used),(F $total),(F $dedicated),(F $shared),(F $engine)) -join ','
   $writer.WriteLine($line); $writer.Flush()
   $sleep=$Every-($clock.Elapsed.TotalSeconds-$s); if($sleep -gt 0){Start-Sleep -Milliseconds ([int](1000*$sleep))}
 }
} finally { $writer.Dispose() }

