# Windows native audition + process-only WASAPI; no mic or desktop loopback.
# Run from repository root (or pass -Repo). This launches a visible native test scene.
# Recorder is the existing audited E148 helper built from tools/review_process_audio.cpp.
param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [Parameter(Mandatory=$true)][string]$Recorder,
    [Parameter(Mandatory=$true)][string]$Output,
    [string]$Repo=(Resolve-Path "$PSScriptRoot\..\..\..").Path
)
$ErrorActionPreference='Stop'
$Exe=(Resolve-Path -LiteralPath $Exe).Path
$Recorder=(Resolve-Path -LiteralPath $Recorder).Path
$Output=[IO.Path]::GetFullPath($Output)
if ((Split-Path $Exe -Leaf) -ne 'eisplanet.exe') { throw 'The existing process-only recorder accepts eisplanet.exe; copy the immutable E180 example into its own private directory with this exact name.' }
if (Test-Path -LiteralPath $Output) { throw 'Fresh output directory required.' }
$parent=Split-Path -Parent $Output
if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent | Out-Null }
$logBase=$Output+'.launcher'
$stdout=$logBase+'.stdout.log'
$stderr=$logBase+'.stderr.log'
$g=$null; $r=$null
$q=[char]34
try {
    # Explicit native review window; no user app or system volume changes.
    $g=Start-Process -FilePath $Exe -ArgumentList @(($q+$Output+$q),'--capture') -WorkingDirectory $Repo -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
    $until=(Get-Date).AddSeconds(32)
    while (-not (Test-Path -LiteralPath "$Output\fixture.ready")) {
        if ($g.HasExited -or (Get-Date) -ge $until) { throw 'Native fixture never became ready.' }
        Start-Sleep -Milliseconds 100
    }
    $r=Start-Process -FilePath $Recorder -ArgumentList @([string]$g.Id,($q+"$Output\process.wav"+$q),($q+"$Output\audio.ready"+$q),($q+"$Output\audio.stop"+$q)) -WindowStyle Hidden -RedirectStandardOutput ($logBase+'.wasapi.log') -RedirectStandardError ($logBase+'.wasapi.err') -PassThru
    $until=(Get-Date).AddSeconds(48)
    while (-not (Test-Path -LiteralPath "$Output\done.txt")) {
        if ($g.HasExited -or (Get-Date) -ge $until) { throw 'Native route did not finish.'}
        if ($r.HasExited) { throw 'Process-only recorder exited early.'}
        Start-Sleep -Milliseconds 80
    }
    if (-not $g.WaitForExit(6000)) {throw 'Native process did not exit after route.'}
    if (-not $r.WaitForExit(6000)) {throw 'Capture did not finalize after route.'}
    if ($g.ExitCode -ne 0 -or $r.ExitCode -ne 0) {throw 'Non-zero native/capture exit.'}
    Copy-Item -LiteralPath $stdout,$stderr,($logBase+'.wasapi.log'),($logBase+'.wasapi.err') -Destination $Output
    Get-FileHash -LiteralPath $Exe,$Recorder | ForEach-Object {"$($_.Hash.ToLowerInvariant()) $($_.Path)"} | Set-Content -LiteralPath "$Output\executables.sha256" -Encoding ascii
    Get-Content -LiteralPath "$Output\done.txt","$logBase.wasapi.log"
} finally {
    # Only these two explicitly launched PID handles may be stopped on failed run.
    foreach($p in @($g,$r)) { if ($p -and -not $p.HasExited) { $p.Kill(); $p.WaitForExit() } }
}
