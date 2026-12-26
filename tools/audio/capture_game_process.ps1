# Windows build 20348+/11, exact review process only. No fallback to system
# endpoint recording and no microphone, volume, mute or other app access.
[CmdletBinding()]
param(
    [int]$TargetProcessId,
    [string]$ExpectedExe,
    [string]$OutputWav,
    [ValidateRange(1,180)][int]$Seconds=20,
    [switch]$CompileOnly
)
$ErrorActionPreference='Stop'
if(-not $CompileOnly){
    if(-not $TargetProcessId -or -not $ExpectedExe -or -not $OutputWav){throw 'Explicit exact review PID, EXE and new WAV path required.'}
    $process=Get-Process -Id $TargetProcessId -ErrorAction Stop
    $exe=[IO.Path]::GetFullPath($ExpectedExe)
    if([IO.Path]::GetFileName($exe) -ine 'eisplanet.exe' -or $process.MainModule.FileName -ine $exe){throw 'Target must be the exact EISPLANET review EXE.'}
    if(Test-Path -LiteralPath $OutputWav){throw 'Output already exists; not overwriting.'}
}
Add-Type -Path (Join-Path $PSScriptRoot 'capture_game_process.cs')
if($CompileOnly){'GAME_CAPTURE compile passed';return}
[EisplanetReviewAudio.Capture]::Record($TargetProcessId,$exe,[IO.Path]::GetFullPath($OutputWav),$Seconds)

