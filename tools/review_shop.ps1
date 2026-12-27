# Explicit review of the real Bevy shop. Only the child process's window is
# addressed; no global mouse/keyboard injection or personal preference/save use.
param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [Parameter(Mandatory=$true)][string]$OutDir,
    [ValidateSet('mobile','bench','race')][string]$Case='mobile',
    [ValidatePattern('^\d+x\d+$')][string]$Size='1280x720'
)
$ErrorActionPreference='Stop'
$Exe=(Resolve-Path -LiteralPath $Exe).Path
$OutDir=[IO.Path]::GetFullPath($OutDir)
if(Test-Path -LiteralPath $OutDir){throw "New evidence directory required: $OutDir"}
[void](New-Item -ItemType Directory -Path $OutDir)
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
$proc=$null; $hwnd=[IntPtr]::Zero; $clock=[Diagnostics.Stopwatch]::StartNew(); $oldEnv=@{}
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
        if($proc.HasExited){throw "Game exited before $label; code $($proc.ExitCode)"}
        $f=Get-Frame
        if($null -ne $f -and (& $check $f)){return $f}
        Start-Sleep -Milliseconds 110
    }
    $last=Get-Frame; throw "Timeout $label; last state=$($last | ConvertTo-Json -Compress -Depth 4)"
}
function Native-Key([uint32]$vk){[E77Window]::Key($hwnd,$proc.Id,$vk,$true); Start-Sleep -Milliseconds 130; [E77Window]::Key($hwnd,$proc.Id,$vk,$false)}
function Native-Click([string]$key,[bool]$disabled=$false){
    $f=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Hits.ContainsKey($key) -and $a.Hits[$key].Disabled -eq $disabled} "clickable key=$key disabled=$disabled"
    $button=$f.Hits[$key]; Record "Mouse key=$key xy=$($button.X),$($button.Y) disabled=$disabled frame=$($f.Frame)"
    [E77Window]::Move($hwnd,$proc.Id,$button.X,$button.Y); Start-Sleep -Milliseconds 100
    [E77Window]::Click($hwnd,$proc.Id,$button.X,$button.Y,$true); Start-Sleep -Milliseconds 130
    [E77Window]::Click($hwnd,$proc.Id,$button.X,$button.Y,$false)
    return $f.Frame
}
function Native-Wheel([int]$delta){
    $f=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $null -ne $a.Area} 'visible scroll area'
    [E77Window]::Move($hwnd,$proc.Id,$f.Area.X,$f.Area.Y); Start-Sleep -Milliseconds 90
    [E77Window]::Wheel($hwnd,$proc.Id,$f.Area.X,$f.Area.Y,$delta)
    Start-Sleep -Milliseconds 240
    return $f.Frame
}
function Phase([string]$name,[int]$after){
    # Use the actual screenshot strip, not a reconstruction from layout data.
    $watch=[Diagnostics.Stopwatch]::StartNew()
    do {
        $file=Get-ChildItem -LiteralPath $sequence -Filter 'frame-*.png' -File | Where-Object { $_.Length -gt 1024 -and [int]($_.BaseName.Substring(6)) -ge $after } | Sort-Object Name -Descending | Select-Object -First 1
        if($file){break}; Start-Sleep -Milliseconds 110
    }while($watch.Elapsed.TotalSeconds -lt 5)
    if(!$file){throw "No phase image $name after frame $after"}
    Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $OutDir "$name.png")
    Record "Image $name.png <= $($file.Name)"
}
try {
    $envMap=@{LOCALAPPDATA=$data;APPDATA=$data;XDG_DATA_HOME=$data;EISPLANET_TEST_WORLD=$OutDir;EISPLANET_REVIEW_CASE="shop-review:$Case";EISPLANET_REVIEW_PNG=$png;EISPLANET_REVIEW_SEQUENCE=$sequence;EISPLANET_REVIEW_SIZE=$Size;EISPLANET_REVIEW_FRAMES='4800';RUST_LOG='info'}
    foreach($k in $envMap.Keys){$oldEnv[$k]=[Environment]::GetEnvironmentVariable($k,'Process');[Environment]::SetEnvironmentVariable($k,$envMap[$k],'Process')}
    $proc=Start-Process -FilePath $Exe -ArgumentList '--solo' -WorkingDirectory (Split-Path -Parent $Exe) -RedirectStandardError $log -RedirectStandardOutput (Join-Path $OutDir 'run.out') -PassThru
    foreach($k in $oldEnv.Keys){[Environment]::SetEnvironmentVariable($k,$oldEnv[$k],'Process')}; $oldEnv=@{}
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
    Record "Actual shop opened origin=$($opened.Origin) budget=$($opened.Budget) focus=$($opened.Focus)"; Phase '01-open' $opened.Frame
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
        $priorScroll=$unchanged.Area.Scroll; Phase '02-blocked-scroll' $unchanged.Frame
        [void](Native-Click 'shop:Tab(Ausruestung)')
        $other=Wait-Frame {param($a) $a.Hits.Keys -match 'jetpack' -and !$a.Hits.ContainsKey('shop:tool:feuerstock')} 'equipment tab'; Phase '03-equipment' $other.Frame
        [void](Native-Click 'shop:Tab(Werkzeuge)')
        $restored=Wait-Frame {param($a) $a.Hits.ContainsKey('shop:tool:feuerzeug') -and $a.Area -and [math]::Abs($a.Area.Scroll-$priorScroll) -le 3} 'tab scroll restored'
        Record "Wheel and tab restore scroll=$priorScroll->$($restored.Area.Scroll)"; Phase '04-restored' $restored.Frame
        [void](Native-Click 'shop:Close')
        $closedScroll=Wait-Frame {param($a) $a.Mode -eq 'Play'} 'close while scrolled'
        if($Case -eq 'bench'){
            [void](Wait-Frame {param($a) $a.Mode -eq 'Play' -and $a.Near} 'bench hint after close')
            Native-Key 0x46
        } else { Native-Key 0x42 }
        $reopenScroll=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Origin -eq $opened.Origin -and $a.Area -and [math]::Abs($a.Area.Scroll-$priorScroll) -le 3} 'close and reopen retains scroll'
        Record "Close and reopen preserved scroll=$priorScroll->$($reopenScroll.Area.Scroll)"; Phase '04b-reopened-scroll' $reopenScroll.Frame
        for($i=0;$i -lt 12;$i++){ $f=Get-Frame; if($f.Hits.ContainsKey('shop:tool:feuerstock')){break}; [void](Native-Wheel 120) }
    }
    [void](Native-Click 'shop:tool:feuerstock')
    if($Case -eq 'race'){
        $receipt=Wait-Frame {param($a) $a.Seq -gt 0 -and !$a.Ok -and $a.GuestOk -and $a.Firezeug -and !$a.Firestock -and [math]::Abs($a.Budget) -lt 1e-5} 'actual competing spend rejection'
        Record "Confirmed race: guest Feuerzeug true, local rejected, remaining=0, seq=$($receipt.Seq)"; Phase '05-host-rejection' $receipt.Frame
    } else {
        $receipt=Wait-Frame {param($a) $a.Seq -gt 0 -and $a.Ok -and $a.Firestock -and $a.Equipped -eq 'feuerstock' -and [math]::Abs($a.Budget) -lt 1e-5} 'actual mouse purchase confirmation'
        Record "Confirmed purchase from native click, budget=0 tool=$($receipt.Equipped) seq=$($receipt.Seq)"; Phase '05-purchase' $receipt.Frame
    }
    [void](Native-Click 'shop:Close')
    $closed=Wait-Frame {param($a) $a.Mode -eq 'Play' -and $a.Seq -eq $receipt.Seq} 'mouse Close'; Phase '06-closed' $closed.Frame
    Native-Key 0x42
    $reopened=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Origin -eq 'Mobile' -and $a.Seq -eq $receipt.Seq -and $a.Firestock -eq $receipt.Firestock -and $a.Firezeug -eq $receipt.Firezeug} 'mobile reopen same shared stock'
    Record "Mouse Close and B reopened same stock / receipt=$($reopened.Seq)"
    [IO.File]::WriteAllText([IO.Path]::ChangeExtension($png,'finish'),'finish')
    if(!$proc.WaitForExit(15000) -or $proc.ExitCode -ne 0 -or !(Test-Path -LiteralPath $png)){throw 'Capture did not complete successfully'}
    Record 'PASS: Actual game + targeted native HWND input; race is synthetic authority ordering, not physical Koop.'
} catch { Record "FAIL: $_"; throw }
finally {
    foreach($k in $oldEnv.Keys){[Environment]::SetEnvironmentVariable($k,$oldEnv[$k],'Process')}
    if($proc -and !$proc.HasExited){$proc.Kill(); [void]$proc.WaitForExit(5000)}
}
