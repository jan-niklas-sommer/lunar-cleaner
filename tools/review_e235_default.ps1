# E235 ordinary Volume (normal-equivalent Sandbox) native photo proof.
# Parent coordinator owns the GPU slot. No review/art/demo mode, global input,
# personal profile/save, synthetic screenshot, automatic retry or perf claim.
[CmdletBinding(DefaultParameterSetName='Run')]
param(
    [Parameter(Mandatory,ParameterSetName='Run')][string]$GameDir,
    [Parameter(Mandatory,ParameterSetName='Run')][ValidatePattern('^[0-9a-fA-F]{40}$')][string]$ExpectedCommit,
    [Parameter(Mandatory,ParameterSetName='Run')][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$ExpectedSha,
    [Parameter(Mandatory,ParameterSetName='Run')][string]$RunDir,
    [Parameter(ParameterSetName='Run')][ValidateRange(45,180)][int]$TimeoutSeconds=120,
    [Parameter(Mandatory,ParameterSetName='SelfTest')][switch]$SelfTest
)
$ErrorActionPreference='Stop'
if (!$IsWindows -or $PSVersionTable.PSVersion -lt [version]'7.4') { throw 'Windows / PowerShell 7.4+ required.' }

function New-ChildInfo([string]$exe,[string]$wd,[string]$root,[string]$profile) {
    $i=[Diagnostics.ProcessStartInfo]::new($exe)
    $i.WorkingDirectory=$wd; $i.UseShellExecute=$false
    $i.RedirectStandardOutput=$true; $i.RedirectStandardError=$true
    $i.ArgumentList.Add('--solo'); $i.ArgumentList.Add('--volume')
    # Mutate only the not-yet-started child's dictionary, never our process
    # environment. Dictionary.Remove genuinely removes the entry (PS7.7/.NET
    # 11 SetEnvironmentVariable(name,$null) can leave a present-empty value).
    foreach($key in @($i.Environment.Keys)) {
        if($key -match '^(EISPLANET_|LUNEX_)' -or $key -in @('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG')) {
            [void]$i.Environment.Remove($key)
        }
    }
    foreach($key in 'LOCALAPPDATA','APPDATA','XDG_DATA_HOME'){$i.Environment[$key]=$profile}
    $i.Environment['EISPLANET_TEST_WORLD']=$root
    $i.Environment['RUST_LOG']='info'
    $i.Environment['VK_LOADER_LAYERS_DISABLE']='~implicit~'
    return $i
}

# Parse complete, real log lines only. Require ordered production activation,
# native photo transaction, target preparation, accepted+saved callback, exit.
# No screenshot filename or callback alone can certify the renderer path.
function Read-Receipt([string]$log) {
    $r=[ordered]@{Sky=$null;Epoch=$null;Prepared=$null;Photo=$null;Ended=$false}
    $ansi=[char]27+'\[[0-?]*[ -/]*[@-~]'
    $lines=($log -replace $ansi,'') -split '\r?\n'
    for($n=0;$n -lt $lines.Count-1;$n++) {
        $line=$lines[$n]
        if($line -match 'REVIEW E226 existing Studio E235|E235 sky off:|PHOTO denied:') {throw 'Review, disabled sky or denied photo receipt.'}
        if($line -match 'E235 CORE Volume static clear over original Skybox: actual sun elevation_deg=(-?\d+\.\d+) azimuth_deg=(-?\d+\.\d+) radial orbit=(\d+\.\d+) fixed decorative phase; no weather/clock\s*$') {
            $e=[double]$Matches[1];$a=[double]$Matches[2];$o=[double]$Matches[3]
            if($r.Sky -or $e -lt -90 -or $e -gt 90 -or $a -lt -180 -or $a -gt 180 -or $o -lt 0 -or $o -ge 1){throw 'Unexpected duplicate, invalid or orbital ordinary sky receipt.'}
            $r.Sky=[pscustomobject]@{Elevation=$e;Azimuth=$a;Orbit=$o}
        }elseif($line -match 'PHOTO local transaction entered epoch=(\d+)\s*$') {
            if(!$r.Sky -or $null -ne $r.Epoch){throw 'Photo entered without exactly one earlier ordinary sky receipt.'}
            $r.Epoch=[uint64]$Matches[1]
        }elseif($line -match 'PHOTO isolated target prepared (\d+)x(\d+)\s*$') {
            if($null -eq $r.Epoch -or $r.Prepared){throw 'Unexpected photo target preparation.'}
            $r.Prepared="$($Matches[1])x$($Matches[2])"
        }elseif($line -match 'PHOTO isolated callback accepted=(true|false) saved=(true|false) dims=(\d+)x(\d+)\s*$') {
            if(!$r.Prepared -or $r.Photo -or $Matches[1] -ne 'true' -or $Matches[2] -ne 'true' -or $r.Prepared -ne "$($Matches[3])x$($Matches[4])"){throw 'Photo callback rejected, duplicated or dimension mismatch.'}
            $width=[int]$Matches[3];$height=[int]$Matches[4]
            if($width -lt 640 -or $width -gt 7680 -or $height -lt 480 -or $height -gt 4320){throw 'Invalid native photo dimensions.'}
            $r.Photo=[pscustomobject]@{Width=$width;Height=$height}
        }elseif($line -match 'PHOTO local transaction ended; no gameplay state changed\s*$') {
            if(!$r.Photo -or $r.Ended){throw 'Photo transaction ended before accepted capture or duplicated.'}
            $r.Ended=$true
        }
    }
    return [pscustomobject]$r
}

function Assert-PhotoPng([IO.Stream]$stream,[int]$width,[int]$height) {
    # The game's save_isolated already checks sampled RGB range >=24. Decode
    # again from the exact output, independently validating file type and pixels.
    $stream.Position=0
    $header=[byte[]]::new(24)
    if($stream.Read($header,0,24)-ne 24 -or [Convert]::ToHexString([byte[]]$header[0..7])-ne '89504E470D0A1A0A' -or [Text.Encoding]::ASCII.GetString($header,12,4)-ne 'IHDR'){throw 'Not a valid PNG header.'}
    $w=[uint32]($header[16]*16777216L+$header[17]*65536L+$header[18]*256L+$header[19])
    $h=[uint32]($header[20]*16777216L+$header[21]*65536L+$header[22]*256L+$header[23])
    if($w-ne $width -or $h-ne $height){throw 'PNG header dimensions differ from actual accepted callback.'}
    $stream.Position=0
    $image=[Drawing.Bitmap]::new($stream)
    try {
        if($image.Width-ne $width -or $image.Height-ne $height){throw 'Decoded dimensions differ.'}
        $lo=255;$hi=0;$nonblack=0;$n=0
        for($y=0;$y -lt $height;$y+=19){for($x=0;$x -lt $width;$x+=23){
            $p=$image.GetPixel($x,$y); $v=[int][Math]::Round(($p.R+$p.G+$p.B)/3.)
            if($p.A-ne 255){throw 'Unexpected transparent output pixel.'}
            $lo=[Math]::Min($lo,$v);$hi=[Math]::Max($hi,$v);$n++
            if($v -ge 16){$nonblack++}
        }}
        if($hi-$lo -lt 24 -or $nonblack -lt [Math]::Ceiling($n/10.)){throw 'Black, flat or predominantly blank native PNG.'}
        return [pscustomobject]@{Samples=$n;Nonblack=$nonblack;LumaRange="$lo..$hi"}
    }finally{$image.Dispose()}
}

function Assert-NoLink([string]$path) {
    $item=Get-Item -LiteralPath $path
    for($p=$item;$null-ne$p;$p=if($p.PSIsContainer){$p.Parent}else{$p.Directory}){
        if($p.Attributes-band [IO.FileAttributes]::ReparsePoint){throw 'Reparse/link path refused.'}
    }
}
function LocalPath([string]$path) {
    if(![IO.Path]::IsPathFullyQualified($path) -or $path -notmatch '^[A-Za-z]:\\'){throw 'Absolute local disk path required.'}
    return [IO.Path]::GetFullPath($path).TrimEnd('\')
}
function Is-In([string]$path,[string]$base) {
    if(!$base){return $false}
    return $path.Equals($base,[StringComparison]::OrdinalIgnoreCase) -or $path.StartsWith($base.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)
}
function Assert-OwnRun([string]$root,[string]$wd,[string]$repo) {
    if([IO.Path]::GetFileName($root) -notmatch '^e235-native-[a-zA-Z0-9._-]+$' -or (Test-Path -LiteralPath $root) -or !(Test-Path -LiteralPath ([IO.Path]::GetDirectoryName($root)) -PathType Container)){throw 'Use a fresh explicit e235-native-* directory.'}
    if((Is-In $root $wd) -or (Is-In $root $repo) -or $root -match '(?i)[\\/]Eisplanet(?:-Sandbox)?[\\/]'){throw 'Evidence must not be in the game/repo or a player data path.'}
    foreach($data in @($env:LOCALAPPDATA,$env:APPDATA,$env:XDG_DATA_HOME)){
        if($data -and ((Is-In $root (Join-Path $data 'Eisplanet')) -or (Is-In $root (Join-Path $data 'Eisplanet-Sandbox')))){throw 'Personal game data path refused.'}
    }
    Assert-NoLink ([IO.Path]::GetDirectoryName($root))
}
function Assert-NoOtherGame([int]$own=0) {
    if(@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue|Where-Object Id -ne $own).Count){throw 'Another Eisplanet process exists; stop/defer this isolated proof only.'}
}
function Assert-Throws([scriptblock]$body) {
    $threw=$false;try{&$body | Out-Null}catch{$threw=$true}
    if(!$threw){throw 'Expected fail-closed regression did not reject.'}
}

Add-Type -AssemblyName System.Drawing.Common
if($SelfTest){
    $sky='E235 CORE Volume static clear over original Skybox: actual sun elevation_deg=48.374 azimuth_deg=40.251 radial orbit=0.0000 fixed decorative phase; no weather/clock'
    $entry='PHOTO local transaction entered epoch=4';$target='PHOTO isolated target prepared 640x480'
    $callback='PHOTO isolated callback accepted=true saved=true dims=640x480'
    $ended='PHOTO local transaction ended; no gameplay state changed'
    $good=@($sky,$entry,$target,$callback,$ended) -join "`n"
    $parsed=Read-Receipt ($good+"`n")
    if(!$parsed.Ended -or $parsed.Photo.Width-ne 640 -or $parsed.Epoch-ne 4 -or $parsed.Sky.Orbit-ne 0){throw 'Receipt parser regression.'}
    if((Read-Receipt $good).Ended){throw 'Incomplete line wrongly accepted.'}
    foreach($bad in @(
        ($good.Replace($sky,'REVIEW E226 existing Studio E235')+"`n"),
        ($good.Replace('orbit=0.0000','orbit=1.0000')+"`n"),
        ($good.Replace('accepted=true','accepted=false')+"`n"),
        ($good.Replace('saved=true','saved=false')+"`n"),
        ($good.Replace('dims=640x480','dims=641x480')+"`n"),
        ($good.Replace($target,'')+"`n"),
        ($good.Replace($entry,'')+"`n"),
        ($good.Replace($callback,'')+"`n"),
        ($good.Replace($callback,"$callback`n$callback")+"`n")
    )){Assert-Throws {Read-Receipt $bad}}
    # In-memory PNGs only; no native launch, filesystem capture or GPU.
    $bitmap=[Drawing.Bitmap]::new(640,480);$stream=[IO.MemoryStream]::new();$graphics=[Drawing.Graphics]::FromImage($bitmap)
    try{
        $graphics.Clear([Drawing.Color]::CornflowerBlue);$graphics.FillRectangle([Drawing.Brushes]::SaddleBrown,0,240,640,240)
        $bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
        $pixel=Assert-PhotoPng $stream 640 480
        if($pixel.Nonblack-ne $pixel.Samples){throw 'PNG positive regression.'}
        Assert-Throws {Assert-PhotoPng $stream 641 480}
        $stream.SetLength(0);$graphics.Clear([Drawing.Color]::Black);$bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
        Assert-Throws {Assert-PhotoPng $stream 640 480}
    }finally{$graphics.Dispose();$bitmap.Dispose();$stream.Dispose()}
    $before=@(Get-ChildItem Env:|Where-Object Name -match '^(EISPLANET_|LUNEX_)'|Sort-Object Name|ForEach-Object {"$($_.Name)=$($_.Value)"}) -join "`n"
    $i=New-ChildInfo 'never-launched.exe' 'C:\mock' 'C:\mock\test' 'C:\mock\test\profile'
    if(($i.ArgumentList -join ' ')-ne '--solo --volume' -or $i.Environment['EISPLANET_TEST_WORLD']-ne 'C:\mock\test' -or $i.Environment['LOCALAPPDATA']-ne 'C:\mock\test\profile' -or @($i.Environment.Keys|Where-Object {$_ -match '^(EISPLANET_|LUNEX_)' -and $_-ne 'EISPLANET_TEST_WORLD'}).Count){throw 'Child-only clean environment regression.'}
    $after=@(Get-ChildItem Env:|Where-Object Name -match '^(EISPLANET_|LUNEX_)'|Sort-Object Name|ForEach-Object {"$($_.Name)=$($_.Value)"}) -join "`n"
    if($after-ne $before){throw 'Parent environment changed.'}
    'E235 default runner SELFTEST PASS (receipt negatives, actual decoded memory PNG, child-only env; no launch).'
    return
}

$wd=LocalPath $GameDir; $root=LocalPath $RunDir; $repo=Split-Path -Parent $PSScriptRoot
Assert-NoOtherGame; Assert-NoLink $wd; Assert-OwnRun $root $wd $repo
$exe=Join-Path $wd 'eisplanet.exe'; $freeze=Join-Path $wd 'frozen.json'; $assets=Join-Path $wd 'assets'
foreach($p in $exe,$freeze,$assets){Assert-NoLink $p}
$manifest=Get-Content -LiteralPath $freeze -Raw|ConvertFrom-Json
if($manifest.commit-ne $ExpectedCommit -or $manifest.exe_sha256-ne $ExpectedSha -or (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash-ne $ExpectedSha){throw 'Frozen commit/EXE SHA mismatch.'}
$actualFiles=@(Get-ChildItem -LiteralPath $assets -File -Recurse -Force)
if($actualFiles.Count-ne $manifest.asset_files -or @($actualFiles|Where-Object {$_.Attributes-band [IO.FileAttributes]::ReparsePoint}).Count -or @(Get-ChildItem -LiteralPath $assets -Directory -Recurse -Force|Where-Object {$_.Attributes-band [IO.FileAttributes]::ReparsePoint}).Count){throw 'Frozen assets count/links mismatch.'}
$assetHashes=[ordered]@{}
foreach($rel in 'assets/balancing.toml','assets/studio/skybox-probe/painted.wesl','assets/studio/skybox-probe/cloud-relief.png'){
    $file=Join-Path $wd $rel; Assert-NoLink $file
    # Git clean conversion normalizes CRLF in tracked text just as the source
    # freeze does. Binary relief must match the exact committed blob.
    $blob=&git -C $repo rev-parse --verify "${ExpectedCommit}:$rel"
    if($LASTEXITCODE-ne 0){throw "Missing frozen source blob: $rel"}
    $actual=&git -C $repo hash-object "--path=$rel" $file
    if($LASTEXITCODE-ne 0 -or $actual-ne $blob){throw "Frozen asset does not match source commit: $rel"}
    $assetHashes[$rel]=(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
}
if($assetHashes['assets/balancing.toml']-ne $manifest.balancing_sha256){throw 'Frozen balancing raw hash mismatch.'}

# Only our verified child HWND is addressed. Never focus/activate or send
# global input. Check foreground for F10/F12 (actual core requires focused).
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class E235PhotoWindow {
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h,uint msg,UIntPtr w,IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint key,uint mode);
  public static bool Owns(IntPtr h,int pid) {uint actual; return h!=IntPtr.Zero && GetWindowThreadProcessId(h,out actual)!=0 && actual==(uint)pid;}
  public static bool Focused(IntPtr h,int pid) {return Owns(h,pid) && GetForegroundWindow()==h;}
  public static void Key(IntPtr h,int pid,uint key,bool down) {
    if(!Owns(h,pid) || (down && !Focused(h,pid)))throw new Exception("Wrong game HWND/PID or focus lost");
    uint data=1u|(MapVirtualKey(key,0)<<16)|(down?0u:0xC0000000u);
    if(!PostMessage(h,down?0x100u:0x101u,new UIntPtr(key),new IntPtr(unchecked((int)data))))throw new Exception("PostMessage key failed");
  }
  public static void Close(IntPtr h,int pid) {if(!Owns(h,pid) || !PostMessage(h,0x10,UIntPtr.Zero,IntPtr.Zero))throw new Exception("Own window close failed");}
}
"@
if(Test-Path -LiteralPath $root){throw 'Fresh test destination was created by another process.'}
New-Item -ItemType Directory -Path $root -ErrorAction Stop|Out-Null
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind sandbox
$profile=Join-Path $root 'profile';$gameData=Join-Path $profile 'Eisplanet'
[IO.Directory]::CreateDirectory($gameData)|Out-Null
[IO.File]::WriteAllText((Join-Path $gameData 'einstellungen.toml'),'master = 0.0',[Text.UTF8Encoding]::new($false))
$proof=Join-Path $root 'receipt.json';$out=Join-Path $root 'game.stdout.log';$err=Join-Path $root 'game.stderr.log'
$png=Join-Path $gameData 'fotos/foto-0001/foto.png'
$proc=$null;$started=$false;$streams=@();$copies=@();$hwnd=[IntPtr]::Zero
$timer=[Diagnostics.Stopwatch]::StartNew()
function Read-Current {
    # Tracing may choose stdout or stderr; all proof events must occur in
    # order on ONE stream (do not glue together potentially unrelated partial receipts).
    $states=@(foreach($p in $out,$err){if(Test-Path -LiteralPath $p){
        $reader=[IO.StreamReader]::new([IO.File]::Open($p,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::ReadWrite))
        try{Read-Receipt $reader.ReadToEnd()}finally{$reader.Dispose()}
    }})
    $active=@($states|Where-Object Sky)
    if($active.Count-gt 1){throw 'Ambiguous ordinary sky log streams.'}
    if($active.Count-eq 1){return $active[0]}
}
function Wait-Stage([string]$label,[scriptblock]$check) {
    while($timer.Elapsed.TotalSeconds-lt $TimeoutSeconds){
        if(!$proc -or $proc.HasExited){throw "Game exited before $label."}
        Assert-NoOtherGame $proc.Id
        $r=Read-Current
        $v=&$check $r
        if($v){return $v}
        Start-Sleep -Milliseconds 180
    }
    throw "Timed out waiting for $label. No retry or focus override."
}
function Send-Key([uint32]$vk) {
    [E235PhotoWindow]::Key($hwnd,$proc.Id,$vk,$true)
    Start-Sleep -Milliseconds 180
    [E235PhotoWindow]::Key($hwnd,$proc.Id,$vk,$false)
}
try {
    Assert-NoOtherGame
    foreach($path in $out,$err){$streams+=,[IO.FileStream]::new($path,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::Read,1,$true)}
    $proc=[Diagnostics.Process]::new();$proc.StartInfo=New-ChildInfo $exe $wd $root $profile
    $started=$proc.Start();if(!$started){throw 'Could not start the one isolated game.'}
    $copies+=,$proc.StandardOutput.BaseStream.CopyToAsync($streams[0]);$copies+=,$proc.StandardError.BaseStream.CopyToAsync($streams[1])
    $null=Wait-Stage 'ordinary Volume static sky activation' {param($r) if($r.Sky){$r}}
    if(!(Test-Path -LiteralPath (Join-Path $profile '.eisplanet-test-profile') -PathType Leaf)){throw 'No actual E234 test profile claim.'}
    $claim=Get-Content -LiteralPath (Join-Path $profile '.eisplanet-test-profile') -Raw
    $marker=Get-Content -LiteralPath (Join-Path $root '.eisplanet-test-world') -Raw
    if($claim-ne $marker.Replace('EISPLANET_TEST_WORLD_V1','EISPLANET_TEST_PROFILE_V1') -or $claim -notmatch '(?m)^kind=sandbox\r?$'){throw 'Actual E234 profile claim does not match sandbox marker.'}
    # Give the genuine render pipeline time to settle; this is not a timing test.
    Start-Sleep -Seconds 4
    $hwnd=Wait-Stage 'focused owned primary game window' {param($r) $proc.Refresh();$h=$proc.MainWindowHandle;if([E235PhotoWindow]::Focused($h,$proc.Id)){$h}}
    Send-Key 0x79 # F10
    $null=Wait-Stage 'actual E183 photo transaction' {param($r) if($null-ne $r -and $null-ne $r.Epoch){$r}}
    Send-Key 0x7B # F12
    $result=Wait-Stage 'accepted actual isolated photo callback' {param($r) if($r.Photo){$r}}
    Assert-NoLink $png
    $file=[IO.File]::OpenRead($png)
    try{$pixels=Assert-PhotoPng $file $result.Photo.Width $result.Photo.Height}finally{$file.Dispose()}
    if(@(Get-ChildItem -LiteralPath (Join-Path $gameData 'fotos') -Directory -Force).Count-ne 1){throw 'Unexpected extra photo slots.'}
    $photoSha=(Get-FileHash -LiteralPath $png -Algorithm SHA256).Hash
    Send-Key 0x79 # F10 leave actual local transaction
    $result=Wait-Stage 'actual local transaction ended' {param($r) if($r.Ended){$r}}
    [E235PhotoWindow]::Close($hwnd,$proc.Id)
    if(!$proc.WaitForExit(10000) -or $proc.ExitCode-ne 0){throw 'Owned game did not exit cleanly.'}
    foreach($copy in $copies){[void]$copy.GetAwaiter().GetResult()}
    foreach($stream in $streams){$stream.Flush()}
    $result=Read-Current
    if(!$result.Ended -or !$result.Photo){throw 'Complete final native receipt missing.'}
    $report=[ordered]@{status='mechanical_native_pass_visual_review_pending';commit=$ExpectedCommit;exe_sha256=$ExpectedSha;asset_count=$actualFiles.Count;checked_assets_sha256=$assetHashes;mode='Sandbox';args='--solo --volume';ordinary_sky=$result.Sky;photo_epoch=$result.Epoch;dimensions="$($result.Photo.Width)x$($result.Photo.Height)";pixel_samples=$pixels;photo_sha256=$photoSha;photo='profile/Eisplanet/fotos/foto-0001/foto.png';exit_code=0}
    [IO.File]::WriteAllText($proof,($report|ConvertTo-Json -Depth 6)+"`n",[Text.UTF8Encoding]::new($false))
    'E235 DEFAULT mechanical native PASS; inspect original photo for actual sky visually. No normal-profile, final art or performance claim.'
}finally {
    if($started -and !$proc.HasExited){$proc.Kill();[void]$proc.WaitForExit(5000)}
    foreach($copy in $copies){try{[void]$copy.Wait(5000)}catch{}}
    foreach($stream in $streams){$stream.Dispose()}
    if($proc){$proc.Dispose()}
}
