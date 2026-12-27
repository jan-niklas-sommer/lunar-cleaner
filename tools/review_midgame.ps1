# E112 native, process-local Solo benchmark. No live slot or source build.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha,
    [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{7,40}$')][string]$Commit,
    [Parameter(Mandatory)][string]$RunDir,
    [ValidateRange(60,300)][int]$TimeoutSeconds=180
)
$ErrorActionPreference='Stop'
$exePath=(Resolve-Path -LiteralPath $Exe).Path
if ([IO.Path]::GetFileName($exePath) -ne 'eisplanet.exe') { throw 'Expected frozen eisplanet.exe' }
$gameDir=Split-Path -Parent $exePath
$balance=Join-Path $gameDir 'assets\balancing.toml'
$hash=(Get-FileHash -LiteralPath $exePath -Algorithm SHA256).Hash
if ($hash -ne $ExpectedSha) { throw 'Frozen EXE hash mismatch' }
$balanceHash=(Get-FileHash -LiteralPath $balance -Algorithm SHA256).Hash
if (@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue).Count) { throw 'Game already running; not disturbing it' }
if (Test-Path -LiteralPath $RunDir) { throw 'Fresh evidence directory required' }
$root=(New-Item -ItemType Directory -Path $RunDir).FullName
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
$roaming=(New-Item -ItemType Directory -Path (Join-Path $root 'appdata')).FullName
$local=(New-Item -ItemType Directory -Path (Join-Path $root 'localappdata')).FullName
$evidence=(New-Item -ItemType Directory -Path (Join-Path $root 'evidence')).FullName
$stdout=Join-Path $root 'game.out'
$stderr=Join-Path $root 'game.err'
$keys=@(Get-ChildItem Env: | Where-Object Name -Match '^(EISPLANET_|LUNEX_)' | ForEach-Object Name)
$envMap=@{APPDATA=$roaming;LOCALAPPDATA=$local;XDG_DATA_HOME=$local;EISPLANET_TEST_WORLD=$root;BEVY_ASSET_ROOT=$gameDir;NO_COLOR='1';RUST_LOG='info';EISPLANET_VOLUME='1';EISPLANET_REVIEW_CASE='volume:midgame';EISPLANET_MIDGAME_REVIEW_DIR=$evidence;EISPLANET_REVIEW_SIZE='1280x720'}
$saved=@{}
foreach ($k in @($keys + @($envMap.Keys) | Sort-Object -Unique)) { $saved[$k]=[Environment]::GetEnvironmentVariable($k,'Process') }
$proc=$null
try {
    foreach ($k in $keys) { [Environment]::SetEnvironmentVariable($k,$null,'Process') }
    foreach ($k in $envMap.Keys) { [Environment]::SetEnvironmentVariable($k,$envMap[$k],'Process') }
    $proc=Start-Process -FilePath $exePath -ArgumentList @('--solo','--volume') -WorkingDirectory $gameDir -WindowStyle Hidden -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
} finally {
    foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k,$saved[$k],'Process') }
}
$timer=[Diagnostics.Stopwatch]::StartNew()
$samples=[Collections.Generic.List[object]]::new()
$problem=$null
$id=$proc.Id
$started=$proc.StartTime.ToUniversalTime().Ticks
try {
    while (-not $proc.HasExited) {
        $proc.Refresh()
        if ($proc.HasExited) { break }
        try {
            $samples.Add([pscustomobject]@{elapsed_s=$timer.Elapsed.TotalSeconds;cpu_s=$proc.TotalProcessorTime.TotalSeconds;working_set_bytes=$proc.WorkingSet64;private_bytes=$proc.PrivateMemorySize64})
        } catch { if (-not $proc.HasExited) { throw } }
        foreach ($other in @(Get-Process -Name eisplanet -ErrorAction SilentlyContinue)) {
            if ($other.Id -eq $id) {
                try { if ($other.StartTime.ToUniversalTime().Ticks -eq $started) { continue } } catch { continue }
            }
            if (-not $other.HasExited) { throw "Another game process detected PID $($other.Id); stopping only review PID $id" }
        }
        if ($timer.Elapsed.TotalSeconds -ge $TimeoutSeconds) { throw "Review process timeout ${TimeoutSeconds}s" }
        Start-Sleep -Milliseconds 500
    }
} catch { $problem=$_.Exception.Message }
finally {
    if (-not $proc.HasExited) { $proc.Kill() }
    $proc.WaitForExit()
    $timer.Stop()
}
$exitCode=$proc.ExitCode
$samples | Export-Csv -NoTypeInformation -Encoding utf8 -LiteralPath (Join-Path $root 'process.csv')
$marks=@(Get-Content -LiteralPath $stdout,$stderr | Select-String -Pattern 'E112_MIDGAME_' | ForEach-Object Line)
$marks | Set-Content -LiteralPath (Join-Path $root 'midgame.log') -Encoding utf8
$paths=@('view-start.png','view-baseline.png','view-midgame.png','view-reloaded.png','midgame.eisplanet')
$artifactResults=@(foreach ($name in $paths) {
    $p=Join-Path $evidence $name
    if (Test-Path -LiteralPath $p) {
        $item=Get-Item -LiteralPath $p
        $valid=$item.Length -gt 1024
        if ($name.EndsWith('.png')) {
            $f=[IO.File]::OpenRead($p)
            try {
                $h=[byte[]]::new(24);$read=$f.Read($h,0,24)
                $width=if($read -eq 24){[int]($h[16]*16777216+$h[17]*65536+$h[18]*256+$h[19])}else{0}
                $height=if($read -eq 24){[int]($h[20]*16777216+$h[21]*65536+$h[22]*256+$h[23])}else{0}
                $valid=$valid -and $read -eq 24 -and $h[0] -eq 137 -and $h[1] -eq 80 -and $width -eq 1280 -and $height -eq 720
            } finally { $f.Dispose() }
        }
        if ($name.EndsWith('.eisplanet')) {
            $f=[IO.File]::OpenRead($p)
            try {
                $h=[byte[]]::new(28);$read=$f.Read($h,0,28)
                $valid=$valid -and $read -eq 28 -and [Text.Encoding]::ASCII.GetString($h,0,8) -eq 'EISTEST1' -and [BitConverter]::ToUInt32($h,8) -eq 4 -and [BitConverter]::ToUInt64($h,12) -eq ($f.Length-28)
            } finally { $f.Dispose() }
        }
        [pscustomobject]@{name=$name;bytes=$item.Length;sha256=(Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash;valid=$valid}
    } else { [pscustomobject]@{name=$name;bytes=0;sha256=$null;valid=$false} }
})
$unchanged=((Get-FileHash -LiteralPath $exePath -Algorithm SHA256).Hash -eq $hash) -and ((Get-FileHash -LiteralPath $balance -Algorithm SHA256).Hash -eq $balanceHash)
$success=$null -eq $problem -and $exitCode -eq 0 -and $unchanged -and $samples.Count -gt 1 -and @($marks | Where-Object {$_ -match 'E112_MIDGAME_NATIVE_COMPLETE'}).Count -eq 1 -and @($marks | Where-Object {$_ -match 'E112_MIDGAME_FAILED'}).Count -eq 0 -and @($artifactResults | Where-Object {-not $_.valid}).Count -eq 0
$result=[ordered]@{
    commit=$Commit;exe_sha256=$hash;balance_sha256=$balanceHash;hashes_unchanged=$unchanged;success=$success;error=$problem;exit_code=$exitCode
    elapsed_process_s=$timer.Elapsed.TotalSeconds;sample_interval_ms=500;process_samples=$samples.Count
    sampled_peak_working_set_bytes=($samples | Measure-Object working_set_bytes -Maximum).Maximum
    sampled_peak_private_bytes=($samples | Measure-Object private_bytes -Maximum).Maximum
    sampled_max_total_cpu_s=($samples | Measure-Object cpu_s -Maximum).Maximum
    network='not measured: local Solo';test_save_envelope='EISTEST1 V4';artifacts=$artifactResults
}
$result | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $root 'result.json') -Encoding utf8
$result | ConvertTo-Json -Depth 6
if (-not $success) { throw "Actual native midgame acceptance failed; evidence retained in $root" }
