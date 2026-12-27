# E63: actual pinned source callback vs deployed PCM, CPU-only. No audio device
# playback, no main/game build, no external process required for the game.
[CmdletBinding()]
param([string]$OutDirectory='', [switch]$Capture, [ValidateSet('auto','mingw','msvc')][string]$Compiler='auto')
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $OutDirectory) { $OutDirectory=Join-Path $env:TEMP ('e63-callback-'+[Guid]::NewGuid().ToString('N')) }
$OutDirectory=[IO.Path]::GetFullPath($OutDirectory)
# The explicit result folder is independent from source WAVs; never overwrite
# the checked shipped audio tree or the project source/reference assets.
$sourceRoot=[IO.Path]::GetFullPath($root)
if ($OutDirectory.Equals($sourceRoot,[StringComparison]::OrdinalIgnoreCase) -or $OutDirectory.StartsWith($sourceRoot+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)) {throw 'Use a separate benchmark output folder outside the source checkout'}
if (Test-Path -LiteralPath (Join-Path $OutDirectory 'e63-live-vs-pcm.json')) {throw 'Use a fresh output folder to preserve previous receipt'}
New-Item -ItemType Directory -Path $OutDirectory -Force | Out-Null
$source=Join-Path $PSScriptRoot 'live_vs_pcm.cpp'
$exe=Join-Path $OutDirectory 'e63-live-vs-pcm.exe'
$object=Join-Path $OutDirectory 'e63-live-vs-pcm.obj'
$gpp=Get-Command g++ -ErrorAction SilentlyContinue
if (($Compiler -eq 'auto' -and $gpp) -or $Compiler -eq 'mingw') {
    if (-not $gpp) {throw 'MinGW g++ not found on PATH'}
    $version=(& $gpp.Source --version | Select-Object -First 1)
    & $gpp.Source '-O3' '-std=c++17' '-static' $source '-o' $exe '-lwinmm' '-luser32'
    if ($LASTEXITCODE -ne 0) {throw 'E63 MinGW C++17 build failed'}
    $backend='MinGW g++ -O3 -std=c++17 -static'
} else {
    # Use installed developer toolchain if g++ is not on PATH. Only this
    # PowerShell process receives Visual Studio's environment; no install.
    $cl=Get-Command cl.exe -ErrorAction SilentlyContinue
    if (-not $cl) {
        $vswhere=Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
        if (-not (Test-Path -LiteralPath $vswhere)) {throw 'Neither MinGW g++ nor VS C++17 toolchain is installed'}
        $install=(& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1)
        if (-not $install) {throw 'VS C++17 component not found'}
        $vcvars=Join-Path $install 'VC\Auxiliary\Build\vcvars64.bat'
        if (-not (Test-Path -LiteralPath $vcvars)) {throw 'vcvars64.bat missing'}
        $line='call "'+$vcvars+'" >nul && set'
        $developerEnvironment=& $env:ComSpec /d /c $line
        if ($LASTEXITCODE -ne 0) {throw 'Could not initialize VS C++ environment'}
        foreach ($entry in $developerEnvironment) {
            $equals=$entry.IndexOf('=')
            if ($equals -gt 0) { [Environment]::SetEnvironmentVariable($entry.Substring(0,$equals),$entry.Substring($equals+1),'Process') }
        }
        $cl=Get-Command cl.exe -ErrorAction Stop
    }
    $version=(Get-Item -LiteralPath $cl.Source).VersionInfo.ProductVersion
    & $cl.Source '/nologo' '/O2' '/std:c++17' '/EHsc' '/utf-8' $source "/Fo$object" "/Fe$exe"
    if ($LASTEXITCODE -ne 0) {throw 'E63 MSVC C++17 build failed'}
    $backend='MSVC x64 /O2 /std:c++17 /EHsc /utf-8'
}
$benchArgs=@($root,$OutDirectory,'--bench')
if ($Capture) {$benchArgs+='--capture'}
& $exe @benchArgs
if ($LASTEXITCODE -ne 0) {throw 'E63 callback benchmark failed'}
$result=Join-Path $OutDirectory 'e63-live-vs-pcm.json'
$receipt=Get-Content -Raw -LiteralPath $result | ConvertFrom-Json
if ($receipt.negative_cases_passed -ne 4 -or $receipt.results.Count -ne 10) {throw 'Incomplete benchmark receipt'}
$metadata=[ordered]@{
    result='callback-shaped CPU benchmark only; not Bevy/audio-device measurement or hearing';
    checked_at_utc=[DateTime]::UtcNow.ToString('o');
    compiler=$backend; compiler_version=$version; code_sha256=(Get-FileHash -LiteralPath $source).Hash.ToLowerInvariant();
    upstream_sha256=(Get-FileHash -LiteralPath (Join-Path $PSScriptRoot 'upstream\firing-order.cpp')).Hash.ToLowerInvariant();
    offline_profile_sha256=(Get-FileHash -LiteralPath (Join-Path $PSScriptRoot 'lunex_render.cpp')).Hash.ToLowerInvariant();
    source_revision=(Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'upstream\REVISION.txt')).Trim();
    processor=(Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name);
    capture=[bool]$Capture
}
$metadata | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $OutDirectory 'e63-build-receipt.json') -Encoding utf8
Write-Host "E63 actual benchmark report: $result"
