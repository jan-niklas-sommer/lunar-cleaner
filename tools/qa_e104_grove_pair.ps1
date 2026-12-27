[CmdletBinding()]
param(
 [Parameter(Mandatory=$true)][string]$Exe,
 [Parameter(Mandatory=$true)][string]$Repo,
 [Parameter(Mandatory=$true)][string]$RunDir,
 [Parameter(Mandatory=$true)][string]$ExpectedCommit,
 [Parameter(Mandatory=$true)][string]$ExpectedSha256,
 [ValidateSet('1280x720','1600x900','1920x1080','2560x1080')][string]$Size='1280x720',
 [ValidateRange(90,140)][int]$TimeoutSeconds=105,
 [ValidateSet('Grove','Ordinary','Both')][string]$Mode='Grove',
 [switch]$WithoutCapture
)
# E104/E105: isolated real Bevy seed42 grove, Host/Gast, actual V4 Save/Load,
# independent changed local guest balancing, replacement guest. No tunnel,
# existing save, test money, microphone or system endpoint capture. This
# fixture uses actual accelerated checked heat (not normal first-minute play).
# Never start while user or another review is playing Eisplanet.
$ErrorActionPreference='Stop'
if(Get-Process -Name eisplanet -ErrorAction SilentlyContinue){throw 'Exclusive native slot not free.'}
$exe=(Resolve-Path -LiteralPath $Exe).Path
$repo=(Resolve-Path -LiteralPath $Repo).Path
if([IO.Path]::GetFileName($exe)-ine'eisplanet.exe'){throw 'Expected exact frozen eisplanet.exe'}
$gameDir=[IO.Path]::GetDirectoryName($exe)
$commit=(& git -C $repo rev-parse HEAD).Trim()
if($LASTEXITCODE -ne 0 -or $commit -ne $ExpectedCommit){throw 'Frozen source commit mismatch (pass full git hash).'}
$dirty=@(& git -C $repo status --porcelain --untracked-files=all)
if($LASTEXITCODE -ne 0){throw 'Cannot check frozen source status.'}
if($dirty.Count -gt 0 -and !($dirty.Count -eq 1 -and $dirty[0] -eq '?? eisplanet.exe' -and $exe -ieq (Join-Path $repo 'eisplanet.exe'))){throw 'Frozen repo has unrelated changes.'}
$sha=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
if($sha -ne $ExpectedSha256){throw 'Frozen binary hash mismatch.'}
$balance=Join-Path $gameDir 'assets\balancing.toml'
$nature=Join-Path $gameDir 'assets\nature\manifest.toml'
$recorder=Join-Path $repo 'tools\audio\capture_game_process.ps1'
foreach($file in @('assets\balancing.toml','assets\nature\manifest.toml')){
 $a=Join-Path $gameDir $file;$b=Join-Path $repo $file
 if(!(Test-Path -LiteralPath $a -PathType Leaf) -or !(Test-Path -LiteralPath $b -PathType Leaf) -or (Get-FileHash -LiteralPath $a).Hash -ne (Get-FileHash -LiteralPath $b).Hash){throw 'Frozen runtime balance/nature assets do not match source.'}
}
if(!$WithoutCapture -and !(Test-Path -LiteralPath $recorder -PathType Leaf)){throw 'Exact PID capture helper unavailable.'}
if(Test-Path -LiteralPath $RunDir){throw 'RunDir must be fresh. No evidence/save overwritten.'}
$root=(New-Item -ItemType Directory -Path $RunDir).FullName
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
$guestDir=(New-Item -ItemType Directory -Path (Join-Path $root 'guest-game')).FullName
Copy-Item -LiteralPath (Join-Path $gameDir 'assets') -Destination (Join-Path $guestDir 'assets') -Recurse
$guestBalance=Join-Path $guestDir 'assets\balancing.toml'
$before=[IO.File]::ReadAllText($guestBalance)
$radiusRx=[regex]::new('(?m)^radius_m\s*=\s*[^#\r\n]+')
$goalRx=[regex]::new('(?m)^hex_ziel_m2\s*=\s*[^#\r\n]+')
if($radiusRx.Matches($before).Count -ne 1 -or $goalRx.Matches($before).Count -ne 1){throw 'Expected exactly one geometry setting per key.'}
$changed=$goalRx.Replace($radiusRx.Replace($before,'radius_m = 1000.0 '),'hex_ziel_m2 = 20000.0 ')
[IO.File]::WriteAllText($guestBalance,$changed,[Text.UTF8Encoding]::new($false))
$pwsh=(Get-Process -Id $PID).Path
$keys=@('LOCALAPPDATA','APPDATA','XDG_DATA_HOME','EISPLANET_TEST_WORLD','BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG','NO_COLOR')
$keys=@($keys+@(Get-ChildItem Env: | Where-Object {$_.Name -like 'EISPLANET_*' -or $_.Name -like 'LUNEX_*'}|ForEach-Object {$_.Name})+
 @('EISPLANET_VOLUME','EISPLANET_ICE_REVIEW','EISPLANET_REVIEW_CASE','EISPLANET_REVIEW_SIZE','EISPLANET_REVIEW_FRAMES','EISPLANET_REVIEW_PNG','EISPLANET_REVIEW_AUDIO_READY','EISPLANET_REVIEW_INVITE_FILE','EISPLANET_REVIEW_SEED','EISPLANET_GROVE_PAIR_ROOT')|Sort-Object -Unique)
$results=[ordered]@{
 commit=$commit;exe_sha256=$sha;balance_sha256=(Get-FileHash -LiteralPath $balance).Hash;nature_manifest_sha256=(Get-FileHash -LiteralPath $nature).Hash;guest_balance_sha256=(Get-FileHash -LiteralPath $guestBalance).Hash;
 guest_local_radius_m=1000;guest_local_hex_goal_m2=20000;size=$Size;recording=(!$WithoutCapture);mode=$Mode;passed=$false;physical_second_pc=$false;public_tunnel=$false;
 note='Actual native localhost pair and replacement guest, real V4 Save/Load in EISTEST1 test envelope; isolated localhost protocol discriminator; accelerated checked heat fixture, not ordinary duo first purchase or held-tool audio acceptance. Actual screenshots/PCM require visual/listening review.';runs=@()
}
$started=@();$processIdentity=[ordered]@{};$secrets=@();$invites=@();$secret=$null;$address=$null;$invite=$null
function Save-Results {
 $results|ConvertTo-Json -Depth 10|Set-Content -LiteralPath (Join-Path $root 'results.json') -Encoding utf8
}
function Safe([string]$line){
 if($secret){$line=$line.Replace($secret,'[REDACTED INVITE]')}
 if($address){$line=$line.Replace($address,'[LOOPBACK]')}
 foreach($token in $secrets){$line=$line.Replace($token,'[REDACTED INVITE]')};$line=$line -replace '127\.0\.0\.1:\d{1,5}','[LOOPBACK]' -creplace '(?<![A-Z0-9_])[23456789ABCDEFGHJKMNPQRSTUVWXYZ]{8}(?![A-Z0-9_])','[REDACTED TOKEN]'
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
function Launch([string]$name,[string]$case,[string[]]$arguments,[int]$frames,[string]$dir,[string]$inviteFile='',[string]$workingDir=$gameDir){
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
  $env:EISPLANET_TEST_WORLD=$root;$env:LOCALAPPDATA=$local;$env:APPDATA=$roam;$env:XDG_DATA_HOME=$local;$env:BEVY_ASSET_ROOT=$workingDir;$env:EISPLANET_GROVE_PAIR_ROOT=$root;$env:RUST_LOG='info';$env:NO_COLOR='1'
  if('--volume' -in $arguments){$env:EISPLANET_VOLUME='1'}
  $env:EISPLANET_ICE_REVIEW='1';$env:EISPLANET_REVIEW_CASE=$case;$env:EISPLANET_REVIEW_PNG=$r.png;$env:EISPLANET_REVIEW_SIZE=$Size
  $env:EISPLANET_REVIEW_FRAMES=[string]$frames;$env:EISPLANET_REVIEW_SEED='42'
  if(!$WithoutCapture -and $name -ne 'seed'){$env:EISPLANET_REVIEW_AUDIO_READY=$r.ready}
  if($inviteFile){$env:EISPLANET_REVIEW_INVITE_FILE=$inviteFile}
  $r.game=Start-Process -FilePath $exe -WorkingDirectory $workingDir -ArgumentList $arguments -WindowStyle Hidden -RedirectStandardOutput $r.out -RedirectStandardError $r.err -PassThru
  $processIdentity[[string]$r.game.Id]=$r.game.StartTime.ToUniversalTime().Ticks
 }finally{foreach($k in $keys){if($null -eq $old[$k]){Remove-Item -LiteralPath "Env:$k" -ErrorAction SilentlyContinue}else{[Environment]::SetEnvironmentVariable($k,$old[$k],'Process')}}}
 if(!$WithoutCapture -and $name -ne 'seed'){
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
 if($r.name -ne 'seed' -and @((Log-Lines $r -Complete)|Where-Object {$_ -match 'GROVE_PAIR_COMPLETE|NORMAL_PAIR_COMPLETE'}).Count -eq 0){
  foreach($image in @($r.png,(Join-Path $r.dir 'view-ground.png'))){Remove-Owned $image}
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
function Save-Proof([string]$path){
 if(!(Test-Path -LiteralPath $path -PathType Leaf)){throw 'Actual V4 save missing.'}
 $f=[IO.File]::OpenRead($path)
 try{$h=[byte[]]::new(28);if($f.Read($h,0,28)-ne28 -or [Text.Encoding]::ASCII.GetString($h,0,8)-ne'EISTEST1' -or [BitConverter]::ToUInt32($h,8)-ne4 -or [BitConverter]::ToUInt64($h,12)-ne($f.Length-28)){throw 'Isolated V4 envelope mismatch.'};$bytes=$f.Length}finally{$f.Dispose()}
 return [ordered]@{name=[IO.Path]::GetFileName($path);version=4;test_envelope=$true;bytes=$bytes;sha256=(Get-FileHash -LiteralPath $path).Hash}
}
function Wait-Invite([object]$r,[string]$path){
 $script:secret=$null;$script:address=$null;$clock=[Diagnostics.Stopwatch]::StartNew()
 while($clock.Elapsed.TotalSeconds -lt 30){
  Assert-Exclusive
  $v=@((Read-Shared $path -Partial)-split '\r?\n'|Where-Object {$_})
  if($v.Count-eq2 -and $v[0]-match '^127\.0\.0\.1:(\d{1,5})$' -and $v[1]-match '^[23456789ABCDEFGHJKMNPQRSTUVWXYZ]{8}$'){
   $script:address=$v[0];$script:secret=$v[1];$script:secrets+=@($v[1]);return
  }
  if($r.game.HasExited){throw 'Host exited before ephemeral local invite.'};Start-Sleep -Milliseconds 120
 }
 throw 'Local invite unavailable (not printing secret).'
}
function Proof([object]$r,[string]$kind){
 $lines=@(Log-Lines $r -Complete)
 $errors=@($lines|Where-Object {$_ -match '\bERROR\b|panicked at|GROVE_PAIR_FAILED|DeviceLost|shader.*(failed|invalid)|validation error'}|Select-Object -First 12)
 if($errors.Count){throw "Actual native $kind emitted errors; sanitized logs saved."}
 if(!$r.game.HasExited -or $r.game.ExitCode-ne0){throw "Actual native $kind did not exit zero."}
 $png=$null;$ground=$null;$fingerprints=@();$wav=$null;$join=@();$complete=$false
 if($kind-eq'Seed'){
  if(!(@($lines|Where-Object {$_-match 'GROVE_PAIR_SEED seed=42 unmodified=true actual_save_request=true'}).Count -eq1) -or !(@($lines|Where-Object {$_-match 'Spielstand gespeichert'}).Count)){throw 'Seed did not save actual unmodified world.'}
 }else{
  $obs=@($lines|Where-Object {$_ -match "GROVE_PAIR_OBSERVATION kind=$kind view=(ground|flight) fingerprint=\S+.*mesh_parts=[1-9]\d* inherited_visible=true camera_detail=true.*rendered_ground=true left_ground=[\d.]+ right_ground=[\d.]+"})
  foreach($phase in @('ground','flight')){
   $one=@($obs|Where-Object {$_ -match "view=$phase fingerprint=([^ ]+)"})
   if($one.Count-ne1){throw "Missing unique real $kind $phase observation."}
   $null=$one[0] -match 'fingerprint=([^ ]+)';$fingerprints+=@($Matches[1])
  }
  if($fingerprints[0]-ne$fingerprints[1]){throw 'Observed real tree/receipt changed between views.'}
  foreach($phase in @('ground','flight')){
   if(@($lines|Where-Object {$_-match "GROVE_PAIR_RENDER_FRAME kind=$kind view=$phase .*accepted=true"}).Count-ne1){throw "Missing unique actual rendered $kind $phase ground-pixel acceptance."}
  }
  $png=Png $r.png;$ground=Png (Join-Path $r.dir 'view-ground.png')
  if(!$png -or !$ground -or $png.size-ne$Size -or $ground.size-ne$Size){throw "Missing actual native $kind ground or flight PNG."}
  $complete=@($lines|Where-Object {$_ -match "GROVE_PAIR_COMPLETE kind=$kind real_ground_and_flight=true"}).Count -eq1
  if(!$complete){throw "Native $kind did not complete actual pair fixture."}
  $join=@($lines|Where-Object {$_ -match 'Koop-Volumen (Steuerung bereit|Gast steuerbar): Generation (\d+), Delta (\d+), (\d+) Bytes, ([\d.]+)s'}|ForEach-Object {Safe $_})
  if(!$join.Count){throw "Missing actual volume snapshot staging/ready evidence ($kind)."}
  $heatCount=@($lines|Where-Object {$_ -match 'GROVE_PAIR_REAL_HEAT.*no_test_money=true'}).Count
  $purchaseCount=@($lines|Where-Object {$_ -match 'REVIEW VOLUME actual earned-ledger scanner purchase requested'}).Count
  if($kind-eq'Host'){
   if($heatCount-ne1 -or !$purchaseCount -or !(@($lines|Where-Object {$_-match 'actual_save_request=true after_guest_disconnect=true'}).Count) -or !(@($lines|Where-Object {$_-match 'Spielstand gespeichert'}).Count)){throw 'Host real heat/purchase/save proof missing.'}
  }elseif($heatCount -or $purchaseCount){throw 'Guest/resume should never reheat or repurchase.'}
  if($kind-eq'Guest' -and @($lines|Where-Object {$_-match 'GROVE_PAIR_BEFORE kind=Guest seed=42.*no_released_model=true'}).Count-ne1){throw 'Guest did not observe actual pre-thaw candidate.'}
  if(!$WithoutCapture){
   if(!$r.capture -or !$r.capture.HasExited -or $r.capture.ExitCode-ne0 -or !(Test-Path -LiteralPath $r.wav -PathType Leaf) -or (Read-Shared $r.cout)-notmatch 'GAME_CAPTURE END .*frames=[1-9]\d*'){throw "Missing exact native process PCM ($kind)."}
   $wav=[ordered]@{name='game-live.wav';bytes=(Get-Item -LiteralPath $r.wav).Length;sha256=(Get-FileHash -LiteralPath $r.wav).Hash}
   if($wav.bytes-le44){throw "Empty actual PCM ($kind)."}
   # Header and actual process-only waveform, not synthetic source WAV.
   $metrics=& python -B -c 'import json,sys,wave,struct,math; w=wave.open(sys.argv[1],"rb"); n=w.getnframes(); rate=w.getframerate(); ch=w.getnchannels(); assert n>0 and w.getsampwidth()==2; d=w.readframes(n); vals=struct.iter_unpack("<h",d); ss=0; peak=0; count=0; nz=0; exec("for (x,) in vals:\n ss+=x*x\n peak=max(peak,abs(x))\n count+=1\n nz+=int(x!=0)"); print(json.dumps(dict(frames=n,rate=rate,channels=ch,seconds=n/rate,peak=peak/32768,rms=math.sqrt(ss/max(1,count))/32768,nonzero=nz)))' $r.wav
   if($LASTEXITCODE-ne0){throw "Actual PCM format validation failed ($kind)."};$wav['metrics']=$metrics|ConvertFrom-Json
  }
 }
 $proof=[ordered]@{name=$r.name;kind=$kind;exit_code=$r.game.ExitCode;seconds=[math]::Round($r.wall.Elapsed.TotalSeconds,2);ground_png=$ground;flight_png=$png;fingerprints=$fingerprints;join=$join;wav=$wav;markers=@($lines|Where-Object {$_ -match 'GROVE_PAIR_|REVIEW VOLUME actual earned-ledger scanner purchase requested|Spielstand gespeichert|Spielstand geladen'}|ForEach-Object {Safe $_})}
 $results.runs+=@($proof);Save-Results;Sanitize-Run $r
 return $proof
}
# Foreground ONLY the exact owned guest game window to use real native input.
# No cross-process thread attach, fake focus, or foreign app interaction.
function Focus-NativeGuest([object]$r){
 if(!('GroveReviewFocus' -as [type])){
  Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class GroveReviewFocus {
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h,int n);
}
"@
 }
 $clock=[Diagnostics.Stopwatch]::StartNew()
 while($clock.Elapsed.TotalSeconds-lt15){
  Assert-Exclusive
  if($r.game.HasExited){throw 'Guest exited before native focus.'}
  $r.game.Refresh();$h=$r.game.MainWindowHandle
  if($h-ne[IntPtr]::Zero){
   [uint32]$owner=0;$null=[GroveReviewFocus]::GetWindowThreadProcessId($h,[ref]$owner)
   if($owner-ne$r.game.Id -or $processIdentity[[string]$r.game.Id]-ne$r.game.StartTime.ToUniversalTime().Ticks){throw 'Foreign window identity.'}
   [uint32]$foregroundOwner=0;$null=[GroveReviewFocus]::GetWindowThreadProcessId([GroveReviewFocus]::GetForegroundWindow(),[ref]$foregroundOwner)
   if($foregroundOwner-eq$owner){return}
   $null=[GroveReviewFocus]::ShowWindowAsync($h,9);$null=[GroveReviewFocus]::SetForegroundWindow($h)
  }
  Start-Sleep -Milliseconds 150
 }
 throw 'Exact guest native focus could not be established; no fake focus.'
}
function Ordinary-Proof([object]$r,[string]$role){
 $lines=@(Log-Lines $r -Complete)
 if(!$r.game.HasExited -or $r.game.ExitCode-ne0 -or @($lines|Where-Object {$_ -match '\bERROR\b|panicked at|NORMAL_PAIR_FAILED|DeviceLost|shader.*(failed|invalid)|validation error'}).Count){throw "Ordinary native $role process failed."}
 if(@($lines|Where-Object {$_ -match "NORMAL_PAIR_BEGIN role=$role seed=42 real_initial_ledger=true no_test_money=true guest_native_input_only=true"}).Count-ne1 -or @($lines|Where-Object {$_ -match "NORMAL_PAIR_COMPLETE role=$role"}).Count-ne1){throw "Ordinary $role incomplete actual state evidence."}
 $obs=@($lines|Where-Object {$_ -match "NORMAL_PAIR_PURCHASE role=$role fingerprint=(\S+).*actual_guest_receipt=true"})
 if($obs.Count-ne1){throw "Ordinary $role missing actual authoritative accepted guest purchase."}
 $null=$obs[0]-match 'fingerprint=(\S+)';$fp=$Matches[1]
 if($role-eq'guest' -and @($lines|Where-Object {$_ -match 'REVIEW: first tool purchase confirmed from normal income'}).Count-ne1){throw 'Ordinary guest native first-minute route did not confirm purchase.'}
 $png=Png $r.png;if(!$png -or $png.size-ne$Size){throw "Ordinary actual $role PNG missing."}
 $wav=$null
 if(!$WithoutCapture){
  if(!$r.capture -or !$r.capture.HasExited -or $r.capture.ExitCode-ne0 -or !(Test-Path -LiteralPath $r.wav -PathType Leaf) -or (Read-Shared $r.cout)-notmatch 'GAME_CAPTURE END .*frames=[1-9]\d*'){throw "Missing exact native process PCM ($role)."}
  $wav=[ordered]@{name='game-live.wav';bytes=(Get-Item -LiteralPath $r.wav).Length;sha256=(Get-FileHash -LiteralPath $r.wav).Hash;recording_log=Safe (Read-Shared $r.cout)}
  if($wav.bytes-le44){throw "No actual PCM frames ($role)."}
 }
 $proof=[ordered]@{kind="Ordinary-$role";name=$r.name;exit_code=$r.game.ExitCode;seconds=[math]::Round($r.wall.Elapsed.TotalSeconds,2);png=$png;fingerprint=$fp;wav=$wav;markers=@($lines|Where-Object {$_-match 'NORMAL_PAIR_|REVIEW: normal |REVIEW: first tool purchase|Koop-Volumen (Steuerung bereit|Gast steuerbar)'}|ForEach-Object{Safe $_})}
 $results.runs+=@($proof);Save-Results;Sanitize-Run $r;return $proof
}
try{
 $seedPath=Join-Path $root 'seed42-empty.eis';$clearedPath=Join-Path $root 'cleared-grove.eis'
 $seed=Launch 'seed' 'volume:grove-pair:seed' @('--solo','--volume') 6000 (Join-Path $root 'seed')
 Await $seed 30;$null=Proof $seed 'Seed';$results['seed_save']=Save-Proof $seedPath;Save-Results
 if($Mode-in@('Ordinary','Both')){
  $invite=Join-Path $root 'invite-normal.private';$invites+=@($invite)
  $normalHost=Launch 'normal-host' 'first-minute-host' @('--load-save',('"'+$seedPath+'"'),'--host','0') 6000 (Join-Path $root 'normal-host') $invite
  Wait-Invite $normalHost $invite
  $normalGuest=Launch 'normal-guest' 'first-minute-guest' @('--join',$address,$secret) 6000 (Join-Path $root 'normal-guest') '' $guestDir
  Focus-NativeGuest $normalGuest
  Await $normalGuest;Await $normalHost
  $normalGuestProof=Ordinary-Proof $normalGuest 'guest';$normalHostProof=Ordinary-Proof $normalHost 'host'
  if($normalGuestProof.fingerprint-ne$normalHostProof.fingerprint){throw 'Real guest and host first purchase receipts/wallet/volume differ.'}
  $results['ordinary_duo_first_purchase']=$true;$results['ordinary_fingerprint']=$normalGuestProof.fingerprint;Remove-Owned $invite;Save-Results
 }
 if($Mode-in@('Grove','Both')){
 $invite=Join-Path $root 'invite-first.private';$invites+=@($invite)
 $hostRun=Launch 'host' 'volume:grove-pair:host' @('--load-save',('"'+$seedPath+'"'),'--host','0') 6000 (Join-Path $root 'host') $invite
 Wait-Invite $hostRun $invite
 $guestRun=Launch 'guest' 'volume:grove-pair:guest' @('--join',$address,$secret) 6000 (Join-Path $root 'guest') '' $guestDir
 Await $guestRun;Await $hostRun; $guestProof=Proof $guestRun 'Guest';$hostProof=Proof $hostRun 'Host';Remove-Owned $invite
 $results['cleared_save']=Save-Proof $clearedPath;Save-Results
 $invite=Join-Path $root 'invite-resume.private';$invites+=@($invite)
 $resume=Launch 'resume-host' 'volume:grove-pair:resume-host' @('--load-save',('"'+$clearedPath+'"'),'--host','0') 6000 (Join-Path $root 'resume-host') $invite
 Wait-Invite $resume $invite
 $rejoin=Launch 'rejoin' 'volume:grove-pair:rejoin' @('--join',$address,$secret) 6000 (Join-Path $root 'rejoin') '' $guestDir
 Await $rejoin;Await $resume;$rejoinProof=Proof $rejoin 'Rejoin';$resumeProof=Proof $resume 'ResumeHost';Remove-Owned $invite
 $fps=@($hostProof.fingerprints+$guestProof.fingerprints+$resumeProof.fingerprints+$rejoinProof.fingerprints)
 if($fps.Count-ne8 -or @($fps|Sort-Object -Unique).Count-ne1){throw 'Independent observed model/anchor/scale/receipt/wallet/volume fingerprints differ.'}
 $results['same_real_fingerprint']=$fps[0];$results['all_eight_observations_equal']=$true
 $results['save_files_unchanged']=((Save-Proof $seedPath).sha256-eq$results.seed_save.sha256 -and (Save-Proof $clearedPath).sha256-eq$results.cleared_save.sha256)
 if(!$results.save_files_unchanged){throw 'Previously captured V4 save files changed unexpectedly.'}
 }else{
  $results['save_files_unchanged']=((Save-Proof $seedPath).sha256-eq$results.seed_save.sha256)
  if(!$results.save_files_unchanged){throw 'Ordinary first purchase altered original empty seed file.'}
 }
 $results['passed']=$true
}catch{$results['failure']=Safe $_.Exception.Message;Save-Results;throw}
finally{
 foreach($r in $started){Stop-Own $r;Sanitize-Run $r}
 foreach($path in $invites){Remove-Owned $path}
 $results['frozen_unchanged']=((Get-FileHash -LiteralPath $exe).Hash-eq$sha -and (Get-FileHash -LiteralPath $balance).Hash-eq$results.balance_sha256 -and (Get-FileHash -LiteralPath $nature).Hash-eq$results.nature_manifest_sha256 -and (Get-FileHash -LiteralPath $guestBalance).Hash-eq$results.guest_balance_sha256)
 if(!$results.frozen_unchanged){$results['passed']=$false}
 Save-Results
}
if(!$results.passed){throw 'Technical native E104 pair acceptance failed; see results.json.'}
'Actual native E104/E105 configured cases complete. Inspect actual screenshots/PCM. No claim beyond selected mode, or of two physical PCs/public tunnel.'
