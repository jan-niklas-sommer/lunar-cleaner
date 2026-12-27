# Explicit E112 correctness run of the exact coordinator-frozen native test
# executable. No Cargo, no GPU, no profile access, no external tunnel.
param(
 [Parameter(Mandatory=$true)][string]$TestExe,
 [Parameter(Mandatory=$true)][string]$ExpectedSha,
 [Parameter(Mandatory=$true)][string]$Commit,
 [Parameter(Mandatory=$true)][string]$RunDir,
 [ValidateRange(60,10800)][int]$TimeoutSeconds=3600,
 [switch]$BelowNormal
)
$ErrorActionPreference='Stop'
$test='net::sync::e112_test::e112_e90_full'
$exe=(Resolve-Path -LiteralPath $TestExe).Path
if([IO.Path]::GetFileNameWithoutExtension($exe) -eq 'eisplanet'){throw 'Expected isolated native unit test, not the playable binary'}
if($ExpectedSha -notmatch '^[0-9A-Fa-f]{64}$' -or $Commit -notmatch '^[0-9A-Fa-f]{7,40}$'){throw 'Expected exact commit/hash supplied by build coordinator'}
$sha=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
if($sha -ne $ExpectedSha){throw "Frozen test-exe hash mismatch: $sha"}
if(Test-Path -LiteralPath $RunDir){throw 'Evidence directory must be fresh'}
if(Get-Process -Name eisplanet -ErrorAction SilentlyContinue){throw 'A normal/native game process is present; do not start this CPU roundtrip without coordinator release'}
# Test uses include_str!(..balancing.toml), real generated world and owned
# FixtureFile from std::env::temp_dir; a fresh cwd/TEMP/APPDATA isolates it.
$dir=(New-Item -ItemType Directory -Path $RunDir).FullName
$temp=(New-Item -ItemType Directory -Path (Join-Path $dir 'tmp')).FullName
$profile=(New-Item -ItemType Directory -Path (Join-Path $dir 'profile')).FullName
$out=Join-Path $dir 'stdout.private.log';$err=Join-Path $dir 'stderr.private.log'
$keys=@('EISPLANET_E112_FULL_ROUNDTRIP','RUST_LOG','TEMP','TMP','LOCALAPPDATA','APPDATA','BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR')
$keys=@($keys+@(Get-ChildItem Env: |Where-Object{$_.Name -like 'EISPLANET_*' -or $_.Name -like 'LUNEX_*'}|ForEach-Object{$_.Name})|Sort-Object -Unique)
$old=@{};foreach($k in $keys){$old[$k]=[Environment]::GetEnvironmentVariable($k,'Process')}
$proc=$null;$exit=$null;$fail=$null;$actual=[ordered]@{};$peak=0L;$privatePeak=0L;$osPeak=0L;$cpu=0.0;$samples=0;$clock=[Diagnostics.Stopwatch]::StartNew();$priority='Normal';$unchanged=$null
function D([string]$v){[double]::Parse($v,[Globalization.CultureInfo]::InvariantCulture)}
function Clean([string]$v){
 $v=$v -replace [regex]::Escape($dir),'<isolated-review>' -replace [regex]::Escape($exe),'<frozen-test-exe>'
 $v=$v -replace '127\.0\.0\.1:\d+','[LOOPBACK]' -replace '(?<![A-Z0-9])[23456789ABCDEFGHJKMNPQRSTUVWXYZ]{8}(?![A-Z0-9])','[REDACTED TOKEN]'
 $v -replace '(?i)[a-z]:\\users\\[^\\\s]+(?:\\[^:\r\n]+)*','[LOCAL PATH]'
}
try{
 foreach($k in $keys){[Environment]::SetEnvironmentVariable($k,$null,'Process')}
 $env:EISPLANET_E112_FULL_ROUNDTRIP='1';$env:RUST_LOG='info';$env:TEMP=$temp;$env:TMP=$temp;$env:LOCALAPPDATA=$profile;$env:APPDATA=$profile
 $list=& $exe --list 2>&1
 if($LASTEXITCODE -ne 0 -or @($list|Where-Object{$_ -eq "${test}: test"}).Count -ne 1){throw 'Exact single full E112 test is absent from the frozen executable'}
 $proc=Start-Process -FilePath $exe -WorkingDirectory $dir -ArgumentList @($test,'--exact','--ignored','--nocapture','--test-threads=1') -RedirectStandardOutput $out -RedirectStandardError $err -WindowStyle Hidden -PassThru
 if($BelowNormal){try{$proc.PriorityClass='BelowNormal';$priority='BelowNormal'}catch{$priority='Priority request unavailable; actual normal scheduling'}}
 while(!$proc.HasExited){
  Start-Sleep -Milliseconds 1000;$proc.Refresh()
  if(!$proc.HasExited){
   $peak=[math]::Max($peak,$proc.WorkingSet64);$privatePeak=[math]::Max($privatePeak,$proc.PrivateMemorySize64);$osPeak=[math]::Max($osPeak,$proc.PeakWorkingSet64);$cpu=$proc.TotalProcessorTime.TotalSeconds;$samples++
   if(Get-Process -Name eisplanet -ErrorAction SilentlyContinue){throw 'A native game started; releasing CPU by stopping only this runner-owned test process'}
   if($clock.Elapsed.TotalSeconds -ge $TimeoutSeconds){throw 'Bounded E112 regression deadline exceeded'}
  }
 }
 $proc.WaitForExit();$proc.Refresh();$exit=$proc.ExitCode
 try{$cpu=[math]::Max($cpu,$proc.TotalProcessorTime.TotalSeconds);$osPeak=[math]::Max($osPeak,$proc.PeakWorkingSet64)}catch{}
 if($exit -ne 0){throw "Actual E112 test exited $exit"}
 $lines=@(Get-Content -LiteralPath $out -Encoding utf8)
 if(@($lines|Where-Object{$_ -match 'test result: ok\. 1 passed; 0 failed'}).Count -ne 1){throw 'Exactly one passing full E112 test not observed'}
 $init=@($lines|Where-Object{$_ -match 'E112 R2000 complete generated initial-field sums ([0-9.]+)s'})
 $near=@($lines|Where-Object{$_ -match 'E112 FULL R2000.*setup ([0-9.]+)s; validated near-end real TCP join ([0-9.]+)s/(\d+) bytes'})
 $final=@($lines|Where-Object{$_ -match 'E112 FULL final victory: direct ([0-9.]+), capped auto ([0-9.]+), last bonus ([0-9.]+), actual rare auto ([0-9.]+)m'})
 $roundtrip=@($lines|Where-Object{$_ -match 'E112 FULL save ([0-9.]+)s/(\d+) B, load ([0-9.]+)s, won rejoin ([0-9.]+)s/(\d+) bytes'})
 $poll=@($lines|Where-Object{$_ -match 'E112 guest async exact staging polls=(\d+) max_main_poll_ms=([0-9.]+) atomic_install_ms=([0-9.]+) total_s=([0-9.]+)'})
 if($init.Count -ne 1 -or $near.Count -ne 1 -or $final.Count -ne 1 -or $roundtrip.Count -ne 1 -or $poll.Count -ne 2){throw 'Missing unique initial/near/victory/save-load-won-rejoin metrics or exactly two guest async installs'}
 $null=$init[0] -match 'sums ([0-9.]+)s';$actual.initial_exact_field_sums_s=D $Matches[1]
 $null=$near[0] -match 'setup ([0-9.]+)s; validated near-end real TCP join ([0-9.]+)s/(\d+) bytes';$actual.setup_s=D $Matches[1];$actual.near_join_s=D $Matches[2];$actual.near_join_bytes=[long]$Matches[3]
 $null=$final[0] -match 'direct ([0-9.]+), capped auto ([0-9.]+), last bonus ([0-9.]+), actual rare auto ([0-9.]+)m';$actual.direct_money=D $Matches[1];$actual.capped_auto_money=D $Matches[2];$actual.last_bonus=D $Matches[3];$actual.rare_auto_m3=D $Matches[4]
 $null=$roundtrip[0] -match 'save ([0-9.]+)s/(\d+) B, load ([0-9.]+)s, won rejoin ([0-9.]+)s/(\d+) bytes';$actual.save_s=D $Matches[1];$actual.save_bytes=[long]$Matches[2];$actual.load_s=D $Matches[3];$actual.won_rejoin_s=D $Matches[4];$actual.won_rejoin_bytes=[long]$Matches[5]
 $actual.guest_async=@();foreach($i in 0,1){$null=$poll[$i] -match 'polls=(\d+) max_main_poll_ms=([0-9.]+) atomic_install_ms=([0-9.]+) total_s=([0-9.]+)';$v=[ordered]@{phase=@('near-end','won-rejoin')[$i];polls=[long]$Matches[1];max_main_poll_ms=(D $Matches[2]);atomic_install_ms=(D $Matches[3]);total_s=(D $Matches[4])};if($v.polls -lt 1 -or $v.total_s -le 0){throw 'Invalid actual guest staging sample'};$actual.guest_async+=$v}
 # Ordering prevents unrelated poll lines from accidentally matching wrong phase.
 if([array]::IndexOf($lines,$poll[0]) -ge [array]::IndexOf($lines,$near[0]) -or [array]::IndexOf($lines,$poll[1]) -le [array]::IndexOf($lines,$final[0]) -or [array]::IndexOf($lines,$poll[1]) -ge [array]::IndexOf($lines,$roundtrip[0])){throw 'Observed guest poll metrics not ordered relative to actual near-end and won-rejoin gates'}
}catch{$fail=$_.Exception.Message}finally{
 foreach($k in $keys){[Environment]::SetEnvironmentVariable($k,$old[$k],'Process')}
 if($proc -and !$proc.HasExited){try{$proc.Kill();$null=$proc.WaitForExit(7000)}catch{}}
 $unchanged=((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -eq $sha)
 if(!$unchanged -and !$fail){$fail='Frozen test exe changed while running'}
 foreach($raw in @($out,$err)){
  if(Test-Path -LiteralPath $raw){$name=if($raw -eq $out){'stdout.log'}else{'stderr.log'};$clean=Clean ([IO.File]::ReadAllText($raw));[IO.File]::WriteAllText((Join-Path $dir $name),$clean,[Text.UTF8Encoding]::new($false));Remove-Item -LiteralPath $raw}
 }
 $result=[ordered]@{passed=($null -eq $fail);failure=if($fail){Clean $fail}else{$null};commit=$Commit;test_exe_sha256=$sha;frozen_unchanged=$unchanged;test=$test;full_roundtrip=$true;fixture=[ordered]@{radius_m=2000;target_field_area_m2=10000;fields=4842;seed=42;near_completed=4841};process_exit=$exit;elapsed_s=$clock.Elapsed.TotalSeconds;priority=$priority;cpu_s=$cpu;sampled_peak_working_set_bytes=$peak;sampled_peak_private_bytes=$privatePeak;os_peak_working_set_bytes=$osPeak;samples=$samples;actual=$actual;scope='Functional exact native headless unit-test; actual localhost WebSocket, real E97/E101 final heat/account, V4 save/load/rejoin. Guest async poll/install timings are actual internal samples, no uncontended comparative benchmark, no GPU, FPS or 2 physical PC proof.'}
 $json=$result|ConvertTo-Json -Depth 9;[IO.File]::WriteAllText((Join-Path $dir 'result.json'),$json,[Text.UTF8Encoding]::new($false));$json
}
if($fail){exit 1}
