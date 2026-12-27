#requires -Version 7.0
<#
.SYNOPSIS
Build and publish a new immutable local playtest directory; never replace the previous package.
.EXAMPLE
pwsh -File tools/studio/build/Build-Playtest.ps1 -OutputDirectory 'C:\Playtest Releases' -TargetDirectory 'C:\Eisplanet build cache' -Offline -Jobs 3
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$TargetDirectory=(Join-Path $env:LOCALAPPDATA 'Eisplanet\build-cache'),
    [ValidateRange(1,32)][int]$Jobs=3,
    [switch]$Offline
)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
$PSNativeCommandUseErrorActionPreference=$false
if (!$IsWindows){throw 'E171 baut native Windows-x64-Pakete.'}
$repo=[IO.Path]::GetFullPath((Get-Git $PSScriptRoot @('rev-parse','--show-toplevel')))
$sourceRoot=[IO.Path]::TrimEndingDirectorySeparator($repo)+[IO.Path]::DirectorySeparatorChar
$out=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($OutputDirectory))
$target=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($TargetDirectory))
foreach($p in @($out,$target)){
    if([IO.Path]::GetPathRoot($p) -eq $p){throw "Kein Dateisystemwurzelordner: $p"}
    if($p -eq $repo -or $p.StartsWith($sourceRoot,[StringComparison]::OrdinalIgnoreCase)){throw "Build und Paket müssen außerhalb des Worktrees liegen: $p"}
    Assert-NoReparse $p
}
if($out -eq $target -or $out.StartsWith($target+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase) -or
   $target.StartsWith($out+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){
   throw 'Build-Cache und Paketordner müssen getrennt sein.'
}
$commit=Get-Git $repo @('rev-parse','HEAD')
Assert-Source $repo $commit
$plan=Get-AssetPlan $repo $commit
$lockHash=Get-Sha (Join-Path $repo 'Cargo.lock')
$triple='x86_64-pc-windows-msvc'
$offlineArgs=@()
if($Offline){$offlineArgs+=@('--offline')}
$clangVars=@('RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','RUSTC','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER',
    'CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER','CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS',
    'CARGO_PROFILE_RELEASE_DEBUG','CARGO_PROFILE_RELEASE_OPT_LEVEL','CARGO_PROFILE_RELEASE_LTO')
# Do not serialize environment values (paths can contain usernames; flags may reveal secrets).
# A nonstandard link/optimization configuration would invalidate release provenance.
$overrides=@($clangVars|Where-Object { [Environment]::GetEnvironmentVariable($_,'Process') })+
    @(Get-ChildItem Env: |Where-Object {$_.Name -match '^CARGO_PROFILE_RELEASE_' -and $_.Value}|ForEach-Object {$_.Name})
if($overrides.Count){throw "Nicht zugelassene Build-Overrides: $($overrides -join ', ')"}
[IO.Directory]::CreateDirectory($out)|Out-Null
[IO.Directory]::CreateDirectory($target)|Out-Null
$nonce=[guid]::NewGuid().ToString('N')
$stage=Join-Path $out ".e171-staging-$nonce"
$pointerTmp=Join-Path $out ".e171-latest-$nonce.tmp"
$zipTmp=Join-Path $out ".e171-archive-$nonce.zip"
$pointerBackup=Join-Path $out ".e171-previous-latest-$nonce.tmp"
$indexPath=Join-Path $out 'LATEST.json'
$lockPath=Join-Path $out '.e171-build.lock'
$lock=$null
$started=(Get-Date).ToUniversalTime()
$published=$null
Push-Location -LiteralPath $repo
try {
    # Never allow simultaneous publishing into the same output root.
    if(Test-Path -LiteralPath $lockPath){Assert-NoReparse $lockPath}
    $lock=[IO.File]::Open($lockPath,[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    [IO.Directory]::CreateDirectory($stage)|Out-Null
    $cargoVersion=(& cargo -V)
    if($LASTEXITCODE -ne 0){throw 'Cargo-Version fehlt.'}
    $rustVersion=(& rustc -Vv)
    if($LASTEXITCODE -ne 0){throw 'Rust-Version fehlt.'}
    $metadata=(& cargo metadata --format-version 1 --locked @offlineArgs --filter-platform $triple)
    if($LASTEXITCODE -ne 0){throw "Cargo-Metadaten fehlgeschlagen (Exit $LASTEXITCODE)."}
    $metadata=($metadata -join "`n")|ConvertFrom-Json -AsHashtable
    $pkg=@($metadata.packages|Where-Object {$_.name -eq 'eisplanet' -and !$_.source})
    if($pkg.Count -ne 1 -or $pkg[0].version -notmatch '^[A-Za-z0-9._+-]+$'){throw 'Ungültiges Projektpaket.'}
    $version=[string]$pkg[0].version
    # Capture Cargo's exit code before doing anything with paths or previously built executables.
    & cargo build --locked @offlineArgs --release --bin eisplanet --target $triple --target-dir $target --jobs $Jobs
    if($LASTEXITCODE -ne 0){throw "Release-Build fehlgeschlagen (Exit $LASTEXITCODE), bisheriges Paket unverändert."}
    $exe=Join-Path $target "$triple/release/eisplanet.exe"
    Assert-Source $repo $commit
    if((Get-Sha (Join-Path $repo 'Cargo.lock')) -ne $lockHash){throw 'Cargo.lock änderte sich.'}
    Copy-Safe $exe (Join-Path $stage 'eisplanet.exe')
    $imports=@(Get-PeImports (Join-Path $stage 'eisplanet.exe'))
    foreach($name in $imports){
        if($name -match '^(api-ms-win-|ext-ms-win-)'){continue}
        if(!(Test-Path -LiteralPath (Join-Path $env:WINDIR "System32/$name") -PathType Leaf)){
            throw "Nicht-systemischer DLL-Import $name; separat prüfen, nie blind eine DLL kopieren."
        }
    }
    foreach($relative in $plan.Files){
        $src=Get-SafePath $repo $relative;$dst=Get-SafePath $stage $relative
        Copy-Safe $src $dst
        $destHash=Get-Sha $dst
        if((Get-Sha $src) -ne $destHash){throw "Asset kopiert sich nicht identisch: $relative"}
        # Compare the exact reviewed runtime contract and its bytes to the immutable
        # planning snapshot as well as against the live source. No late substitution.
        if($plan.RuntimeHashes.ContainsKey($relative) -and $destHash -cne $plan.RuntimeHashes[$relative]){
            throw "E191-Laufzeitdatei änderte sich während der Paketierung: $relative"
        }
    }
    $licenseCount=Write-Licenses $metadata $repo $stage
    Copy-Safe (Join-Path $PSScriptRoot 'Play-Eisplanet.cmd') (Join-Path $stage 'Play-Eisplanet.cmd')
    Copy-Safe (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') (Join-Path $stage 'Verify-Playtest.ps1')
    Write-Utf8 (Join-Path $stage 'START-HERE.txt') @"
EISPLANET | Windows x64 | $version
Build: $commit

Launch Play-Eisplanet.cmd (works from another directory). The game resolves
assets relative to its working directory today. This launcher sets that
directory explicitly; use it, or set working directory to this folder if
launching eisplanet.exe directly.

Requires Windows x64, modern supported GPU drivers and any required Windows
system runtime. If VCRUNTIME140.dll is missing, install the current Microsoft
Visual C++ v14 x64 Redistributable from its official download page:
https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist/
No operating-system or compiler DLL is copied out of System32.
The game writes normal player settings/saves to the user profile, not to
this distribution. This bundle contains no existing player data or codes.

Optional verification in PowerShell 7:
pwsh -File Verify-Playtest.ps1 -Directory .

LICENSES/ and assets/ contain retained third-party notices and asset credits.
Local playtest package only; no upload or automatic release publication.
"@
    $assetHashes=@()
    foreach($f in @(Get-ChildItem -LiteralPath $stage -File -Recurse|Sort-Object FullName -CaseSensitive)){
        $relative=[IO.Path]::GetRelativePath($stage,$f.FullName).Replace('\','/')
        $assetHashes+=@([ordered]@{path=$relative;bytes=$f.Length;sha256=(Get-Sha $f.FullName)})
    }
    Assert-Source $repo $commit
    $manifest=[ordered]@{schema='eisplanet.local-playtest/v1';project='Eisplanet';version=$version;commit=$commit;
        source_lock_sha256=$lockHash;target=$triple;profile='release';cargo=($cargoVersion -join "`n");rustc=($rustVersion -join "`n");
        locked=$true;offline=[bool]$Offline;default_features=$true;job_count=$Jobs;windows_prerequisites=@('Current GPU driver','MSVC v14 x64 Redistributable if absent');built_utc=$started.ToString('o');
        native_imports=$imports;tracked_asset_candidates=$plan.Tracked;runtime_asset_count=$plan.Files.Count;glb_resources=$plan.Refs;
        dependency_notices=$licenseCount;files=$assetHashes}
    Write-Utf8 (Join-Path $stage 'manifest.json') ($manifest|ConvertTo-Json -Depth 10)
    & (Join-Path $stage 'Verify-Playtest.ps1') -Directory $stage
    # Independent Core checker consumes the same approved committed production contract.
    # Use the actual registered E180 mixer paths, including ambience. No build substitute.
    & python -B (Join-Path $repo 'tools/verify_e191_package.py') --verify $stage --ambience
    if($LASTEXITCODE -ne 0){throw "E191-Laufzeitprüfung fehlgeschlagen (Exit $LASTEXITCODE)."}
    [IO.Compression.ZipFile]::CreateFromDirectory($stage,$zipTmp,[IO.Compression.CompressionLevel]::Optimal,$false)
    Assert-Archive $zipTmp (Join-Path $stage 'manifest.json')
    $name="Eisplanet-$version-$($commit.Substring(0,12))-win-x64-$($started.ToString('yyyyMMddTHHmmssZ'))-$($nonce.Substring(0,8))"
    $published=Join-Path $out $name
    # Publish both immutable directory and ZIP only after complete verification.
    # LATEST is updated atomically last; prior packages stay untouched.
    [IO.Directory]::Move($stage,$published)
    $zipFinal=Join-Path $out "$name.zip"
    [IO.File]::Move($zipTmp,$zipFinal)
    $pointer=[ordered]@{schema='eisplanet.latest/v1';directory=$name;archive="$name.zip";archive_sha256=(Get-Sha $zipFinal);manifest_sha256=(Get-Sha (Join-Path $published 'manifest.json'));version=$version;commit=$commit}
    Write-Utf8 $pointerTmp ($pointer|ConvertTo-Json)
    if(Test-Path -LiteralPath $indexPath){
        Assert-NoReparse $indexPath
        [IO.File]::Replace($pointerTmp,$indexPath,$pointerBackup)
        [IO.File]::Delete($pointerBackup)
    }else{[IO.File]::Move($pointerTmp,$indexPath)}
    Write-Host "Geprüftes, lokales Release: $published" -ForegroundColor Green
} finally {
    # Remove only this invocation's unique temporary paths, never a package, cache or
    # prior staging from another execution. Failed builds leave the old latest unchanged.
    if(Test-Path -LiteralPath $stage){
        $final=[IO.Path]::GetFullPath($stage);$expected=[IO.Path]::GetFullPath((Join-Path $out ".e171-staging-$nonce"))
        if($final -eq $expected -and [IO.Path]::GetDirectoryName($final) -eq $out){Assert-NoReparse $final;[IO.Directory]::Delete($final,$true)}
    }
    if(Test-Path -LiteralPath $pointerTmp -PathType Leaf){[IO.File]::Delete($pointerTmp)}
    if(Test-Path -LiteralPath $zipTmp -PathType Leaf){[IO.File]::Delete($zipTmp)}
    if($lock){$lock.Dispose()}
    Pop-Location
}
