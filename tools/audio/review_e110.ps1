param(
 [Parameter(Mandatory=$true)][string]$Exe,
 [Parameter(Mandatory=$true)][string]$RunDir,
 [Parameter(Mandatory=$true)][string]$ExpectedSha,
 [string]$Commit='unlabelled',
 [ValidateSet('Solo','Pair','Both','Forest')][string]$Mode='Solo',
 [ValidateSet('snow','glacier','crystal')][string[]]$Materials=@('snow','glacier','crystal'),
 [string]$Size='1280x720',
 [ValidateRange(700,3000)][int]$SoloFrames=950,
 [ValidateRange(25,160)][int]$TimeoutSeconds=105,
 [switch]$FixedSeed,
 [switch]$WithoutCapture
)
# Isolated native acceptance. Only provided frozen EXE, no Cargo, no system
# endpoint microphone, no global volume/mute changes, no existing saves.
# Do not run while another Eisplanet process (especially a user's) is active.
$ErrorActionPreference='Stop'
if($FixedSeed -and $Mode -eq 'Solo'){throw '-FixedSeed requires Pair or Both.'}
if(Get-Process -Name eisplanet -ErrorAction SilentlyContinue){throw 'Exclusive Eisplanet review slot not free.'}
$exe=(Resolve-Path -LiteralPath $Exe).Path
if([IO.Path]::GetFileName($exe)-ine'eisplanet.exe'){throw 'Expected frozen eisplanet.exe'}
$gameDir=[IO.Path]::GetDirectoryName($exe)
$balance=Join-Path $gameDir 'assets\balancing.toml'
$sounds=Join-Path $gameDir 'assets\audio\ice_layers\manifest.json'
foreach($file in @($balance,$sounds)){if(!(Test-Path -LiteralPath $file -PathType Leaf)){throw 'Missing frozen matching balance/audio assets.'}}
$sha=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
if($sha -ne $ExpectedSha){throw 'Frozen EXE hash mismatch'}
if(Test-Path -LiteralPath $RunDir){throw 'RunDir must be fresh, no evidence or saves overwritten.'}
$root=(New-Item -ItemType Directory -Path $RunDir).FullName
. (Join-Path $PSScriptRoot '..\test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
$recorder=Join-Path $PSScriptRoot 'capture_game_process.ps1'
$audit=Join-Path $PSScriptRoot 'audit_game_capture.py'
$forestAudit=Join-Path $PSScriptRoot 'audit_forest_capture.py'
$pwsh=(Get-Process -Id $PID).Path
if(!$pwsh -or !(Test-Path -LiteralPath $recorder)){throw 'Process-only capture helper unavailable'}
$keys=@('LOCALAPPDATA','APPDATA','XDG_DATA_HOME','EISPLANET_TEST_WORLD','BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG','NO_COLOR')
$keys=@($keys+@(Get-ChildItem Env: | Where-Object {$_.Name -like 'EISPLANET_*' -or $_.Name -like 'LUNEX_*'}|ForEach-Object {$_.Name})+
 @('EISPLANET_VOLUME','EISPLANET_ICE_REVIEW','EISPLANET_REVIEW_CASE','EISPLANET_REVIEW_SIZE','EISPLANET_REVIEW_FRAMES','EISPLANET_REVIEW_PNG','EISPLANET_REVIEW_AUDIO_READY','EISPLANET_REVIEW_INVITE_FILE','EISPLANET_REVIEW_SEED','EISPLANET_GROVE_PAIR_ROOT','EISPLANET_ICE_REVIEW_SEED_SAVE')|Sort-Object -Unique)
$results=[ordered]@{
 commit=$Commit; exe_sha256=$sha; balance_sha256=(Get-FileHash -LiteralPath $balance).Hash; layer_manifest_sha256=(Get-FileHash -LiteralPath $sounds).Hash
 test_mode=$Mode; material_cases=if($Mode -eq 'Forest'){@()}else{$Materials}; size=$Size
 recording=(!$WithoutCapture);note='Actual process-only Windows native mixer capture, not source WAV. Isolated real actions, localhost pair is not two PCs. Technical mix measurements are not listening/visual acceptance.';runs=@();pairs=@()
}
$started=@();$processIdentity=[ordered]@{};$seedPath=$null
$secret=$null;$address=$null;$invite=$null
function Save-Results {
 $results|ConvertTo-Json -Depth 10|Set-Content -LiteralPath (Join-Path $root 'results.json') -Encoding utf8
}
function Safe([string]$line){
 if($secret){$line=$line.Replace($secret,'[REDACTED INVITE]')}
 if($address){$line=$line.Replace($address,'[LOOPBACK]')}
 $line=$line -replace '127\.0\.0\.1:\d{1,5}','[LOOPBACK]' -creplace '(?<![A-Z0-9_])[23456789ABCDEFGHJKMNPQRSTUVWXYZ]{8}(?![A-Z0-9_])','[REDACTED TOKEN]'
 return ($line -replace [regex]::Escape($gameDir),'<frozen-game>' -replace [regex]::Escape($root),'<review-root>' -replace '(?i)[a-z]:\\users\\[^\\\s]+','<user-home>')
}
function Assert-Exclusive {
 foreach($game in @(Get-Process -Name eisplanet -ErrorAction SilentlyContinue)){
  # Windows briefly enumerates a just-terminated process. Keep every owned
  # PID/start timestamp even after HasExited, never accept a recycled PID.
  try{$ticks=$game.StartTime.ToUniversalTime().Ticks}catch{try{if($game.HasExited){continue}}catch{};$ticks=$null}
  $key=[string]$game.Id
  if($ticks -and $processIdentity.Contains($key) -and $processIdentity[$key] -eq $ticks){continue}
  try{if($game.HasExited){continue}}catch{}
  $results['foreign_game_observation']=[ordered]@{pid=$game.Id;classification=if($processIdentity.Contains($key)){'same_pid_different_or_unavailable_start_time'}else{'unrecognized_live_game_pid'};observed_utc=[DateTime]::UtcNow.ToString('o')}
  throw 'Another live Eisplanet process appeared; stopping our review only.'
 }
}
function Read-Shared([string]$path,[switch]$Partial){
 if(!(Test-Path -LiteralPath $path -PathType Leaf)){return ''}
 for($i=0;$i -lt 12;$i++){
  try{
   $fs=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
   try{$reader=[IO.StreamReader]::new($fs);try{return $reader.ReadToEnd()}finally{$reader.Dispose()}}finally{$fs.Dispose()}
  }catch{if($Partial){return ''};if($i -eq 11){throw};Start-Sleep -Milliseconds 200}
 }
}
function Own-Path([string]$path){
 $full=[IO.Path]::GetFullPath($path)
 $prefix=[IO.Path]::GetFullPath($root).TrimEnd('\')+'\'
 if(!$full.StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)){throw 'Refusing cleanup outside fresh review directory'}
 return $full
}
function Remove-Owned([string]$path){
 $full=Own-Path $path
 for($i=0;$i -lt 12;$i++){
  if(!(Test-Path -LiteralPath $full -PathType Leaf)){return}
  try{Remove-Item -LiteralPath $full -ErrorAction Stop;return}catch{if($i -eq 11){throw};Start-Sleep -Milliseconds 200}
 }
}
function Log-Lines([object]$r,[switch]$Complete){
 foreach($p in @($r.err,$r.out)){
  if(!(Test-Path -LiteralPath $p -PathType Leaf)){
   $name=if($p -eq $r.out){'game.stdout.log'}else{'game.stderr.log'}
   $p=Join-Path $r.dir $name
  }
  $txt=if($Complete){Read-Shared $p}else{Read-Shared $p -Partial}
  if($txt){$txt -split '\r?\n'}
 }
}
function Has([object]$r,[string]$pattern){return @((Log-Lines $r)|Where-Object {$_ -match $pattern}).Count -gt 0}
function Stop-Own([object]$r){
 # Handles are only those returned by THIS script. Allow exact process
 # recording to close its WAV header after own game stops, then bound it.
 if($r.game -and !$r.game.HasExited){try{$r.game.Kill();$null=$r.game.WaitForExit(5000)}catch{}}
 if($r.capture -and !$r.capture.HasExited){
  try{if(!$r.capture.WaitForExit(6000)){$r.capture.Kill();$null=$r.capture.WaitForExit(4000)}}catch{}
 }
 foreach($p in @($r.game,$r.capture)){if($p -and $p.HasExited){try{$p.WaitForExit()}catch{}}}
 Start-Sleep -Milliseconds 200
}
function Wait-Log([object]$r,[string]$pattern,[int]$seconds){
 $clock=[Diagnostics.Stopwatch]::StartNew()
 while($clock.Elapsed.TotalSeconds -lt $seconds){
  Assert-Exclusive
  if(Has $r $pattern){return}
  if($r.game.HasExited){throw "Native $($r.name) exited before marker"}
  Start-Sleep -Milliseconds 120
 }
 throw "Native $($r.name) marker timed out ($pattern)"
}
function Q([string]$s){return "'"+$s.Replace("'","''")+"'"}
function Launch([string]$name,[string]$case,[string[]]$arguments,[int]$frames,[string]$dir,[string]$inviteFile=''){
 Assert-Exclusive
 $dir=(New-Item -ItemType Directory -Path $dir).FullName
 $local=(New-Item -ItemType Directory -Path (Join-Path $dir 'localappdata')).FullName
 $roam=(New-Item -ItemType Directory -Path (Join-Path $dir 'appdata')).FullName
 $r=[ordered]@{name=$name;case=$case;dir=$dir;png=(Join-Path $dir 'view.png');active=(Join-Path $dir 'view-active.png')
  wav=(Join-Path $dir 'game-live.wav');out=(Join-Path $dir 'game.private.out');err=(Join-Path $dir 'game.private.err')
  cout=(Join-Path $dir 'capture.out.log');cerr=(Join-Path $dir 'capture.err.log');ready=(Join-Path $dir 'audio.ready')
  game=$null;capture=$null;wall=[Diagnostics.Stopwatch]::StartNew()}
 $script:started+=@($r)
 $old=@{};foreach($k in $keys){$old[$k]=[Environment]::GetEnvironmentVariable($k,'Process')}
 try{
  foreach($k in $keys){Remove-Item -LiteralPath "Env:$k" -ErrorAction SilentlyContinue}
  $env:EISPLANET_TEST_WORLD=$root;$env:LOCALAPPDATA=$local;$env:APPDATA=$roam;$env:XDG_DATA_HOME=$local;$env:BEVY_ASSET_ROOT=$gameDir;$env:RUST_LOG='info';$env:NO_COLOR='1'
  if('--volume' -in $arguments){$env:EISPLANET_VOLUME='1'}
  $env:EISPLANET_ICE_REVIEW='1';$env:EISPLANET_REVIEW_CASE=$case;$env:EISPLANET_REVIEW_PNG=$r.png;$env:EISPLANET_REVIEW_SIZE=$Size
  $env:EISPLANET_REVIEW_FRAMES=[string]$frames;$env:EISPLANET_REVIEW_SEED='42'
  if($name-eq'fixed-seed'){$env:EISPLANET_GROVE_PAIR_ROOT=$root}
  if($FixedSeed -and $case-like'ice-sound:mix-host:*'){
   $env:EISPLANET_GROVE_PAIR_ROOT=$root;$env:EISPLANET_ICE_REVIEW_SEED_SAVE=$seedPath
  }
  if(!$WithoutCapture -and $name-ne'fixed-seed'){$env:EISPLANET_REVIEW_AUDIO_READY=$r.ready}
  if($inviteFile){$env:EISPLANET_REVIEW_INVITE_FILE=$inviteFile}
  $r.game=Start-Process -FilePath $exe -WorkingDirectory $gameDir -ArgumentList $arguments -WindowStyle Hidden -RedirectStandardOutput $r.out -RedirectStandardError $r.err -PassThru
  $processIdentity[[string]$r.game.Id]=$r.game.StartTime.ToUniversalTime().Ticks
 }finally{foreach($k in $keys){if($null -eq $old[$k]){Remove-Item -LiteralPath "Env:$k" -ErrorAction SilentlyContinue}else{[Environment]::SetEnvironmentVariable($k,$old[$k],'Process')}}}
 if(!$WithoutCapture -and $name-ne'fixed-seed'){
   $cmd="& "+(Q $recorder)+" -TargetProcessId "+$r.game.Id+" -ExpectedExe "+(Q $exe)+" -OutputWav "+(Q $r.wav)+" -Seconds "+($TimeoutSeconds+10)
   $encoded=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($cmd))
   $r.capture=Start-Process -FilePath $pwsh -ArgumentList @('-NoProfile','-NonInteractive','-EncodedCommand',$encoded) -WindowStyle Hidden -RedirectStandardOutput $r.cout -RedirectStandardError $r.cerr -PassThru
   $sw=[Diagnostics.Stopwatch]::StartNew()
   while($sw.Elapsed.TotalSeconds -lt 16){
    Assert-Exclusive
    if(Test-Path -LiteralPath $r.cout -PathType Leaf){
     if((Read-Shared $r.cout -Partial) -match 'GAME_CAPTURE START pid='){break}
    }
    if($r.capture.HasExited){throw "Exact PID loopback failed for $name; see its capture.err.log. No system recording fallback."}
    if($r.game.HasExited){throw "Game exited before process-only recording started ($name)."}
    Start-Sleep -Milliseconds 80
   }
   if(!(Test-Path -LiteralPath $r.cout) -or (Read-Shared $r.cout) -notmatch 'GAME_CAPTURE START pid='){throw 'Process-only capture start timeout'}
   # Actual native setup/action is permitted only after proven capture start.
   $f=[IO.File]::Open($r.ready,[IO.FileMode]::CreateNew);$f.Dispose()
 }
 return $r
}
function Await-Process([object]$process,[int]$seconds,[string]$label){
 $sw=[Diagnostics.Stopwatch]::StartNew()
 while(!$process.WaitForExit(250)){
  Assert-Exclusive
  if($sw.Elapsed.TotalSeconds -gt $seconds){throw "Timed out: $label"}
 }
 # Windows may retain redirected handles momentarily after HasExited.
 $process.WaitForExit();Start-Sleep -Milliseconds 250;$process.Refresh()
 if($process.ExitCode -ne 0){throw "$label exited with $($process.ExitCode)"}
}
function Await([object]$r,[int]$seconds=$TimeoutSeconds){
 Await-Process $r.game $seconds "Game review $($r.name)"
 if($r.capture){Await-Process $r.capture 16 "Exact process capture $($r.name)"}
}
function Png([string]$file){
 if(!(Test-Path -LiteralPath $file -PathType Leaf)){return $null}
 $f=[IO.File]::OpenRead($file)
 try{
  $bytes=[byte[]]::new(24)
  if($f.Length -lt 1024 -or $f.Read($bytes,0,24)-ne 24 -or [Convert]::ToHexString([byte[]]$bytes[0..7])-ne'89504E470D0A1A0A'){return $null}
  $w=([int]$bytes[16]-shl24)+([int]$bytes[17]-shl16)+([int]$bytes[18]-shl8)+[int]$bytes[19]
  $h=([int]$bytes[20]-shl24)+([int]$bytes[21]-shl16)+([int]$bytes[22]-shl8)+[int]$bytes[23]
 }finally{$f.Dispose()}
 [ordered]@{name=[IO.Path]::GetFileName($file);size="$($w)x$($h)";sha256=(Get-FileHash -LiteralPath $file).Hash}
}
function Sanitize-Run([object]$r){
 # A failed pair capture might be the local code menu, not a played scene.
 # Remove only its exact freshly created PNGs if native completion is absent.
 if($r.case -like 'ice-sound:mix-*' -and @((Log-Lines $r -Complete)|Where-Object {$_ -match 'ICE_MIX_NATIVE_COMPLETE'}).Count -eq 0){
  foreach($image in @($r.png,$r.active)){Remove-Owned $image}
 }
 foreach($p in @($r.out,$r.err)){
  if(Test-Path -LiteralPath $p -PathType Leaf){
   $source=Own-Path $p
   $name=if($p -eq $r.out){'game.stdout.log'}else{'game.stderr.log'}
   $dest=Own-Path (Join-Path $r.dir $name)
   for($attempt=0;$attempt -lt 12;$attempt++){
    try{
     $safe=Safe (Read-Shared $source)
     [IO.File]::WriteAllText($dest,$safe,[Text.UTF8Encoding]::new($false))
     Remove-Owned $source;break
    }catch{if($attempt -eq 11){throw};Start-Sleep -Milliseconds 200}
   }
  }
 }
 # Recorder errors can include its private launch paths, never carry those
 # paths into the evidence. Timing/PCM metrics remain byte-for-byte text.
 foreach($p in @($r.cout,$r.cerr)){
  if(Test-Path -LiteralPath $p -PathType Leaf){
   $safe=Safe (Read-Shared (Own-Path $p))
   for($attempt=0;$attempt -lt 12;$attempt++){
    try{[IO.File]::WriteAllText((Own-Path $p),$safe,[Text.UTF8Encoding]::new($false));break}
    catch{if($attempt -eq 11){throw};Start-Sleep -Milliseconds 200}
   }
  }
 }
}
function Proof([object]$r,[bool]$requireActive,[bool]$rejoin){
 $lines=@(Log-Lines $r -Complete)
 $markers=@($lines|Where-Object {$_ -match 'ICE_(?:MIX|REVIEW|LAYER|FOREST)_'})
 $errors=@($lines|Where-Object {$_ -match '\bERROR\b|panicked at|ICE_(MIX|REVIEW|FOREST)_FAILED|DeviceLost|shader.*(failed|invalid)|validation error'}|Select-Object -First 20)
 $png=Png $r.png;$active=Png $r.active; $before=Png (Join-Path $r.dir 'view-before.png');$unready=Png (Join-Path $r.dir 'view-active-unready.png');$forest=($r.case -eq 'ice-sound:forest')
 $checks=[ordered]@{native_final=($null -ne $png -and $png.size -eq $Size);native_active=(!$requireActive -or ($null -ne $active -and $active.size -eq $Size));exit0=($r.game.HasExited -and $r.game.ExitCode -eq 0);no_errors=($errors.Count-eq 0)}
 if($r.case -like 'ice-sound:mix-*'){$checks.native_completed=(@($markers|Where-Object {$_ -match 'ICE_MIX_NATIVE_COMPLETE'}).Count -gt 0)}
 if($forest){
  $checks.native_before=($before -and $before.size -eq $Size)
  $checks.native_completed=@($markers|Where-Object {$_ -match 'ICE_FOREST_NATIVE_COMPLETE'}).Count -gt 0
  $checks.real_spatial_forest=@($markers|Where-Object {$_ -match 'ICE_FOREST_LISTEN_RESULT .*real_wind_advanced=true real_call_advanced=true call_count=1 .*grounded=true sources_match=true'}).Count -gt 0
  $checks.forest_gate_no_extra_mass=@($markers|Where-Object {$_ -match 'ICE_FOREST_RESULT .*grounded_unseated=true actual_wind=true actual_call=true no_early_forest=true no_stale_forest=true no_extra_mass_or_income=true'}).Count -gt 0
 }elseif($rejoin){
  $checks.no_stale_audio=@($markers|Where-Object {$_ -match 'ICE_MIX_REJOIN_GUEST_RESULT .*no_stale_layer_or_engine_sink=true.*no_history_receipt=true'}).Count -gt 0
 }else{
  $good=@($markers|Where-Object {$_ -match 'ICE_REVIEW_RESULT .*contacts=[1-9]\d* .*break_sink=true contact_sink=true'})
  $checks.native_confirmed_layer=($good.Count -gt 0)
  if($requireActive){$checks.real_overlap=@($good|Where-Object {$_ -match 'overlap_frames=[1-9]\d*.*duplicate_receipts=0 stopped=true'}).Count -gt 0}
  if($r.case -like 'ice-sound:mix-guest:*'){
   $warm=Png (Join-Path $r.dir 'view-warmup.png')
   $checks.actual_stationary_render=($warm -and $warm.size-eq$Size -and @($markers|Where-Object {$_-match 'ICE_MIX_RENDERED_FRAME .*warmup=true moving=false .*accepted=true'}).Count -gt 0)
   $checks.actual_moving_world=@($markers|Where-Object {$_-match 'ICE_MIX_RENDERED_FRAME .*warmup=false moving=true .*actual_overlap=true accepted=true'}).Count -gt 0
   $checks.validated_actual_lane=@($markers|Where-Object {$_-match 'ICE_MIX_ACTUAL_LANE .*actual_purchase_pose=true'}).Count -gt 0
  }
  if($FixedSeed -and $r.case -like 'ice-sound:mix-host:*'){$checks.actual_seed42=@($markers|Where-Object {$_-match 'ICE_MIX_FIXED_SEED seed=42 loaded_actual_v4=true no_test_money=true'}).Count -eq 1}
 }
 $metrics=$null;$wav=$null
 if(!$WithoutCapture){
  $wav=if(Test-Path -LiteralPath $r.wav){[ordered]@{name='game-live.wav';bytes=(Get-Item -LiteralPath $r.wav).Length;sha256=(Get-FileHash -LiteralPath $r.wav).Hash}}else{$null}
  $checks.native_process_pcm=($wav -and $wav.bytes -gt 44 -and $r.capture.HasExited -and $r.capture.ExitCode -eq 0 -and (Read-Shared $r.cout) -match 'GAME_CAPTURE END .*frames=[1-9]\d*')
  if(!$rejoin){
   # Combine actual game logs only after the external recorder exits.
   # The analyzer accepts either true solo contact or true pair receipt.
   $combined=Join-Path $r.dir 'game.analysis.log'
   [IO.File]::WriteAllLines($combined,@($lines|ForEach-Object {Safe $_}),[Text.UTF8Encoding]::new($false))
   $chosenAudit=if($forest){$forestAudit}else{$audit}
   $metrics=(& python -B $chosenAudit $r.wav $r.cout $combined 2>&1 | Out-String)
   $checks.actual_pcm_window=($LASTEXITCODE -eq 0)
   [IO.File]::WriteAllText((Join-Path $r.dir 'audio-metrics.txt'),(Safe $metrics),[Text.UTF8Encoding]::new($false))
  }
 }
 $proof=[ordered]@{name=$r.name;case=$r.case;seconds=[math]::Round($r.wall.Elapsed.TotalSeconds,2);png=$png;active=$active;before=$before;unready=$unready;wav=$wav;checks=$checks;pass=(@($checks.Values|Where-Object {$_ -ne $true}).Count -eq 0);fixture=@($markers|Where-Object {$_ -match 'ICE_(MIX|REVIEW)_(ACTUAL_BEGIN|ACTUAL_END|ACTUAL_CONTACT|RESULT|PREPARED|RECEIPT|VISIBLE_SCAN|NATIVE_COMPLETE|REJOIN_|READY_REJOIN|DISCONNECT|CAMERA_)|ICE_FOREST_'}|ForEach-Object {Safe $_});errors=@($errors|ForEach-Object {Safe $_})}
 $results.runs+=@($proof);Save-Results;Sanitize-Run $r
 Write-Host ("RESULT "+($proof|ConvertTo-Json -Depth 6 -Compress))
 return $proof
}
try{
 if($Mode -eq 'Forest'){
  $r=Launch 'forest' 'ice-sound:forest' @('--solo','--volume') 6000 (Join-Path $root 'forest')
  Await $r
  $null=Proof $r $true $false
 }
 if($Mode -in @('Solo','Both')){
  foreach($material in $Materials){
   $r=Launch "solo-$material" "ice-sound:$material" @('--solo','--volume') $SoloFrames (Join-Path $root "solo-$material")
   Await $r
   $null=Proof $r $false $false
  }
 }
 if($Mode -in @('Pair','Both')){
  if($FixedSeed){
   # Existing E104 review-only seed path actually creates a new ordinary
   # volume world and writes it through the real V4 Save request.
   $seedPath=Join-Path $root 'seed42-empty.eis'
   $seedRun=Launch 'fixed-seed' 'volume:grove-pair:seed' @('--solo','--volume') 6000 (Join-Path $root 'fixed-seed')
   Await $seedRun 30
   if(!(Has $seedRun 'GROVE_PAIR_SEED seed=42 unmodified=true actual_save_request=true') -or !(Has $seedRun 'Spielstand gespeichert') -or !(Test-Path -LiteralPath $seedPath -PathType Leaf)){throw 'Actual fresh seed42 V4 save missing.'}
   $f=[IO.File]::OpenRead($seedPath)
   try{$header=[byte[]]::new(28);if($f.Read($header,0,28)-ne28 -or [Text.Encoding]::ASCII.GetString($header,0,8)-ne'EISTEST1' -or [BitConverter]::ToUInt32($header,8)-ne4 -or [BitConverter]::ToUInt64($header,12)-ne($f.Length-28)){throw 'Actual seed42 V4 envelope invalid.'};$bytes=$f.Length}finally{$f.Dispose()}
   $results['fixed_seed']=[ordered]@{seed=42;version=4;bytes=$bytes;sha256=(Get-FileHash -LiteralPath $seedPath).Hash;seed_exit_code=$seedRun.game.ExitCode;actual_save=$true};Save-Results;Sanitize-Run $seedRun
  }
  foreach($material in $Materials){
   $dir=(New-Item -ItemType Directory -Path (Join-Path $root "pair-$material")).FullName
   $script:invite=Join-Path $dir 'invite.private'
   $hostArguments=if($FixedSeed){@('--load-save',('"'+$seedPath+'"'),'--host','0')}else{@('--host','0','--volume')}
   $hostRun=Launch "host-$material" "ice-sound:mix-host:$material" $hostArguments 6000 (Join-Path $dir 'host') $invite
   $sw=[Diagnostics.Stopwatch]::StartNew()
   while($sw.Elapsed.TotalSeconds -lt 25){
    Assert-Exclusive
    if(Test-Path -LiteralPath $invite){
     $v=@((Read-Shared $invite -Partial) -split '\r?\n'|Where-Object {$_})
     if($v.Length -eq 2 -and $v[0]-match '^127\.0\.0\.1:\d{1,5}$' -and $v[1]-match '^[23456789ABCDEFGHJKMNPQRSTUVWXYZ]{8}$'){$script:address=$v[0];$script:secret=$v[1];break}
    }
    if($hostRun.game.HasExited){throw 'Host exited before local invite'}
    Start-Sleep -Milliseconds 120
   }
   if(!$secret -or !$address){throw 'Ephemeral localhost invite unavailable; never printing it.'}
   $guestRun=Launch "guest-$material" "ice-sound:mix-guest:$material" @('--join',$address,$secret) 6000 (Join-Path $dir 'guest')
   Await $guestRun
   Wait-Log $hostRun 'ICE_MIX_READY_REJOIN no_stale_layer_or_engine_sink=true' 12
   $rejoinRun=Launch "rejoin-$material" "ice-sound:mix-rejoin:$material" @('--join',$address,$secret) 6000 (Join-Path $dir 'rejoin')
   Await $rejoinRun 30
   Await $hostRun 30
   $guestProof=Proof $guestRun $true $false
   $rejoinProof=Proof $rejoinRun $false $true
   $hostProof=Proof $hostRun $true $false
   $hostScan=@($hostProof.fixture|Where-Object {$_ -match 'ICE_MIX_VISIBLE_SCAN level=2'}).Count -gt 0
   $hostHistory=@($hostProof.fixture|Where-Object {$_ -match 'ICE_MIX_REJOIN_HOST_RESULT .*no_stale_audio=true'}).Count -gt 0
   $results.pairs+=@([ordered]@{material=$material;host=$hostProof.pass;guest=$guestProof.pass;rejoin=$rejoinProof.pass;host_scanner=$hostScan;host_no_history=$hostHistory})
   Save-Results
   Remove-Owned $invite
   $script:invite=$null;$script:secret=$null;$script:address=$null
  }
 }
}catch{
 $results['failure']=Safe $_.Exception.Message;Save-Results;throw
}finally{
 foreach($r in $started){Stop-Own $r;Sanitize-Run $r}
 if($invite -and (Test-Path -LiteralPath $invite -PathType Leaf)){Remove-Owned $invite}
 $results.frozen_unchanged=((!$FixedSeed -or ($seedPath -and (Test-Path -LiteralPath $seedPath) -and (Get-FileHash -LiteralPath $seedPath).Hash-eq$results.fixed_seed.sha256)) -and (Get-FileHash -LiteralPath $exe).Hash-eq$sha -and (Get-FileHash -LiteralPath $balance).Hash-eq$results.balance_sha256 -and (Get-FileHash -LiteralPath $sounds).Hash-eq$results.layer_manifest_sha256)
 Save-Results
}
if(@($results.runs|Where-Object {!$_.pass}).Count -or @($results.pairs|Where-Object {!$_.host -or !$_.guest -or !$_.rejoin -or !$_.host_scanner -or !$_.host_no_history}).Count -or !$results.frozen_unchanged){throw 'Technical E110 native acceptance did not fully pass; see results.json.'}
if($WithoutCapture){'Diagnostic E110 native state check only: actual PCM/hearing remain unverified.'}else{'Technical E110 native acceptance complete; subjective listening and visual inspection remain separate.'}
