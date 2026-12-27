# Explicit review of the real Bevy shop. Only the child process's window is
# addressed; no global mouse/keyboard injection or personal preference/save use.
param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [Parameter(Mandatory=$true)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha,
    [Parameter(Mandatory=$true)][string]$OutDir,
    [ValidateSet('mobile','bench','race')][string]$Case='mobile',
    [ValidatePattern('^\d+x\d+$')][string]$Size='1280x720',
    [switch]$CozyCapture
)
$ErrorActionPreference='Stop'
if(!$IsWindows -or $PSVersionTable.PSVersion -lt [version]'7.4'){throw 'Windows / PowerShell 7.4+ required.'}
if($CozyCapture -and $Size -notin @('1280x720','2560x1080')){throw 'Cozy Shop gate calibrated only for 1280x720 or 2560x1080.'}
$Exe=(Resolve-Path -LiteralPath $Exe).Path
$sha=(Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
if($sha -ne $ExpectedSha){throw 'Frozen EXE SHA mismatch.'}
$game=[IO.Path]::GetDirectoryName($Exe)
$gameNames=@('eisplanet',[IO.Path]::GetFileNameWithoutExtension($Exe))|Sort-Object -Unique
if(@(Get-Process -Name $gameNames -ErrorAction SilentlyContinue).Count){throw 'Existing game detected; no review launched.'}
if(![IO.Path]::IsPathFullyQualified($OutDir)){throw 'Use an absolute local fresh review directory.'}
$OutDir=[IO.Path]::GetFullPath($OutDir)
if($OutDir -notmatch '^[A-Za-z]:\\' -or [IO.Path]::GetFileName($OutDir) -notmatch '^e(77|191)-[A-Za-z0-9._-]+$' -or (Test-Path -LiteralPath $OutDir) -or !(Test-Path -LiteralPath ([IO.Path]::GetDirectoryName($OutDir)) -PathType Container)){throw 'Use fresh local e77-* or e191-* evidence directory with an existing parent.'}
$parent=Get-Item -LiteralPath ([IO.Path]::GetDirectoryName($OutDir))
while($null-ne$parent){if($parent.Attributes-band [IO.FileAttributes]::ReparsePoint){throw 'Review root parent is a reparse point.'};$parent=$parent.Parent}
$required=@('balancing.toml','nature/manifest.toml')
if($CozyCapture){$required+=@('studio/cozy/menus/fieldbook.png','studio/cozy/menus/button-rest.png','studio/cozy/menus/button-primary.png','studio/cozy/menus/button-hot.png','studio/cozy/menus/button-down.png','studio/cozy/menus/button-disabled.png','studio/cozy/menus/focus-ring.png','studio/cozy/icons/manifest.json')}
$assets=[ordered]@{}
foreach($rel in $required){$p=Join-Path (Join-Path $game 'assets') $rel;if(!(Test-Path -LiteralPath $p -PathType Leaf)){throw "Frozen matching asset missing: $rel"};$assets[$rel]=(Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash}
[void][IO.Directory]::CreateDirectory($OutDir)
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $OutDir -Kind review
$sequence=(New-Item -ItemType Directory -Path (Join-Path $OutDir 'sequence')).FullName
$data=(New-Item -ItemType Directory -Path (Join-Path $OutDir 'userdata')).FullName
$log=Join-Path $OutDir 'run.err'; $report=Join-Path $OutDir 'result.txt'; $png=Join-Path $OutDir 'final.png'
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class E77Window {
  [StructLayout(LayoutKind.Sequential)] public struct Point { public int x,y; }
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int l,t,r,b; }
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint msg, UIntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Point p);
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint key,uint mode);
  static IntPtr XY(int x,int y) { return new IntPtr(unchecked((int)(((uint)y&65535)<<16 | ((uint)x&65535)))); }
  static void Post(IntPtr h,uint msg,uint w,IntPtr l) { if(!PostMessage(h,msg,new UIntPtr(w),l)) throw new Exception("PostMessage failed"); }
  public static void Check(IntPtr h,int pid) { uint actual; if(h==IntPtr.Zero || GetWindowThreadProcessId(h,out actual)==0 || actual!=(uint)pid) throw new Exception("Wrong game HWND/PID"); }
  public static void Move(IntPtr h,int pid,int x,int y) { Check(h,pid); Rect r; if(!GetClientRect(h,out r) || x<0 || y<0 || x>=r.r || y>=r.b) throw new Exception("Out-of-client click"); Post(h,0x200,0,XY(x,y)); }
  public static void Click(IntPtr h,int pid,int x,int y,bool down) { Move(h,pid,x,y); Post(h,down?0x201u:0x202u,down?1u:0u,XY(x,y)); }
  public static void Wheel(IntPtr h,int pid,int x,int y,int delta) { Move(h,pid,x,y); Point p=new Point{x=x,y=y}; if(!ClientToScreen(h,ref p)) throw new Exception("ClientToScreen failed"); Post(h,0x20A,unchecked((uint)(delta<<16)),XY(p.x,p.y)); }
  public static void Key(IntPtr h,int pid,uint key,bool down) { Check(h,pid); uint data=1u|(MapVirtualKey(key,0)<<16)|(down?0u:0xC0000000u); Post(h,down?0x100u:0x101u,key,new IntPtr(unchecked((int)data))); }
}
"@
$proc=$null; $hwnd=[IntPtr]::Zero; $clock=[Diagnostics.Stopwatch]::StartNew()
# Actual PS 7.7/.NET11 behavior: Remove-Item makes a variable absent rather
# than present-empty. Restore presence and value even on failed child launch.
function Invoke-ReviewEnvironment([hashtable]$values,[scriptblock]$launch) {
    $keys=@(@('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG') + @($values.Keys) +
        @(Get-ChildItem Env: | Where-Object {$_.Name -like 'EISPLANET_*' -or $_.Name -like 'LUNEX_*'} | ForEach-Object {$_.Name})) | Sort-Object -Unique
    $old=@{}
    foreach($k in $keys){$entry=Get-Item -LiteralPath "Env:$k" -ErrorAction SilentlyContinue;if($null-ne$entry){$old[$k]=[string]$entry.Value}}
    if($PSVersionTable.PSVersion -lt [version]'7.5' -and @($old.Values|Where-Object{$_ -eq ''}).Count){throw 'PowerShell 7.5+ required to preserve a present-empty environment entry.'}
    try{foreach($k in $keys){if(Test-Path -LiteralPath "Env:$k"){Remove-Item -LiteralPath "Env:$k"}};foreach($k in $values.Keys){Set-Item -LiteralPath "Env:$k" -Value $values[$k]}; &$launch}
    finally{foreach($k in $keys){if($old.ContainsKey($k)){Set-Item -LiteralPath "Env:$k" -Value $old[$k]}elseif(Test-Path -LiteralPath "Env:$k"){Remove-Item -LiteralPath "Env:$k"}}}
}
function Assert-OwnOnly {
    if(@(Get-Process -Name $gameNames -ErrorAction SilentlyContinue|Where-Object{!$proc -or $_.Id-ne$proc.Id}).Count){throw 'Foreign game detected; ending only runner-owned process.'}
}
[ordered]@{exe_sha256=$sha;assets_sha256=$assets;case=$Case;size=$Size;cozy=[bool]$CozyCapture}|ConvertTo-Json -Depth 4|Set-Content -LiteralPath (Join-Path $OutDir 'frozen.json') -Encoding utf8
if($CozyCapture){Add-Type -AssemblyName System.Drawing}
function Record([string]$text){ $text | Add-Content -LiteralPath $report -Encoding UTF8; Write-Host $text }
function Get-Frame {
    if(!(Test-Path -LiteralPath $log)){return $null}
    $lines=Get-Content -LiteralPath $log -Tail 240
    # The latest frame may still be written. Use the previous complete frame.
    $states=@($lines | Where-Object {$_ -match 'REVIEW SHOP state frame='})
    if($states.Count -lt 2){return $null}
    $line=$states[-2]
    if($line -notmatch 'frame=(\d+) mode=(\w+) origin=(\w+) budget=([\d.]+) firestock=(true|false) firezeug=(true|false) equipped=([^ ]+) near=(true|false) focus=(.*?) local_seq=(\d+) local_ok=(true|false) guest_ok=(true|false)'){return $null}
    $f=[pscustomobject]@{Frame=[int]$Matches[1];Mode=$Matches[2];Origin=$Matches[3];Budget=[double]$Matches[4];Firestock=($Matches[5] -eq 'true');Firezeug=($Matches[6] -eq 'true');Equipped=$Matches[7];Near=($Matches[8] -eq 'true');Focus=$Matches[9];Seq=[int]$Matches[10];Ok=($Matches[11] -eq 'true');GuestOk=($Matches[12] -eq 'true');Hits=@{};Area=$null}
    foreach($line in $lines){
        if($line -match "REVIEW SHOP hit frame=$($f.Frame) key=(.*?) x=(\d+) y=(\d+) disabled=(true|false)"){$f.Hits[$Matches[1]]=[pscustomobject]@{X=[int]$Matches[2];Y=[int]$Matches[3];Disabled=($Matches[4] -eq 'true')}}
        if($line -match "REVIEW SHOP area frame=$($f.Frame) x=(\d+) y=(\d+) scroll=([\d.]+) height=(\d+)"){$f.Area=[pscustomobject]@{X=[int]$Matches[1];Y=[int]$Matches[2];Scroll=[double]$Matches[3];Height=[int]$Matches[4]}}
    }
    return $f
}
function Wait-Frame([scriptblock]$check,[string]$label,[int]$timeout=8){
    $wait=[Diagnostics.Stopwatch]::StartNew()
    while($wait.Elapsed.TotalSeconds -lt $timeout -and $clock.Elapsed.TotalSeconds -lt 85){
        Assert-OwnOnly
        if($proc.HasExited){throw "Game exited before $label; code $($proc.ExitCode)"}
        $f=Get-Frame
        if($null -ne $f -and (& $check $f)){return $f}
        Start-Sleep -Milliseconds 110
    }
    $last=Get-Frame; throw "Timeout $label; last state=$($last | ConvertTo-Json -Compress -Depth 4)"
}
function Native-Key([uint32]$vk){Assert-OwnOnly;[E77Window]::Key($hwnd,$proc.Id,$vk,$true); Start-Sleep -Milliseconds 130; [E77Window]::Key($hwnd,$proc.Id,$vk,$false)}
function Native-Click([string]$key,[bool]$disabled=$false){
    $f=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Hits.ContainsKey($key) -and $a.Hits[$key].Disabled -eq $disabled} "clickable key=$key disabled=$disabled"
    Assert-OwnOnly
    $button=$f.Hits[$key]; Record "Mouse key=$key xy=$($button.X),$($button.Y) disabled=$disabled frame=$($f.Frame)"
    [E77Window]::Move($hwnd,$proc.Id,$button.X,$button.Y); Start-Sleep -Milliseconds 100
    [E77Window]::Click($hwnd,$proc.Id,$button.X,$button.Y,$true); Start-Sleep -Milliseconds 130
    [E77Window]::Click($hwnd,$proc.Id,$button.X,$button.Y,$false)
    return $f.Frame
}
function Native-Wheel([int]$delta){
    $f=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $null -ne $a.Area} 'visible scroll area'
    Assert-OwnOnly
    [E77Window]::Move($hwnd,$proc.Id,$f.Area.X,$f.Area.Y); Start-Sleep -Milliseconds 90
    [E77Window]::Wheel($hwnd,$proc.Id,$f.Area.X,$f.Area.Y,$delta)
    Start-Sleep -Milliseconds 240
    return $f.Frame
}
function Read-CozyWitness([string]$line) {
    $line=$line -replace '\x1b\[[0-?]*[ -/]*[@-~]',''
    if($line -notmatch 'REVIEW COZY SHOP witness frame=(\d+) size=(\d+x\d+) state=(\S+) regions=(\S+)$'){return $null}
    $frame=[int]$Matches[1];$dims=$Matches[2];$stateText=$Matches[3];$regionText=$Matches[4]
    $state=$stateText.Split(',');if($state.Count-ne 9){return $null}
    if($state[0]-notin @('Mobile','Workbench') -or $state[2]-notin @('true','false') -or $state[3]-notin @('true','false') -or $state[6]-notin @('true','false') -or $state[7]-notin @('true','false')){return $null}
    $rects=@{}
    foreach($entry in $regionText.Split('|')){
        if($entry-notmatch '^([a-z-]+)@(\d+),(\d+),(\d+),(\d+),(\d+),(title|paper|action|card|disabled)$'){return $null}
        $name=$Matches[1];if($rects.ContainsKey($name)){return $null}
        $rects[$name]=[pscustomobject]@{Id=$Matches[2];X0=[int]$Matches[3];Y0=[int]$Matches[4];X1=[int]$Matches[5];Y1=[int]$Matches[6];Kind=$Matches[7]}
    }
    foreach($name in @('title','origin','account','money','close','tools','gear')){if(!$rects.ContainsKey($name)){return $null}}
    $inv=[Globalization.CultureInfo]::InvariantCulture
    try {$balance=[double]::Parse($state[1],$inv);$seq=[int]$state[5];$scroll=[double]::Parse($state[8],$inv)}catch{return $null}
    if(![double]::IsFinite($balance)-or![double]::IsFinite($scroll)){return $null}
    [pscustomobject]@{Frame=$frame;Size=$dims;Token="$dims $stateText $regionText";Origin=$state[0];Budget=$balance;Firestock=($state[2]-eq'true');Firezeug=($state[3]-eq'true');Equipped=$state[4];Seq=$seq;Ok=($state[6]-eq'true');GuestOk=($state[7]-eq'true');Scroll=$scroll;Regions=$rects}
}
function Matches-CozyPhase($w,$snapshot,[string]$entry,[string]$size) {
    if(!($null-ne$w -and $w.Size-eq$size -and $w.Frame-ge$snapshot.Frame -and $w.Origin-eq$snapshot.Origin -and [math]::Abs($w.Budget-$snapshot.Budget)-lt 1e-5 -and $w.Firestock-eq$snapshot.Firestock -and $w.Firezeug-eq$snapshot.Firezeug -and $w.Equipped-eq$snapshot.Equipped -and $w.Seq-eq$snapshot.Seq -and $w.Ok-eq$snapshot.Ok -and $w.GuestOk-eq$snapshot.GuestOk -and $snapshot.Area -and [math]::Abs($w.Scroll-$snapshot.Area.Scroll)-le 3 -and $w.Regions.ContainsKey($entry) -and $w.Regions.ContainsKey("$entry-card"))){return $false}
    # Where the native phase also has the actual click target in its complete
    # state frame, its disabled flag must agree with the semantic pixel mode.
    $key=switch($entry){'stock'{'shop:tool:feuerstock'} 'lighter'{'shop:tool:feuerzeug'} 'jet'{@($snapshot.Hits.Keys|Where-Object{$_ -like 'shop-entry:*jetpack*'})|Select-Object -First 1}}
    if($key -and $snapshot.Hits -and $snapshot.Hits.ContainsKey($key)){
        if($snapshot.Hits[$key].Disabled -ne ($w.Regions[$entry].Kind-eq'disabled')){return $false}
    }
    return $true
}
function Measure-CozyPixels($bmp,[int[]]$r,[int]$stride=1) {
    if($r[0]-lt 0 -or $r[1]-lt 0 -or $r[2]-gt $bmp.Width -or $r[3]-gt $bmp.Height -or $r[0]-ge$r[2] -or $r[1]-ge$r[3]){throw 'Invalid physical ROI.'}
    $paper=0;$ink=0;$tint=0;$disabled=0;$muted=0;$dark=0;$n=0
    for($y=$r[1];$y-lt$r[3];$y+=$stride){for($x=$r[0];$x-lt$r[2];$x+=$stride){
        $c=$bmp.GetPixel($x,$y);$a=[int]$c.R;$b=[int]$c.G;$d=[int]$c.B;$n++
        $p=$a-ge230-and$b-ge205-and$d-ge150-and$d-le237-and($a-$b)-ge5-and($b-$d)-ge12
        $i=$a-le58-and$b-ge32-and$b-le110-and$d-ge35-and$d-le115-and($b-$a)-ge12-and[math]::Abs($b-$d)-le25
        $rust=$a-ge95-and$a-le165-and$b-ge32-and$b-le86-and$d-ge20-and$d-le80-and($a-$b)-ge30
        $amber=$a-ge215-and$b-ge145-and$b-le220-and$d-ge60-and$d-le160-and($a-$b)-ge18-and($b-$d)-ge20
        $mint=$a-ge145-and$a-le225-and$b-ge175-and$b-le245-and$d-ge155-and$d-le237-and($b-$a)-ge8-and($b-$d)-ge0-and($b-$d)-le32-and([math]::Max($a,[math]::Max($b,$d))-[math]::Min($a,[math]::Min($b,$d)))-le65
        $dis=$a-ge190-and$a-le240-and$b-ge180-and$b-le235-and$d-ge155-and$d-le220-and($a-$b)-ge-5-and($a-$b)-le25-and($b-$d)-ge5-and($b-$d)-le38
        $mi=$a-le110-and$b-le120-and$d-le110-and($b-$a)-ge-10-and($b-$a)-le35-and[math]::Abs($b-$d)-le30
        if($p){$paper++};if($i){$ink++};if($amber-or$mint){$tint++};if($dis){$disabled++};if($mi){$muted++};if($i-or$rust-or$mi){$dark++}
    }}
    [pscustomobject]@{Paper=$paper/$n;Ink=$ink/$n;Tint=$tint/$n;Disabled=$disabled/$n;Muted=$muted/$n;Dark=$dark/$n;DarkPixels=$dark;InkPixels=$ink;MutedPixels=$muted}
}
function Test-CozyImage([string]$path,$w,[string]$entry,[string]$size) {
    $img=[Drawing.Bitmap]::new($path)
    try{
        if("$($img.Width)x$($img.Height)"-ne$size -or $w.Size-ne$size){return $false}
        $left=[int]($img.Width/2-540);$top=[int]($img.Height/2-340)
        $head=Measure-CozyPixels $img @(($left+70),($top+38),($left+1015),($top+112)) 3
        $body=Measure-CozyPixels $img @(($left+70),($top+150),($left+1015),($top+595)) 3
        if($head.Paper-lt .30 -or ($body.Paper+$body.Tint+$body.Disabled)-lt .40){return $false}
        foreach($key in @('title','origin','account','money','close','tools','gear',$entry,"$entry-card")){
            $r=$w.Regions[$key];if(!$r -or $r.X0-lt($left+45) -or $r.X1-gt($left+1040) -or $r.Y0-lt($top+20) -or $r.Y1-gt($top+663)){return $false}
            $m=Measure-CozyPixels $img @($r.X0,$r.Y0,$r.X1,$r.Y1)
            $ok=switch($r.Kind){
                'title' {$m.Paper-ge .25 -and $m.Ink-ge .04 -and $m.InkPixels-ge 20}
                'paper' {$m.Paper-ge .25 -and $m.Dark-ge .015 -and $m.DarkPixels-ge 8}
                'action' {$m.Tint-ge .40 -and $m.Ink-ge .01 -and $m.InkPixels-ge 10}
                'disabled' {$m.Disabled-ge .35 -and $m.Muted-ge .01 -and $m.MutedPixels-ge 6}
                'card' {($m.Paper+$m.Tint+$m.Disabled)-ge .40 -and $m.Dark-ge .015 -and $m.DarkPixels-ge 10}
                default {$false}
            }
            if(!$ok){return $false}
        }
        return $true
    }finally{$img.Dispose()}
}
function Cozy-Phase([string]$name,$snapshot) {
    $entry=switch($name){'02-blocked-scroll'{'lighter'} '04-restored'{'lighter'} '04b-reopened-scroll'{'lighter'} '03-equipment'{'jet'} default{'stock'}}
    $watch=[Diagnostics.Stopwatch]::StartNew();$seen=@{}
    while($watch.Elapsed.TotalSeconds-lt 12 -and $clock.Elapsed.TotalSeconds-lt 85){
        Assert-OwnOnly;if($proc.HasExited){throw "Game exited before Cozy phase $name"}
        $all=@(Get-Content -LiteralPath $log -Tail 3500|ForEach-Object{Read-CozyWitness $_}|Where-Object{$_})
        for($i=0;$i+1-lt$all.Count;$i++){
            $a=$all[$i];$b=$all[$i+1]
            if($seen.ContainsKey($a.Frame) -or $b.Frame-ne($a.Frame+24) -or $a.Token-cne$b.Token -or !(Matches-CozyPhase $a $snapshot $entry $Size)){continue}
            $file=Join-Path $sequence ('frame-{0:00000}.png' -f $a.Frame)
            if(!(Test-Path -LiteralPath $file -PathType Leaf)){continue}
            try{$ok=Test-CozyImage $file $a $entry $Size}catch{continue}
            $seen[$a.Frame]=$true
            if(!$ok){Record "Cozy rejected $name frame=$($a.Frame) (actual readback color/geometry gate)";continue}
            $destination=Join-Path $OutDir "$name.png"
            if(Test-Path -LiteralPath $destination){throw 'Evidence already exists.'}
            $hash=(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
            Copy-Item -LiteralPath $file -Destination $destination
            if((Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash-ne$hash){throw 'Original image copy mismatch.'}
            Record "Cozy PASS $name frame=$($a.Frame) stable_next=$($b.Frame) entry=$entry SHA256=$hash"
            Record "Cozy witness $($a.Token)"
            return
        }
        Start-Sleep -Milliseconds 110
    }
    throw "Cozy phase $name did not produce actual matched state/glyph/painted original frame."
}
function Phase([string]$name,$snapshot){
    if($CozyCapture -and $snapshot.Mode-eq'Shop'){Cozy-Phase $name $snapshot;return}
    $after=[int]$snapshot.Frame
    # Use the actual screenshot strip, not a reconstruction from layout data.
    $watch=[Diagnostics.Stopwatch]::StartNew()
    do {
        Assert-OwnOnly
        $file=Get-ChildItem -LiteralPath $sequence -Filter 'frame-*.png' -File | Where-Object { $_.Length -gt 1024 -and [int]($_.BaseName.Substring(6)) -ge $after } | Sort-Object Name -Descending | Select-Object -First 1
        if($file){break}; Start-Sleep -Milliseconds 110
    }while($watch.Elapsed.TotalSeconds -lt 5)
    if(!$file){throw "No phase image $name after frame $after"}
    Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $OutDir "$name.png")
    Record "Image $name.png <= $($file.Name)"
}
try {
    Assert-OwnOnly
    $envMap=@{LOCALAPPDATA=$data;APPDATA=$data;XDG_DATA_HOME=$data;EISPLANET_TEST_WORLD=$OutDir;EISPLANET_REVIEW_CASE="shop-review:$Case";EISPLANET_REVIEW_PNG=$png;EISPLANET_REVIEW_SEQUENCE=$sequence;EISPLANET_REVIEW_SIZE=$Size;EISPLANET_REVIEW_FRAMES='4800';RUST_LOG='info';BEVY_ASSET_ROOT=$game}
    if($CozyCapture){$envMap['EISPLANET_E191_COZY_SHOP_CAPTURE']='1'}
    # Native renderer window is required for HWND messages; no foreground
    # activation, global SendInput, mouse movement, or unrelated HWND.
    $proc=Invoke-ReviewEnvironment $envMap {Start-Process -FilePath $Exe -ArgumentList '--solo' -WorkingDirectory $game -RedirectStandardError $log -RedirectStandardOutput (Join-Path $OutDir 'run.out') -PassThru}
    $initial=Wait-Frame {param($a) $a.Mode -eq 'Play' -and ($Case -ne 'bench' -or $a.Near)} 'fixture initialized' 20
    $proc.Refresh(); $hwnd=$proc.MainWindowHandle; [E77Window]::Check($hwnd,$proc.Id)
    Record "Build=$((Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash) case=$Case size=$Size pid=$($proc.Id)"
    if($Case -eq 'bench'){
        if(!$initial.Near){throw 'Bench fixture did not produce actual F proximity hint'}
        Native-Key 0x46
        $opened=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Origin -eq 'Workbench' -and $a.Hits.ContainsKey('shop:tool:feuerstock')} 'F workbench'
    } else {
        if($initial.Near){throw 'Mobile fixture starts too near the bench'}
        Native-Key 0x46
        $outside=Wait-Frame {param($a) $a.Frame -gt ($initial.Frame+30) -and $a.Mode -eq 'Play'} 'F rejected outside reach'
        Record 'F outside reach left Play unchanged'
        Native-Key 0x42
        $opened=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Origin -eq 'Mobile' -and $a.Hits.ContainsKey('shop:tool:feuerstock')} 'B mobile shop'
    }
    Record "Actual shop opened origin=$($opened.Origin) budget=$($opened.Budget) focus=$($opened.Focus)"; Phase '01-open' $opened
    if($Case -ne 'race'){
        # Native keyboard navigation must remain available, before switching
        # back to the real mouse for the rest of the interaction.
        Native-Key 0x09
        $tabbed=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Focus -ne '-' -and $a.Focus -ne $opened.Focus -and $a.Frame -gt $opened.Frame} 'native Tab moves focus'
        Record "Keyboard Tab moved focus $($opened.Focus) -> $($tabbed.Focus)"
        # Mouse click on a disabled, already equipped tool must not send a buy.
        $clicked=Native-Click 'shop:tool:atem' $true
        $blocked=Wait-Frame {param($a) $a.Frame -gt ($clicked+24) -and $a.Seq -eq 0 -and !$a.Firestock -and [math]::Abs($a.Budget-$opened.Budget) -lt 1e-5} 'disabled click no purchase'
        Record 'Disabled equipped Atem click left the ledger and receipt unchanged'
        # Real wheel over list, not a direct change to ScrollPosition.
        for($i=0;$i -lt 6;$i++){[void](Native-Wheel -120); $f=Get-Frame; if($f.Area -and $f.Area.Scroll -gt 20 -and $f.Hits.ContainsKey('shop:tool:feuerzeug')){break}}
        $scrolled=Wait-Frame {param($a) $a.Area -and $a.Area.Scroll -gt 20 -and $a.Hits.ContainsKey('shop:tool:feuerzeug')} 'wheel scroll to locked Feuerzeug'
        if(!$scrolled.Hits['shop:tool:feuerzeug'].Disabled){throw 'Unaffordable Feuerzeug unexpectedly enabled'}
        $clicked=Native-Click 'shop:tool:feuerzeug' $true
        $unchanged=Wait-Frame {param($a) $a.Frame -gt ($clicked+24) -and $a.Seq -eq 0 -and !$a.Firezeug -and [math]::Abs($a.Budget-$opened.Budget) -lt 1e-5} 'unaffordable click unchanged'
        $priorScroll=$unchanged.Area.Scroll; Phase '02-blocked-scroll' $unchanged
        [void](Native-Click 'shop:Tab(Ausruestung)')
        $other=Wait-Frame {param($a) $a.Hits.Keys -match 'jetpack' -and !$a.Hits.ContainsKey('shop:tool:feuerstock')} 'equipment tab'; Phase '03-equipment' $other
        [void](Native-Click 'shop:Tab(Werkzeuge)')
        $restored=Wait-Frame {param($a) $a.Hits.ContainsKey('shop:tool:feuerzeug') -and $a.Area -and [math]::Abs($a.Area.Scroll-$priorScroll) -le 3} 'tab scroll restored'
        Record "Wheel and tab restore scroll=$priorScroll->$($restored.Area.Scroll)"; Phase '04-restored' $restored
        [void](Native-Click 'shop:Close')
        $closedScroll=Wait-Frame {param($a) $a.Mode -eq 'Play'} 'close while scrolled'
        if($Case -eq 'bench'){
            [void](Wait-Frame {param($a) $a.Mode -eq 'Play' -and $a.Near} 'bench hint after close')
            Native-Key 0x46
        } else { Native-Key 0x42 }
        $reopenScroll=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Origin -eq $opened.Origin -and $a.Area -and [math]::Abs($a.Area.Scroll-$priorScroll) -le 3} 'close and reopen retains scroll'
        Record "Close and reopen preserved scroll=$priorScroll->$($reopenScroll.Area.Scroll)"; Phase '04b-reopened-scroll' $reopenScroll
        for($i=0;$i -lt 12;$i++){ $f=Get-Frame; if($f.Hits.ContainsKey('shop:tool:feuerstock')){break}; [void](Native-Wheel 120) }
    }
    [void](Native-Click 'shop:tool:feuerstock')
    if($Case -eq 'race'){
        $receipt=Wait-Frame {param($a) $a.Seq -gt 0 -and !$a.Ok -and $a.GuestOk -and $a.Firezeug -and !$a.Firestock -and [math]::Abs($a.Budget) -lt 1e-5} 'actual competing spend rejection'
        Record "Confirmed race: guest Feuerzeug true, local rejected, remaining=0, seq=$($receipt.Seq)"; Phase '05-host-rejection' $receipt
    } else {
        $receipt=Wait-Frame {param($a) $a.Seq -gt 0 -and $a.Ok -and $a.Firestock -and $a.Equipped -eq 'feuerstock' -and [math]::Abs($a.Budget) -lt 1e-5} 'actual mouse purchase confirmation'
        Record "Confirmed purchase from native click, budget=0 tool=$($receipt.Equipped) seq=$($receipt.Seq)"; Phase '05-purchase' $receipt
    }
    [void](Native-Click 'shop:Close')
    $closed=Wait-Frame {param($a) $a.Mode -eq 'Play' -and $a.Seq -eq $receipt.Seq} 'mouse Close'; Phase '06-closed' $closed
    Native-Key 0x42
    $reopened=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Origin -eq 'Mobile' -and $a.Seq -eq $receipt.Seq -and $a.Firestock -eq $receipt.Firestock -and $a.Firezeug -eq $receipt.Firezeug} 'mobile reopen same shared stock'
    Record "Mouse Close and B reopened same stock / receipt=$($reopened.Seq)"
    Assert-OwnOnly
    [IO.File]::WriteAllText([IO.Path]::ChangeExtension($png,'finish'),'finish')
    if(!$proc.WaitForExit(15000) -or $proc.ExitCode -ne 0 -or !(Test-Path -LiteralPath $png)){throw 'Capture did not complete successfully'}
    if($CozyCapture){Record 'Cozy phase pixel/semantic gates completed; original screenshots still require visual review.'}
    Record 'PASS: Actual game + targeted native HWND input; race is synthetic authority ordering, not physical Koop.'
} catch { Record "FAIL: $_"; throw }
finally {
    if($proc -and !$proc.HasExited){$proc.Kill(); [void]$proc.WaitForExit(5000)}
}
