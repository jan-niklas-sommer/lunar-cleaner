#requires -Version 7.0
<#
Fault injection at the Cargo child-process interface (nonzero 'build'; real metadata).
Never changes the previous immutable bundle. Proves the rollback path, not Rust correctness.
#>
[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory,[Parameter(Mandatory)][string]$TargetDirectory,
    [Parameter(Mandatory)][string]$ProofDirectory)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
$out=[IO.Path]::GetFullPath($OutputDirectory)
$proof=[IO.Path]::GetFullPath($ProofDirectory)
if(Test-Path -LiteralPath $proof){throw 'Der Fehlerprobenordner muss neu sein.'}
Assert-NoReparse $proof
[IO.Directory]::CreateDirectory($proof)|Out-Null
$pointer=Join-Path $out 'LATEST.json'
$latest=(Get-Content -LiteralPath $pointer -Raw -Encoding utf8)|ConvertFrom-Json -AsHashtable
$oldDir=Get-SafePath $out $latest.directory
$oldZip=Get-SafePath $out $latest.archive
$oldManifest=Join-Path $oldDir 'manifest.json'
$before=[ordered]@{pointer=(Get-Sha $pointer);archive=(Get-Sha $oldZip);manifest=(Get-Sha $oldManifest);exe=(Get-Sha (Join-Path $oldDir 'eisplanet.exe'))}
& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $oldDir
$oldNames=@(Get-ChildItem -LiteralPath $out -Directory -Force|ForEach-Object {$_.Name}|Sort-Object)
$shim=Join-Path $proof 'Fault Injection'
[IO.Directory]::CreateDirectory($shim)|Out-Null
$real=(Get-Command cargo.exe -CommandType Application|Select-Object -First 1).Source
$oldPath=$env:PATH
$oldCargo=[Environment]::GetEnvironmentVariable('E171_REAL_CARGO','Process')
$shimContent=@(
    '@echo off',
    'if /I "%~1"=="build" (',
    '  echo E171_FAULT_INJECTION: build process returned 73',
    '  exit /b 73',
    ')',
    '"%E171_REAL_CARGO%" %*',
    'exit /b %errorlevel%'
) -join "`r`n"
Write-Utf8 (Join-Path $shim 'cargo.cmd') ($shimContent+"`r`n")
$message=$null
try{
    $env:E171_REAL_CARGO=$real
    $env:PATH="$shim;$oldPath"
    if((Get-Command cargo -CommandType Application|Select-Object -First 1).Source -ne (Join-Path $shim 'cargo.cmd')){throw 'Fault injection shim not selected.'}
    try{& (Join-Path $PSScriptRoot 'Build-Playtest.ps1') -OutputDirectory $out -TargetDirectory $TargetDirectory -Offline -Jobs 1}
    catch{$message=$_.Exception.Message}
}finally{
    $env:PATH=$oldPath
    [Environment]::SetEnvironmentVariable('E171_REAL_CARGO',$oldCargo,'Process')
}
if($message -notmatch 'Release-Build fehlgeschlagen \(Exit 73\)'){throw "Nicht der erwartete Buildfehler: $message"}
$after=[ordered]@{pointer=(Get-Sha $pointer);archive=(Get-Sha $oldZip);manifest=(Get-Sha $oldManifest);exe=(Get-Sha (Join-Path $oldDir 'eisplanet.exe'))}
foreach($k in $before.Keys){if($before[$k] -ne $after[$k]){throw "Vorheriges Paket beschädigt: $k"}}
$names=@(Get-ChildItem -LiteralPath $out -Directory -Force|ForEach-Object {$_.Name}|Sort-Object)
if(($oldNames -join "`n") -ne ($names -join "`n")){throw 'Fehler hat Verzeichnisse im Ausgabeordner zurückgelassen.'}
& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $oldDir
$summary=[ordered]@{fault='Cargo build command exit 73; real locked metadata delegated';message=$message;previous=$latest.directory;before=$before;after=$after;
    previous_manifest_verified=$true;staging_clean=$true;latest_unchanged=$true}
Write-Utf8 (Join-Path $proof 'fault-summary.json') ($summary|ConvertTo-Json -Depth 6)
Write-Host 'PASS: vorheriges Paket, ZIP, Hashmanifest und LATEST unverändert.'
