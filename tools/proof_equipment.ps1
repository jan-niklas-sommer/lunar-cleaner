# E146 review of the real Bevy equipment catalogue. Only the child process's window is
# addressed; no global mouse/keyboard injection or personal preference/save use.
param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [Parameter(Mandatory=$true)][string]$OutDir,
    [Parameter(Mandatory=$true)][string]$Cwd,
    [ValidatePattern('^\d+x\d+$')][string]$Size='1280x720',
    [switch]$DeepCatalogue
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
public static class E146Window {
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint msg, UIntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint key,uint mode);
  static void Post(IntPtr h,uint msg,uint w,IntPtr l) { if(!PostMessage(h,msg,new UIntPtr(w),l)) throw new Exception("PostMessage failed"); }
  public static void Check(IntPtr h,int pid) { uint actual; if(h==IntPtr.Zero || GetWindowThreadProcessId(h,out actual)==0 || actual!=(uint)pid) throw new Exception("Wrong game HWND/PID"); }
  public static void Key(IntPtr h,int pid,uint key,bool down) { Check(h,pid); uint data=1u|(MapVirtualKey(key,0)<<16)|((key>=0x21u && key<=0x28u)?0x01000000u:0u)|(down?0u:0xC0000000u); Post(h,down?0x100u:0x101u,key,new IntPtr(unchecked((int)data))); }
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
function Native-Key([uint32]$vk){[E146Window]::Key($hwnd,$proc.Id,$vk,$true); Start-Sleep -Milliseconds 130; [E146Window]::Key($hwnd,$proc.Id,$vk,$false)}
function Native-Select([string]$key){
    for($i=0;$i -lt 24;$i++){
        $f=Get-Frame
        if($f -and $f.Focus -eq $key){
            Record "Keyboard select $key frame=$($f.Frame)"
            Native-Key 0x0D
            return $f.Frame
        }
        Native-Key 0x09
        Start-Sleep -Milliseconds 110
    }
    throw "Unable to focus $key via native tab navigation"
}
function Test-Pages([string]$prefix){
    $seen=[Collections.Generic.HashSet[string]]::new()
    for($i=0;$i -lt 12;$i++){
        $f=Get-Frame; if(!$f -or !$f.Area){break}
        foreach($k in $f.Hits.Keys){if($k -match '^shop:tool:|^shop-entry:Buy'){[void]$seen.Add($k)}}
        if($i -gt 0){Phase ("$prefix-page-{0:00}" -f $i) ($f.Frame+24)}
        $prior=$f.Area.Scroll
        Native-Key 0x22
        Start-Sleep -Milliseconds 200
        $watch=[Diagnostics.Stopwatch]::StartNew(); $next=$null
        do {$next=Get-Frame; if($next -and $next.Area -and $next.Area.Scroll -gt $prior+1){break}; Start-Sleep -Milliseconds 80}while($watch.Elapsed.TotalSeconds -lt 1.5)
        if(!$next -or !$next.Area -or $next.Area.Scroll -le $prior+1){break}
    }
    Record "Deep catalogue ${prefix}: $($seen.Count) visible entry IDs = $($seen -join '; ')"
    Native-Key 0x24; Start-Sleep -Milliseconds 300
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
    $envMap=@{LOCALAPPDATA=$data;APPDATA=$data;XDG_DATA_HOME=$data;EISPLANET_TEST_WORLD=$OutDir;EISPLANET_REVIEW_CASE='shop-review:mobile';EISPLANET_REVIEW_PNG=$png;EISPLANET_REVIEW_SEQUENCE=$sequence;EISPLANET_REVIEW_SIZE=$Size;EISPLANET_REVIEW_FRAMES='4800';RUST_LOG='info'}
    foreach($k in $envMap.Keys){$oldEnv[$k]=[Environment]::GetEnvironmentVariable($k,'Process');[Environment]::SetEnvironmentVariable($k,$envMap[$k],'Process')}
    $proc=Start-Process -FilePath $Exe -ArgumentList '--solo' -WorkingDirectory $Cwd -RedirectStandardError $log -RedirectStandardOutput (Join-Path $OutDir 'run.out') -PassThru
    foreach($k in $oldEnv.Keys){[Environment]::SetEnvironmentVariable($k,$oldEnv[$k],'Process')}; $oldEnv=@{}
    $initial=Wait-Frame {param($a) $a.Mode -eq 'Play'} 'fixture initialized' 45
    $proc.Refresh(); $hwnd=$proc.MainWindowHandle; [E146Window]::Check($hwnd,$proc.Id)
    Record "Build=$((Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash) size=$Size pid=$($proc.Id)"
    Native-Key 0x42
    $opened=Wait-Frame {param($a) $a.Mode -eq 'Shop' -and $a.Origin -eq 'Mobile' -and $a.Hits.ContainsKey('shop:tool:feuerstock')} 'mobile tool shop' 20
    Phase '01-tools' ($opened.Frame+24)
    if($DeepCatalogue){Test-Pages 'tools'}
    [void](Native-Select 'shop:Tab(Fahrzeuge)')
    $vehicles=Wait-Frame {param($a) $a.Hits.Keys -match 'g_klasse' -and !$a.Hits.ContainsKey('shop:tool:feuerstock')} 'vehicles tab' 20
    Phase '02-vehicles' ($vehicles.Frame+24)
    if($DeepCatalogue){Test-Pages 'vehicles'}
    [void](Native-Select 'shop:Tab(Werkzeuge)')
    $tools=Wait-Frame {param($a) $a.Hits.ContainsKey('shop:tool:feuerstock')} 'restored tool shop' 10
    [void](Native-Select 'shop:tool:feuerstock')
    $receipt=Wait-Frame {param($a) $a.Seq -gt 0 -and $a.Ok -and $a.Firestock -and $a.Equipped -eq 'feuerstock' -and [math]::Abs($a.Budget) -lt 1e-5} 'actual keyboard purchase confirmation' 15
    Record "Confirmed purchase from native focused Enter, budget=0 tool=$($receipt.Equipped) seq=$($receipt.Seq)"
    Phase '04-purchase' ($receipt.Frame+24)
    [void](Native-Select 'shop:Close')
    $closed=Wait-Frame {param($a) $a.Mode -eq 'Play' -and $a.Equipped -eq 'feuerstock' -and $a.Seq -eq $receipt.Seq} 'keyboard Close' 15
    Phase '05-tool-hud' ($closed.Frame+24)
    [IO.File]::WriteAllText([IO.Path]::ChangeExtension($png,'finish'),'finish')
    if(!$proc.WaitForExit(30000) -or $proc.ExitCode -ne 0 -or !(Test-Path -LiteralPath $png)){throw 'Capture did not complete successfully'}
    Record 'PASS: Actual game + targeted native HWND input; both catalogue tabs and tool purchase verified.'
} catch { Record "FAIL: $_"; throw }
finally {
    foreach($k in $oldEnv.Keys){[Environment]::SetEnvironmentVariable($k,$oldEnv[$k],'Process')}
    if($proc -and !$proc.HasExited){$proc.Kill(); [void]$proc.WaitForExit(5000)}
}