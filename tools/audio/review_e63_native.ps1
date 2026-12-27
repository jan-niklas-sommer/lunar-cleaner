# Exact marked local native E63/E86 engine listening route. One game process,
# one existing PID-scoped recorder; no device/mic/global-volume fallback.
[CmdletBinding()]
param(
 [Parameter(Mandatory)][string]$Executable,
 [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha,
 [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedAssetsSha,
 [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{40}$')][string]$ExpectedCommit,
 [Parameter(Mandatory)][string]$ReviewRoot,
 [ValidateRange(60,175)][int]$TimeoutSeconds=170
)
$ErrorActionPreference='Stop'
if(!$IsWindows-or$PSVersionTable.PSVersion-lt[version]'7.4'){throw 'Windows / PowerShell 7.4+ required.'}
function Assert-PlainPath([string]$path){$item=Get-Item -LiteralPath $path;for($p=$item;$null-ne$p;$p=if($p.PSIsContainer){$p.Parent}else{$p.Directory}){if($p.Attributes-band [IO.FileAttributes]::ReparsePoint){throw 'Review/frozen path includes a reparse point.'}}}
if(![IO.Path]::IsPathFullyQualified($Executable)){throw 'Use explicit absolute local frozen executable.'}
$exe=[IO.Path]::GetFullPath($Executable);$root=[IO.Path]::GetFullPath($ReviewRoot)
if(![IO.Path]::IsPathFullyQualified($ReviewRoot)-or$root-notmatch'^[A-Za-z]:\\'-or[IO.Path]::GetFileName($root)-notmatch'^e63-native-[A-Za-z0-9._-]+$'-or(Test-Path -LiteralPath $root)){throw 'Use a fresh explicit local e63-native-* directory.'}
Assert-PlainPath ([IO.Path]::GetDirectoryName($root))
$fingerprintScript=Join-Path $PSScriptRoot '..\review_e191_pair.ps1'
function Check-Frozen {
 $f=(& $fingerprintScript -Executable $exe -FingerprintOnly)|ConvertFrom-Json
 if($f.exe_sha256-ne$ExpectedSha-or$f.assets_sha256-ne$ExpectedAssetsSha){throw 'Frozen matching EXE/assets fingerprint mismatch.'}
}
Check-Frozen
if(Get-Process -Name eisplanet -ErrorAction SilentlyContinue){throw 'Exclusive native review slot not free.'}
[IO.Directory]::CreateDirectory($root)|Out-Null
. (Join-Path $PSScriptRoot '..\test_world.ps1');New-EisplanetTestWorld -Root $root -Kind review
$profile=Join-Path $root 'profile';$proof=Join-Path $root 'proof';$logs=Join-Path $root 'logs'
foreach($p in $profile,$proof,$logs){[IO.Directory]::CreateDirectory($p)|Out-Null}
$ready=Join-Path $root 'audio.ready';$wav=Join-Path $root 'game-process.wav';$view=Join-Path $proof 'view.png'
$gameOut=Join-Path $logs 'game.stdout.log';$gameErr=Join-Path $logs 'game.stderr.log';$capOut=Join-Path $logs 'capture.stdout.log';$capErr=Join-Path $logs 'capture.stderr.log'
$recorder=Join-Path $PSScriptRoot 'capture_game_process.ps1';$pwsh=(Get-Process -Id $PID).Path
if(!$pwsh-or!(Test-Path -LiteralPath $recorder -PathType Leaf)){throw 'Exact process capture helper unavailable; no system fallback.'}
$game=$null;$capture=$null;$gameTicks=$null;$captureTicks=$null
function Assert-Exclusive {
 foreach($p in Get-Process -Name eisplanet -ErrorAction SilentlyContinue){
  if($p.HasExited){continue}
  if(!$game-or$p.Id-ne$game.Id-or$p.StartTime.ToUniversalTime().Ticks-ne$gameTicks){throw 'Unexpected foreign game process; stop only our original review handles.'}
 }
}
# Existing exact game-window foreground technique, no global/input injection.
function Focus-OwnedGame {
 Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class E63OwnedWindow {
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h,int n);
}
"@
 $clock=[Diagnostics.Stopwatch]::StartNew()
 while($clock.Elapsed.TotalSeconds-lt15){
  Assert-Exclusive;if($game.HasExited){throw 'Own game exited before actual window focus.'}
  $game.Refresh();$h=$game.MainWindowHandle
  if($h-ne[IntPtr]::Zero){
   [uint32]$owner=0;$null=[E63OwnedWindow]::GetWindowThreadProcessId($h,[ref]$owner)
   if($owner-ne$game.Id-or$game.StartTime.ToUniversalTime().Ticks-ne$gameTicks){throw 'Foreign window identity.'}
   [uint32]$foreground=0;$null=[E63OwnedWindow]::GetWindowThreadProcessId([E63OwnedWindow]::GetForegroundWindow(),[ref]$foreground)
   if($foreground-eq$owner){return}
   $null=[E63OwnedWindow]::ShowWindowAsync($h,9);$null=[E63OwnedWindow]::SetForegroundWindow($h)
  }
  Start-Sleep -Milliseconds 150
 }
 throw 'Exact game focus was not established; no fake focus.'
}
function Quote([string]$s){"'"+$s.Replace("'","''")+"'"}
function Share-Read([string]$p){if(!(Test-Path -LiteralPath $p -PathType Leaf)){return ''};$f=[IO.File]::Open($p,[IO.FileMode]::Open,[IO.FileAccess]::Read,([IO.FileShare]::ReadWrite-bor[IO.FileShare]::Delete));try{$r=[IO.StreamReader]::new($f);try{$r.ReadToEnd()}finally{$r.Dispose()}}finally{$f.Dispose()}}
function Stop-Exact([object]$p,[object]$ticks){
 if($p-and!$p.HasExited){$current=Get-Process -Id $p.Id -ErrorAction SilentlyContinue;if($current-and!$current.HasExited-and$current.StartTime.ToUniversalTime().Ticks-eq$ticks){$p.Kill();$null=$p.WaitForExit(5000)}}
}
$clock=[Diagnostics.Stopwatch]::StartNew()
try{
 $child=@{'EISPLANET_TEST_WORLD'=$root;'LOCALAPPDATA'=$profile;'APPDATA'=$profile;'XDG_DATA_HOME'=$profile;'EISPLANET_REVIEW_CASE'='e63:engine-audition';'EISPLANET_REVIEW_ENGINE_COMMIT'=$ExpectedCommit.ToLowerInvariant();'EISPLANET_REVIEW_SIZE'='1280x720';'EISPLANET_REVIEW_PNG'=$view;'EISPLANET_REVIEW_AUDIO_READY'=$ready;'EISPLANET_VOLUME'='1';'LUNEX_AUDIO_PROBE'='1';'VK_LOADER_LAYERS_DISABLE'='~implicit~';'NO_COLOR'='1';'RUST_LOG'='info'}
 $keys=@(@('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG','NO_COLOR')+@($child.Keys)+@(Get-ChildItem Env:|Where-Object {$_.Name-like'EISPLANET_*'-or$_.Name-like'LUNEX_*'}|ForEach-Object {$_.Name}))|Sort-Object -Unique
 $old=@{};foreach($k in $keys){$e=Get-Item -LiteralPath "Env:$k" -ErrorAction SilentlyContinue;if($null-ne$e){$old[$k]=[string]$e.Value}}
 if($PSVersionTable.PSVersion-lt[version]'7.5'-and @($old.Values|Where-Object {$_-eq''}).Count){throw 'PowerShell 7.5+ required to preserve present-empty inherited env.'}
 try{
  foreach($k in $keys){if(Test-Path -LiteralPath "Env:$k"){Remove-Item -LiteralPath "Env:$k"}}
  foreach($k in $child.Keys){Set-Item -LiteralPath "Env:$k" -Value $child[$k]}
  $game=Start-Process -FilePath $exe -WorkingDirectory ([IO.Path]::GetDirectoryName($exe)) -WindowStyle Hidden -PassThru -RedirectStandardOutput $gameOut -RedirectStandardError $gameErr
  $gameTicks=$game.StartTime.ToUniversalTime().Ticks
 }finally{foreach($k in $keys){if($old.ContainsKey($k)){Set-Item -LiteralPath "Env:$k" -Value $old[$k]}elseif(Test-Path -LiteralPath "Env:$k"){Remove-Item -LiteralPath "Env:$k"}}}
 Assert-Exclusive
 $cmd="& "+(Quote $recorder)+" -TargetProcessId "+$game.Id+" -ExpectedExe "+(Quote $exe)+" -OutputWav "+(Quote $wav)+" -Seconds 180"
 $encoded=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($cmd))
 $capture=Start-Process -FilePath $pwsh -ArgumentList @('-NoProfile','-NonInteractive','-EncodedCommand',$encoded) -WindowStyle Hidden -PassThru -RedirectStandardOutput $capOut -RedirectStandardError $capErr
 $captureTicks=$capture.StartTime.ToUniversalTime().Ticks
 $await=[Diagnostics.Stopwatch]::StartNew()
 while((Share-Read $capOut)-notmatch ('GAME_CAPTURE START pid='+$game.Id+'\b')){
  Assert-Exclusive;if($game.HasExited-or$capture.HasExited-or$await.Elapsed.TotalSeconds-gt25){throw 'Real PID-specific loopback unavailable; no fallback.'};Start-Sleep -Milliseconds 120
 }
 Focus-OwnedGame
 $bytes=[Text.UTF8Encoding]::new($false).GetBytes("E63_GAME_CAPTURE_READY`n")
 $out=[IO.File]::Open($ready,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None);try{$out.Write($bytes,0,$bytes.Length);$out.Flush()}finally{$out.Dispose()}
 while(!$game.HasExited){Assert-Exclusive;if($capture.HasExited-or$clock.Elapsed.TotalSeconds-gt$TimeoutSeconds){throw 'Native game/audio route exceeded bounded capture or recorder exited.'};Start-Sleep -Milliseconds 150}
 $game.WaitForExit();if($game.ExitCode-ne0){throw 'Actual game route failed; retain isolated proof/logs.'}
 if(!$capture.WaitForExit(8000)){throw 'Actual game-only capture did not finalize.'};if($capture.ExitCode-ne0){throw 'Game-only capture failed.'}
 $body=Get-Content -LiteralPath (Join-Path $proof 'e63.ok') -Raw
 if($body-notmatch'(?m)^status=PASS$'-or$body-notmatch('(?m)^commit='+$ExpectedCommit.ToLowerInvariant()+'$')-or$body-notmatch'(?m)^shots=6$'-or$body-notmatch'(?m)^completed=2$'-or$body-notmatch'(?m)^no_save=true$'){throw 'Actual isolated game route receipt missing or mismatched.'}
 foreach($name in 'g_klasse-cabin-idle.png','g_klasse-forward-gear.png','unimog-cabin-idle.png','unimog-forward-gear.png','unimog-external-helper-near.png','view.png'){
  $file=Join-Path $proof $name;Assert-PlainPath $file;$data=[IO.File]::ReadAllBytes($file)
  if($data.Length-lt1024-or[Convert]::ToHexString([byte[]]$data[0..7])-ne'89504E470D0A1A0A'-or[Convert]::ToHexString([byte[]]$data[16..23])-ne'00000500000002D0'){throw "Missing/invalid 1280x720 actual screenshot $name"}
 }
 Check-Frozen
 python (Join-Path $PSScriptRoot 'audit_e63_native.py') $root --commit ($ExpectedCommit.ToLowerInvariant()) --exe-sha ($ExpectedSha.ToLowerInvariant()) --assets-sha ($ExpectedAssetsSha.ToLowerInvariant())
 if($LASTEXITCODE){throw 'Actual game-only WAV/gear/route objective audit failed; no hearing claim.'}
 'E63/E86 native objective audition evidence ready; subjective listening, prior build comparison, actual G partner drive-by and physical two-PC acceptance remain separate.'
}finally{
 Stop-Exact $game $gameTicks
 if($capture-and!$capture.HasExited){if(!$capture.WaitForExit(6000)){Stop-Exact $capture $captureTicks}}
}
