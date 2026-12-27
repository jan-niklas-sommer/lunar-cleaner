# Explicit parallel low-resolution TECHNICAL smoke, E112.
# Never a replacement for sequential native 720p/wide visual or audio/Koop QA.
[CmdletBinding(DefaultParameterSetName='Run')]
param(
 [Parameter(Mandatory,ParameterSetName='Run')][string]$Exe,
 [Parameter(Mandatory,ParameterSetName='Run')][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha,
 [Parameter(Mandatory,ParameterSetName='Run')][string]$RunDir,
 [Parameter(ParameterSetName='Run')][ValidatePattern('^[0-9A-Fa-f]{7,64}$|^unlabelled$')][string]$Commit='unlabelled',
 [Parameter(ParameterSetName='Run')][ValidateSet('960x540','800x480','640x480')][string]$Size='960x540',
 [Parameter(ParameterSetName='Run')][Alias('Parallel')][ValidateRange(1,2)][int]$Concurrency=2,
 [Parameter(ParameterSetName='Run')][ValidateSet('scanner','grove','biome-highland','biome-coast','biome-dry','biome-volcanic','biome-mushroom','mixed','flight','machines','utility')][string[]]$Cases=@('scanner','grove','biome-highland','mixed','flight','machines'),
 [Parameter(ParameterSetName='Run')][ValidateRange(30,180)][int]$TimeoutSeconds=100,
 [Parameter(ParameterSetName='Run')][ValidateRange(4000,6400)][int]$MaxVramMiB=6400,
 [Parameter(ParameterSetName='Run')][ValidateRange(6144,16384)][int]$MinFreeRamMiB=6144,
 [Parameter(Mandatory,ParameterSetName='SelfTest')][switch]$SelfTest
)
$ErrorActionPreference='Stop'
$Seed='42'
$LaunchVramReserve=1800 # conservative additional initial allowance, not a measured per-scene claim
$LaunchRamReserve=2048
$Scene=[ordered]@{
 scanner='volume:scanner';grove='volume:grove';'biome-highland'='volume:biome:hochgebirge';'biome-coast'='volume:biome:kuesteninseln';'biome-dry'='volume:biome:trockenland';'biome-volcanic'='volume:biome:vulkanregion';'biome-mushroom'='volume:biome:pilzwald';mixed='volume:mixed';flight='volume:flight';machines='volume:machines';utility='volume:utility'
}
function Last([string[]]$Lines,[string]$Pattern) { return [string]($Lines|Where-Object {$_ -match $Pattern}|Select-Object -Last 1) }
function Num([string]$Line,[string]$Key) {
 $m=[regex]::Match($Line,('(?:^|\s)'+[regex]::Escape($Key)+'=(-?[0-9]+(?:\.[0-9]+)?)(?![0-9.])'))
 if(!$m.Success){return $null}
 return [double]::Parse($m.Groups[1].Value,[Globalization.CultureInfo]::InvariantCulture)
}
function Numbers([string]$Line,[string[]]$Keys) {
 $o=[ordered]@{};foreach($k in $Keys){$n=Num $Line $k;if($null-eq $n -or ![double]::IsFinite($n)){return $null};$o[$k]=$n};return $o
}
function NatureReleased([string]$line) { return ($line -match 'stage=Released' -and $line -match 'expected_match=true' -and $line -match 'ground_delta_m=0\.000000000' -and $line -match 'mesh_parts=[1-9][0-9]*' -and $line -match 'inherited_visible=true') }
function Mechanical([string]$Case,[string[]]$Lines) {
 $proof=[ordered]@{ok=$false;why='missing or failed case-specific actual conditions';seed_observed=$false;seed_note='';metrics=$null;evidence=@()}
 if($Case -in 'machines','utility') {
  $seedLine=Last $Lines 'REVIEW E109 explicit isolated seed=42(?:\D|$)';$proof.seed_observed=!!$seedLine
  $success=Last $Lines ('REVIEW E109 '+$Case.ToUpperInvariant()+' success')
  if($Case-eq 'machines') {
   $h=Last $Lines 'REVIEW E109 HOST full-load';$a=Last $Lines 'REVIEW E109 HELPER actual working'
   $hm=Numbers $h @('speed','moved','signed','closest_trench','travel','work_move_ticks','paid_age_ticks','fuel','partner_direct')
   $am=Numbers $a @('speed','travel','work_move_ticks','paid_age_ticks','paid_direct')
   $proof.metrics=[ordered]@{host=$hm;helper=$am}
   $proof.ok=($proof.seed_observed -and $success -and $hm -and $am -and $hm.speed-gt .3 -and $hm.moved-gt 12 -and $hm.signed-gt 12 -and $hm.closest_trench-lt 1 -and $hm.travel-gt 12 -and $hm.work_move_ticks-gt 0 -and $hm.paid_age_ticks-le 6 -and $hm.fuel-gt 0 -and $hm.partner_direct-gt 0 -and $h-match 'ground=true' -and [math]::Abs($am.speed)-gt .3 -and $am.travel-gt .15 -and $am.work_move_ticks-gt 0 -and $am.paid_age_ticks-le 6 -and $am.paid_direct-gt 0 -and $a-match 'grounded=true')
   $proof.evidence=@($seedLine,$h,$a,$success);$proof.seed_note='actual E109 seed marker'
  } else {
   $line=Last $Lines 'REVIEW E109 UTILITY real buildings=';$fundLine=Last $Lines 'REVIEW E109 local gas field=.*revealed';$ordinary=Last $Lines 'REVIEW E109 ordinary utility start wallet='
   $m=Numbers $line @('buildings','storage_kWh','supports','depression','max_bed_gap');$f=Numbers $fundLine @('funds_earned','required')
   $proof.metrics=[ordered]@{utility=$m;funds=$f}
   $proof.ok=($proof.seed_observed -and $success -and $ordinary -and $m -and $f -and $f.funds_earned-ge $f.required -and $m.buildings-eq 4 -and $m.storage_kWh-gt 0 -and $m.supports-ge 3 -and $m.depression-gt .025 -and $m.max_bed_gap-le .12)
   $proof.evidence=@($seedLine,$ordinary,$fundLine,$line,$success);$proof.seed_note='actual E109 seed marker'
  }
 } elseif($Case-eq 'mixed') {
  $plan0=Last $Lines 'REVIEW MIX PLAN i=0 ';$plan1=Last $Lines 'REVIEW MIX PLAN i=1 '
  $a=Last $Lines 'REVIEW MIX ACTUAL frame=\d+ i=0 ';$b=Last $Lines 'REVIEW MIX ACTUAL frame=\d+ i=1 '
  $edge=Last $Lines 'REVIEW MIX EDGE';$last=Last $Lines 'REVIEW MIX FRAME';$finish=Last $Lines 'REVIEW: case=volume:mixed\s'
  $e=Numbers $edge @('a','b','boundary_width_m','boundary_l1','max_sample_l1');$m=Numbers $last @('removed_m3','earned')
  $release=($a -match 'stage=Released.*match=true.*ground_delta_m=0\.000000000.*mesh_parts=[1-9][0-9]*.*visible=true' -and $b -match 'stage=Released.*match=true.*ground_delta_m=0\.000000000.*mesh_parts=[1-9][0-9]*.*visible=true')
  $proof.ok=($plan0 -and $plan1 -and $finish -and $e -and $m -and $e.a-ne $e.b -and $e.boundary_width_m-gt 0 -and $e.boundary_width_m-lt .001 -and $e.boundary_l1-lt .005 -and $e.max_sample_l1-lt .2 -and $m.removed_m3-gt 0 -and $m.earned-gt 0 -and $release)
  $proof.seed_note='seed42 sent to actual fixed-seed mixed fixture; this fixture version does not emit a separate observed seed line'
  $proof.metrics=[ordered]@{edge=$e;volume=$m};$proof.evidence=@($plan0,$plan1,$edge,$a,$b,$last)
 } else {
  $plan=Last $Lines 'REVIEW VOLUME PLAN seed=42(?:\D|$)';$proof.seed_observed=!!$plan
  $last=Last $Lines 'REVIEW VOLUME frame=';$done=Last $Lines ('REVIEW: case='+[regex]::Escape($Scene[$Case])+'\s')
  $heat=Numbers $last @('actual_removed_m3','earned','scanner_level','exact_visible','exact_changed_visible')
  $baseOk=($proof.seed_observed -and $done -and $heat -and $heat.actual_removed_m3-gt 0 -and $heat.earned-gt 0 -and $heat.exact_visible-gt 0 -and $heat.exact_changed_visible-gt 0)
  $proof.seed_note='actual volume plan seed marker';$proof.evidence=@($plan,$last);$proof.metrics=$heat
  switch($Case){
   'scanner' {$proof.ok=($baseOk -and $heat.scanner_level-eq 4 -and $last -match 'scanner_actual=Some\(Reading' -and $last -match 'nearby_samples: [1-9][0-9]*')}
   'flight' {$comp=Last $Lines 'REVIEW VOLUME COMPOSITION.*flight_eye=';$proof.evidence+=@($comp);$proof.ok=($baseOk -and !!$comp)}
   default {$grove=Last $Lines 'REVIEW VOLUME GROVE frame=';$proof.evidence+=@($grove);$proof.ok=($baseOk -and (NatureReleased $grove));if($Case.StartsWith('biome-')){$wanted=$Scene[$Case].Split(':')[-1];$proof.ok=($proof.ok -and $plan -match ('biome='+[regex]::Escape($wanted)+'\s+actual='+[regex]::Escape($wanted)+'\s'))}}
  }
 }
 $proof.ok=[bool]$proof.ok
 if($proof.ok){$proof.why='actual mechanical review conditions met (not visual acceptance)'}
 return $proof
}
function HasRoom($r) { return ($r.used_mib+$LaunchVramReserve-le $MaxVramMiB -and $r.free_ram_mib-$LaunchRamReserve-ge $MinFreeRamMiB) }
function Pressured($r) { return ($r.used_mib-gt $MaxVramMiB -or $r.free_ram_mib-lt $MinFreeRamMiB) }
if($SelfTest){
 # Parser/budget stubs only. No GPU or game process, no claim of gameplay.
 $good=@('REVIEW VOLUME PLAN seed=42 biome=nadelwald actual=nadelwald center_hex=1','REVIEW VOLUME frame=720 actual_removed_m3=2.5 earned=42.0 scanner_level=4 scanner_actual=Some(Reading { nearby_samples: 25 }) exact_visible=64 exact_changed_visible=2/3','REVIEW: case=volume:scanner frames=720')
 if(!(Mechanical 'scanner' $good).ok -or (Mechanical 'scanner' $good[0..1]).ok -or (Mechanical 'scanner' ($good -replace 'nearby_samples: 25','nearby_samples: 0')).ok){throw 'scanner parser regression'}
 $bad=@($good[0],$good[1],'REVIEW VOLUME GROVE frame=720 stage=Released expected_match=true ground_delta_m=0.000000000 mesh_parts=1 inherited_visible=false','REVIEW: case=volume:grove frames=720')
 if((Mechanical 'grove' $bad).ok -or !(Mechanical 'grove' ($bad -replace 'inherited_visible=false','inherited_visible=true')).ok){throw 'grove visibility parser regression'}
 if((Num 'speed=6.430m/s closest_trench=0.019m' 'speed')-ne 6.43 -or (Num 'speed=6.430m/s closest_trench=0.019m' 'closest_trench')-ne .019){throw 'numeric units parser regression'}
 if(!(HasRoom @{used_mib=2000;free_ram_mib=10000}) -or (HasRoom @{used_mib=6100;free_ram_mib=10000}) -or !(Pressured @{used_mib=6401;free_ram_mib=15000}) -or !(Pressured @{used_mib=3000;free_ram_mib=4000})){throw 'resource gating regression'}
 'Parallel smoke parser/budget self-test PASS (synthetic inputs, no GPU/game).';return
}
if(!$IsWindows){throw 'Native Windows smoke only.'}
$binary=(Resolve-Path -LiteralPath $Exe).Path;$game=[IO.Path]::GetDirectoryName($binary)
$files=@($binary,(Join-Path $game 'assets\balancing.toml'),(Join-Path $game 'assets\nature\manifest.toml'),(Join-Path $game 'assets\shaders\ice_layers.wesl'))
$hash=@($files|ForEach-Object{(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash})
if($hash[0]-ne $ExpectedSha){throw 'Frozen EXE SHA mismatch.'}
$root=[IO.Path]::GetFullPath($RunDir)
if(Test-Path -LiteralPath $root){throw 'RunDir must be fresh. No prior evidence or save overwritten.'}
$parent=Get-Item -LiteralPath ([IO.Path]::GetDirectoryName($root))
while($null-ne $parent){if($parent.Attributes-band [IO.FileAttributes]::ReparsePoint){throw 'RunDir parent redirects through reparse point.'};$parent=$parent.Parent}
$processNames=@('eisplanet',[IO.Path]::GetFileNameWithoutExtension($binary))|Sort-Object -Unique
$active=[Collections.Generic.List[object]]::new()
function Foreign { $owned=@($active|ForEach-Object{$_.process.Id});return @(Get-Process -Name $processNames -ErrorAction SilentlyContinue|Where-Object{$_.Id-notin $owned}) }
if(@(Foreign).Count){throw 'Another game is already running; technical smoke deferred without touching it.'}
$nv=(Get-Command nvidia-smi.exe -CommandType Application -ErrorAction Stop).Source
function Resources {
 # Explicit own short-lived query, no GPU test launch or modification.
 $si=[Diagnostics.ProcessStartInfo]::new();$si.FileName=$nv;$si.UseShellExecute=$false;$si.CreateNoWindow=$true;$si.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden;$si.RedirectStandardOutput=$true;$si.RedirectStandardError=$true
 $si.ArgumentList.Add('--query-gpu=index,name,memory.used,memory.total');$si.ArgumentList.Add('--format=csv,noheader,nounits')
 $p=[Diagnostics.Process]::Start($si)
 try{$out=$p.StandardOutput.ReadToEndAsync();$err=$p.StandardError.ReadToEndAsync();if(!$p.WaitForExit(3000)){$p.Kill();$p.WaitForExit(1500)|Out-Null;throw 'NVIDIA monitor timed out'};if($p.ExitCode-ne 0){throw 'NVIDIA monitor failed'};$rows=@($out.GetAwaiter().GetResult().Split("`n")|Where-Object{$_ -match 'RTX\s+2070\s+SUPER'});if($rows.Count-ne 1){throw 'Expected one actual RTX 2070 SUPER; do not guess GPU memory.'};$a=$rows[0].Split(',')|ForEach-Object{$_.Trim()};$used=[int]$a[2];$total=[int]$a[3];if($total-lt 7800 -or $total-gt 8600){throw 'Unexpected NVIDIA VRAM capacity'};$index=[int]$a[0];$name=$a[1]}finally{$p.Dispose()}
 $mem=Get-CimInstance -ClassName Win32_OperatingSystem -OperationTimeoutSec 4
 if($null-eq $mem.FreePhysicalMemory -or $null-eq $mem.TotalVisibleMemorySize){throw 'RAM monitor missing'}
 return [ordered]@{gpu_index=$index;gpu_name=$name;used_mib=$used;total_mib=$total;free_ram_mib=[math]::Floor($mem.FreePhysicalMemory/1024);total_ram_mib=[math]::Floor($mem.TotalVisibleMemorySize/1024)}
}
$baseline=Resources
if(!(HasRoom $baseline)){throw "Insufficient launch headroom (VRAM $($baseline.used_mib) MiB, RAM free $($baseline.free_ram_mib) MiB)."}
[IO.Directory]::CreateDirectory($root)|Out-Null
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
$clock=[Diagnostics.Stopwatch]::StartNew();$summary=[ordered]@{commit=$Commit;exe_sha256=$hash[0];balancing_sha256=$hash[1];nature_sha256=$hash[2];shader_sha256=$hash[3];seed_requested=$Seed;size=$Size;concurrency_requested=$Concurrency;gpu_baseline=$baseline;limits=[ordered]@{max_vram_mib=$MaxVramMiB;min_free_ram_mib=$MinFreeRamMiB;launch_vram_reserve_mib=$LaunchVramReserve;launch_ram_reserve_mib=$LaunchRamReserve};peak_concurrency=0;peak_observed_vram_mib=$baseline.used_mib;min_observed_ram_free_mib=$baseline.free_ram_mib;concurrency_reduced=$false;user_game_appeared=$false;resource_samples=@();runs=@();not_run=@();frozen_unchanged=$null;all_cases_passed=$false;batch_wall_s=$null;fatal=$null;note='Concurrent low-resolution technical smoke only. Wall durations and sampled VRAM/RAM under concurrent load are not comparative FPS, visual/audio, A/B or Koop acceptance. Review fixtures use isolated accelerated real heat/ledger, not human progression.'}
function Save { $summary|ConvertTo-Json -Depth 12|Set-Content -LiteralPath (Join-Path $root 'results.json') -Encoding utf8 }
function Clean([string[]]$lines) { return @($lines|Where-Object{$_}|ForEach-Object{$_ -replace [regex]::Escape($game),'<frozen-game>' -replace [regex]::Escape($root),'<review-root>' -replace '(?i)[a-z]:\\users\\[^\\\s]+','<user-home>'}) }
function Png([string]$path) {
 if(!(Test-Path -LiteralPath $path -PathType Leaf)){return $null}
 $f=[IO.File]::OpenRead($path);try{$b=[byte[]]::new(33);$n=$f.Read($b,0,33);if($n-ne 33 -or $f.Length-lt 1024 -or [Convert]::ToHexString([byte[]]$b[0..7])-ne '89504E470D0A1A0A' -or [Text.Encoding]::ASCII.GetString($b,12,4)-ne 'IHDR'){return $null};$w=([int]$b[16]-shl 24)+([int]$b[17]-shl 16)+([int]$b[18]-shl 8)+[int]$b[19];$h=([int]$b[20]-shl 24)+([int]$b[21]-shl 16)+([int]$b[22]-shl 8)+[int]$b[23]}finally{$f.Dispose()}
 return [ordered]@{size="${w}x${h}";sha256=(Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash;bytes=(Get-Item -LiteralPath $path).Length}
}
function StopOwned($run,[string]$reason){
 $run.stop=$reason
 if(!$run.process.HasExited){try{[void]$run.process.CloseMainWindow();if(!$run.process.WaitForExit(1800)){$run.process.Kill();[void]$run.process.WaitForExit(3500)}}catch{}}
}
function Launch($item){
 $case=$item.case;$attempt=$item.attempt;$dir=Join-Path $root ("$case-attempt-$attempt");[IO.Directory]::CreateDirectory($dir)|Out-Null
 $profile=Join-Path $dir 'profile';$prefs=Join-Path $profile 'Eisplanet';[IO.Directory]::CreateDirectory($prefs)|Out-Null
 [IO.File]::WriteAllText((Join-Path $prefs 'einstellungen.toml'),'master = 0.0',[Text.UTF8Encoding]::new($false))
 $png=Join-Path $dir 'view.png';$out=Join-Path $dir 'stdout.log';$err=Join-Path $dir 'stderr.log';$si=[Diagnostics.ProcessStartInfo]::new()
 $si.FileName=$binary;$si.WorkingDirectory=$game;$si.UseShellExecute=$false;$si.CreateNoWindow=$true;$si.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden;$si.RedirectStandardOutput=$true;$si.RedirectStandardError=$true
 $si.ArgumentList.Add('--solo');$si.ArgumentList.Add('--volume')
 foreach($k in @($si.Environment.Keys)){if($k -like 'EISPLANET_*' -or $k -like 'LUNEX_*' -or $k -in 'BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG') {[void]$si.Environment.Remove($k)}}
 $si.Environment['LOCALAPPDATA']=$profile;$si.Environment['APPDATA']=$profile;$si.Environment['XDG_DATA_HOME']=$profile;$si.Environment['EISPLANET_TEST_WORLD']=$root;$si.Environment['BEVY_ASSET_ROOT']=$game;$si.Environment['RUST_LOG']='info';$si.Environment['EISPLANET_VOLUME']='1';$si.Environment['EISPLANET_REVIEW_CASE']=$Scene[$case];$si.Environment['EISPLANET_REVIEW_PNG']=$png;$si.Environment['EISPLANET_REVIEW_SIZE']=$Size;$si.Environment['EISPLANET_REVIEW_SEED']=$Seed;$si.Environment['EISPLANET_REVIEW_FRAMES']=$(if($case-in 'machines','utility'){'6000'}else{'720'});$si.Environment['VK_LOADER_LAYERS_DISABLE']='~implicit~'
 $fs1=$null;$fs2=$null;$p=$null
 try {
  $fs1=[IO.File]::Open($out,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::Read);$fs2=[IO.File]::Open($err,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::Read)
  $p=[Diagnostics.Process]::Start($si);$t1=$p.StandardOutput.BaseStream.CopyToAsync($fs1);$t2=$p.StandardError.BaseStream.CopyToAsync($fs2)
  return [pscustomobject]@{case=$case;attempt=$attempt;dir=$dir;png=$png;stdout=$out;stderr=$err;process=$p;outstream=$fs1;errstream=$fs2;tasks=[Threading.Tasks.Task[]]@($t1,$t2);start=[Diagnostics.Stopwatch]::StartNew();stop=$null}
 }catch{
  if($p){if(!$p.HasExited){$p.Kill();[void]$p.WaitForExit(3500)};$p.Dispose()};if($fs1){$fs1.Dispose()};if($fs2){$fs2.Dispose()};throw
 }
}
function Finish($run){
 $drainOk=$false;try{$drainOk=[Threading.Tasks.Task]::WaitAll($run.tasks,3500)}catch{}finally{$run.outstream.Dispose();$run.errstream.Dispose()}
 $exit=if($run.process.HasExited){$run.process.ExitCode}else{-1};$run.process.Dispose();$run.start.Stop()
 $lines=@();foreach($file in $run.stdout,$run.stderr){if(Test-Path -LiteralPath $file){$lines+=@(Get-Content -LiteralPath $file)}}
 $errors=@(Clean @($lines|Where-Object{$_ -match '(?i)\bERROR\b|panicked at|DeviceLost|shader.*(failed|invalid|error)|validation error|REVIEW (VOLUME|MIX|E109).*failed|UI review timed out'}|Select-Object -First 30))
 $proof=Mechanical $run.case $lines;$images=[ordered]@{main=Png $run.png}
 if($run.case-eq 'machines'){$images.helper=Png (Join-Path $run.dir 'view-helper.png')}elseif($run.case-eq 'utility'){$images.power=Png (Join-Path $run.dir 'view-power.png')}
 $pngOk=$true;foreach($img in $images.Values){if(!$img -or $img.size-ne $Size){$pngOk=$false}}
 $ok=(!$run.stop -and $exit-eq 0 -and $drainOk -and !$errors.Count -and $proof.ok -and $pngOk)
 $row=[ordered]@{case=$run.case;attempt=$run.attempt;status=$(if($ok){'technical-pass'}elseif($run.stop){$run.stop}else{'technical-fail'});exit=$exit;duration_s=[math]::Round($run.start.Elapsed.TotalSeconds,2);duration_not_performance_acceptance=$true;logs_drained=$drainOk;mechanical_ok=$proof.ok;mechanical_note=$proof.why;seed_observed=$proof.seed_observed;seed_note=$proof.seed_note;metrics=$proof.metrics;pngs=$images;png_dimensions_ok=$pngOk;errors=$errors;evidence=@(Clean $proof.evidence)}
 $summary.runs+=@($row);Save;Write-Host ("$($run.case) attempt $($run.attempt): $($row.status), exit=$exit, exact_png=$pngOk")
 return $row
}
$queue=[Collections.Generic.Queue[object]]::new();foreach($c in ($Cases|Select-Object -Unique)){$queue.Enqueue(@{case=$c;attempt=1})}
$limit=$Concurrency;$passed=[Collections.Generic.HashSet[string]]::new();$idleSince=$null;$fatal=$null;$lastLaunch=$null
Save
try {
 while($queue.Count-gt 0 -or $active.Count-gt 0){
  # Reap finished handles before detecting any new external game process.
  foreach($run in @($active.ToArray())) {
   if($run.process.HasExited){$row=Finish $run;[void]$active.Remove($run);if($row.status-eq 'technical-pass'){[void]$passed.Add($run.case)}}
  }
  if(@(Foreign).Count){$summary.user_game_appeared=$true;foreach($run in @($active.ToArray())){StopOwned $run 'stopped-user-game'};break}
  $r=Resources
  $summary.resource_samples+=@([ordered]@{elapsed_s=[math]::Round($clock.Elapsed.TotalSeconds,2);vram_used_mib=$r.used_mib;ram_free_mib=$r.free_ram_mib;active=$active.Count})
  $summary.peak_observed_vram_mib=[math]::Max($summary.peak_observed_vram_mib,$r.used_mib);$summary.min_observed_ram_free_mib=[math]::Min($summary.min_observed_ram_free_mib,$r.free_ram_mib)
  foreach($run in @($active.ToArray())){if($run.start.Elapsed.TotalSeconds-gt $TimeoutSeconds){StopOwned $run 'timeout'}}
  if((Pressured $r)-and $active.Count-gt 0){
   $summary.concurrency_reduced=$true;$limit=1
   $newest=$active[$active.Count-1];$canRetry=($active.Count-gt 1 -and $newest.attempt-eq 1)
   StopOwned $newest 'stopped-resource-pressure'
   if($canRetry){$queue.Enqueue(@{case=$newest.case;attempt=2})}
   Save;Start-Sleep -Milliseconds 500;continue
  }
  $warm=($null-eq $lastLaunch -or $lastLaunch.Elapsed.TotalSeconds-ge 2)
  if($queue.Count-gt 0 -and $active.Count-lt $limit -and $warm -and (HasRoom $r)){
   if(@(Foreign).Count){$summary.user_game_appeared=$true;foreach($run in @($active.ToArray())){StopOwned $run 'stopped-user-game'};break}
   $item=$queue.Dequeue();try{$run=Launch $item;$active.Add($run);$lastLaunch=[Diagnostics.Stopwatch]::StartNew();$summary.peak_concurrency=[math]::Max($summary.peak_concurrency,$active.Count)}catch{$summary.runs+=@([ordered]@{case=$item.case;attempt=$item.attempt;status='launch-fail';failure=@(Clean @($_.Exception.Message))});Save}
   $idleSince=$null
  } elseif($queue.Count-gt 0 -and $active.Count-gt 0 -and $active.Count-lt $limit -and !(HasRoom $r)){$summary.concurrency_reduced=$true}
  elseif($queue.Count-gt 0 -and $active.Count-eq 0 -and !(HasRoom $r)){
   if($null-eq $idleSince){$idleSince=[Diagnostics.Stopwatch]::StartNew()}elseif($idleSince.Elapsed.TotalSeconds-gt 15){$fatal='launch headroom remained insufficient';break}
  }else{$idleSince=$null}
  Save;if($queue.Count-gt 0 -or $active.Count-gt 0){Start-Sleep -Milliseconds 700}
 }
}catch{$fatal=@(Clean @($_.Exception.Message)) -join '; '}finally{
 foreach($run in @($active.ToArray())){
  if(!$run.process.HasExited){StopOwned $run $(if($summary.user_game_appeared){'stopped-user-game'}else{'stopped-monitor-abort'})}
  $row=Finish $run;if($row.status-eq 'technical-pass'){[void]$passed.Add($run.case)};[void]$active.Remove($run)
 }
 while($queue.Count){$item=$queue.Dequeue();$summary.not_run+=@([ordered]@{case=$item.case;attempt=$item.attempt;reason=$(if($summary.user_game_appeared){'user game active'}else{'resource/monitor abort'})})}
 try{$after=@($files|ForEach-Object{(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash});$summary.frozen_unchanged=(($hash-join ',')-eq($after-join ','))}catch{$summary.frozen_unchanged=$false;$fatal='frozen hash recheck failed'};$summary.fatal=$fatal;$summary.batch_wall_s=[math]::Round($clock.Elapsed.TotalSeconds,2)
 $summary.all_cases_passed=(!$fatal -and !$summary.user_game_appeared -and $summary.frozen_unchanged -and @($Cases|Where-Object{!$passed.Contains($_)}).Count-eq 0)
 Save
}
Write-Host ("Parallel smoke: technical_all=$($summary.all_cases_passed), batch_wall_s=$($summary.batch_wall_s), peak_parallel=$($summary.peak_concurrency), peak_VRAM_mib=$($summary.peak_observed_vram_mib), min_free_RAM_mib=$($summary.min_observed_ram_free_mib). Low-resolution concurrent technical evidence only.")
if(!$summary.all_cases_passed){throw 'Not all technical smoke cases passed (see results.json; do not close visual/Koop tickets).'}
