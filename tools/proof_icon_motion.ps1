# E148 native interaction movie with process-only optional audio capture. Only the child process's window is
# addressed; no global mouse/keyboard injection or personal preference/save use.
param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [Parameter(Mandatory=$true)][string]$OutDir,
    [ValidateSet('motion','motion-reduced')][string]$Case='motion',
    [ValidatePattern('^\d+x\d+$')][string]$Size='853x480',
    [string]$AssetRoot=(Get-Location).Path,
    [string]$AudioExe=''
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
public static class E148Window {
  [StructLayout(LayoutKind.Sequential)] public struct Point { public int x,y; }
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int l,t,r,b; }
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint msg, UIntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Point p);
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint key,uint mode);
  static IntPtr XY(int x,int y) { return new IntPtr(unchecked((int)(((uint)y&65535)<<16 | ((uint)x&65535)))); }
  static void Post(IntPtr h,uint msg,uint w,IntPtr l) { if(!PostMessage(h,msg,new UIntPtr(w),l)) throw new Exception("PostMessage failed"); }
  public static void Check(IntPtr h,int pid) { uint actual; if(h==IntPtr.Zero || GetWindowThreadProcessId(h,out actual)==0 || actual!=(uint)pid) throw new Exception("Wrong game HWND/PID"); }
  public static void Move(IntPtr h,int pid,int x,int y) { Check(h,pid); var previous=SetThreadDpiAwarenessContext(new IntPtr(-4)); try { Rect r; if(!GetClientRect(h,out r) || x<0 || y<0 || x>=r.r || y>=r.b) throw new Exception("Out-of-client click: physical="+x+","+y+" client="+r.r+","+r.b); Post(h,0x200,0,XY(x,y)); } finally { if(previous!=IntPtr.Zero) SetThreadDpiAwarenessContext(previous); } }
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
function Native-Key([uint32]$vk){[E148Window]::Key($hwnd,$proc.Id,$vk,$true); Start-Sleep -Milliseconds 130; [E148Window]::Key($hwnd,$proc.Id,$vk,$false)}
function Native-Click([string]$key,[bool]$disabled=$false){
    $f=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Hits.ContainsKey($key) -and $a.Hits[$key].Disabled -eq $disabled} "clickable key=$key disabled=$disabled"
    $button=$f.Hits[$key]; Record "Mouse key=$key xy=$($button.X),$($button.Y) disabled=$disabled frame=$($f.Frame)"
    [E148Window]::Move($hwnd,$proc.Id,$button.X,$button.Y); Start-Sleep -Milliseconds 100
    [E148Window]::Click($hwnd,$proc.Id,$button.X,$button.Y,$true); Start-Sleep -Milliseconds 130
    [E148Window]::Click($hwnd,$proc.Id,$button.X,$button.Y,$false)
    return $f.Frame
}
function Native-Hover([string]$key) {
    $f=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Hits.ContainsKey($key)} "hoverable $key"
    $button=$f.Hits[$key]; [E148Window]::Move($hwnd,$proc.Id,$button.X,$button.Y)
    Record "Hover $key xy=$($button.X),$($button.Y) frame=$($f.Frame)"
}
$recorder=$null; $stop=Join-Path $OutDir 'audio.stop'; $ready=Join-Path $OutDir 'audio.ready'
try {
    $envMap=@{LOCALAPPDATA=$data;APPDATA=$data;XDG_DATA_HOME=$data;EISPLANET_TEST_WORLD=$OutDir;EISPLANET_REVIEW_CASE="shop-review:$Case";EISPLANET_REVIEW_PNG=$png;EISPLANET_REVIEW_SEQUENCE=$sequence;EISPLANET_REVIEW_SIZE=$Size;EISPLANET_REVIEW_FRAMES='4800';RUST_LOG='info';LUNEX_AUDIO_PROBE='1'}
    foreach($k in $envMap.Keys){$oldEnv[$k]=[Environment]::GetEnvironmentVariable($k,'Process');[Environment]::SetEnvironmentVariable($k,$envMap[$k],'Process')}
    $proc=Start-Process -FilePath $Exe -ArgumentList '--solo' -WorkingDirectory $AssetRoot -RedirectStandardError $log -RedirectStandardOutput (Join-Path $OutDir 'run.out') -PassThru
    foreach($k in $oldEnv.Keys){[Environment]::SetEnvironmentVariable($k,$oldEnv[$k],'Process')}; $oldEnv=@{}
    $initial=Wait-Frame {param($a) $a.Mode -eq 'Play'} 'fixture initialized' 20
    $proc.Refresh(); $hwnd=$proc.MainWindowHandle; [E148Window]::Check($hwnd,$proc.Id)
    Record "Build=$((Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash) case=$Case logical_size=$Size pid=$($proc.Id)"
    if($AudioExe){
        $audio=(Resolve-Path -LiteralPath $AudioExe).Path
        $wav=Join-Path $OutDir 'loopback.wav'
        $recorder=Start-Process -FilePath $audio -ArgumentList @($proc.Id,('"'+$wav+'"'),('"'+$ready+'"'),('"'+$stop+'"')) -WindowStyle Hidden -RedirectStandardOutput (Join-Path $OutDir 'audio.log') -RedirectStandardError (Join-Path $OutDir 'audio.err') -PassThru
        $watch=[Diagnostics.Stopwatch]::StartNew()
        while(!(Test-Path -LiteralPath $ready) -and !$recorder.HasExited -and $watch.Elapsed.TotalSeconds -lt 7){Start-Sleep -Milliseconds 100}
        if(!(Test-Path -LiteralPath $ready)){throw 'Process-only audio capture failed to initialize'}
        Record "Audio $(Get-Content -LiteralPath $ready -Raw)"
    }
    Native-Key 0x42
    $opened=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Hits.ContainsKey('shop:tool:feuerstock')} 'mobile shop actual open'
    Record "Open focus=$($opened.Focus) budget=$($opened.Budget)"
    # Separate actual native mouse hover from keyboard focus, then navigate quickly.
    Native-Hover 'shop:Tab(Automatisierung)'; Start-Sleep -Milliseconds 270
    $hovered=Get-Frame; Record "Mouse hover leaves focus=$($hovered.Focus)"
    if($hovered.Focus -ne $opened.Focus){throw 'Hover stole native keyboard focus'}
    for($i=0;$i -lt 4;$i++){Native-Key 0x09; Start-Sleep -Milliseconds 90}
    $tabbed=Get-Frame; Record "Keyboard fast tab focus=$($tabbed.Focus)"
    [void](Native-Click 'shop:Tab(Automatisierung)')
    [void](Wait-Frame {param($a) !$a.Hits.ContainsKey('shop:tool:feuerstock')} 'switch automation tab')
    [void](Native-Click 'shop:Tab(Werkzeuge)')
    [void](Wait-Frame {param($a) $a.Hits.ContainsKey('shop:tool:feuerstock') -and !$a.Hits['shop:tool:feuerstock'].Disabled} 'return tools tab')
    Native-Hover 'shop:tool:feuerstock'; Start-Sleep -Milliseconds 420
    [void](Native-Click 'shop:tool:feuerstock')
    $reject=Wait-Frame {param($a) $a.Seq -gt 0 -and !$a.Ok -and !$a.Firestock -and [math]::Abs($a.Budget) -lt 1e-5} 'normal host rejection'
    Record "Host reject seq=$($reject.Seq) frame=$($reject.Frame) focus=$($reject.Focus)"
    $restored=Wait-Frame {param($a) $a.Seq -eq $reject.Seq -and !$a.Ok -and !$a.Firestock -and $a.Hits.ContainsKey('shop:tool:feuerstock') -and !$a.Hits['shop:tool:feuerstock'].Disabled -and [math]::Abs($a.Budget-$opened.Budget) -lt 1e-5} 'restored test budget' 7
    Record "After rejection focus=$($restored.Focus) frame=$($restored.Frame)"
    if($restored.Focus -ne 'shop:tool:feuerstock'){throw 'Focus lost after rejected receipt'}
    Native-Key 0x0D
    $ok=Wait-Frame {param($a) $a.Seq -gt $reject.Seq -and $a.Ok -and $a.Firestock -and $a.Equipped -eq 'feuerstock' -and [math]::Abs($a.Budget) -lt 1e-5} 'real successful purchase'
    Record "Confirmed purchase seq=$($ok.Seq) frame=$($ok.Frame) focus=$($ok.Focus)"
    Start-Sleep -Milliseconds 1050
    $settled=Get-Frame; if($settled.Focus -ne 'shop:tool:feuerstock'){throw 'Buy->Equip lost logical native focus'}
    Record "Buy->Equip steady focus=$($settled.Focus) frame=$($settled.Frame)"
    # No repeated tone or visual cue when the same purchased card is rebuilt.
    [void](Native-Click 'shop:Tab(Automatisierung)'); [void](Wait-Frame {param($a) !$a.Hits.ContainsKey('shop:tool:feuerstock')} 'leave purchased tools tab')
    [void](Native-Click 'shop:Tab(Werkzeuge)'); $reopened=Wait-Frame {param($a) $a.Hits.ContainsKey('shop:tool:feuerstock') -and $a.Firestock -and $a.Ok -and $a.Seq -eq $ok.Seq} 'reopened purchased card same receipt'
    Start-Sleep -Milliseconds 750
    Record "Rebuilt purchased card frame=$($reopened.Frame); same receipt $($reopened.Seq)"
    if($recorder){[IO.File]::WriteAllText($stop,'finish'); if(!$recorder.WaitForExit(6000) -or $recorder.ExitCode -ne 0){throw 'Actual game audio recorder failed'} }
    [IO.File]::WriteAllText([IO.Path]::ChangeExtension($png,'finish'),'finish')
    if(!$proc.WaitForExit(15000) -or $proc.ExitCode -ne 0 -or !(Test-Path -LiteralPath $png)){throw 'Capture did not complete successfully'}
    Record 'PASS: Actual game + targeted native HWND interaction, genuine authority receipts.'
} catch { Record "FAIL: $_"; throw }
finally {
    foreach($k in $oldEnv.Keys){[Environment]::SetEnvironmentVariable($k,$oldEnv[$k],'Process')}
    if($recorder -and !$recorder.HasExited){[IO.File]::WriteAllText($stop,'finish'); if(!$recorder.WaitForExit(3000)){$recorder.Kill()}}
    if($proc -and !$proc.HasExited){$proc.Kill(); [void]$proc.WaitForExit(5000)}
}
