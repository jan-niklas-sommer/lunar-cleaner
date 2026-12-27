#requires -Version 7.0
<#
 Verify a freshly repacked historical E190 executable. Not a current binary, not a
 release tool or install. Only a brand-new temporary proof directory is accepted;
 never reads or writes normal user data and never starts the game.
#>
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Archive,[Parameter(Mandatory)][string]$SourceRepo,
      [Parameter(Mandatory)][string]$ProofDirectory)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
$proof=[IO.Path]::GetFullPath($ProofDirectory)
$temp=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath([IO.Path]::GetTempPath()))+[IO.Path]::DirectorySeparatorChar
if (!$proof.StartsWith($temp,[StringComparison]::OrdinalIgnoreCase) -or (Test-Path -LiteralPath $proof)) {throw 'Neuer, isolierter Unterordner im Temp-Verzeichnis erforderlich.'}
Assert-NoReparse $proof
$track='88899ed0297d3ba0757ad1ef0b2a217fa1bc5f9a'
$expectedExe='8defdfafe0072e42c5335259ac25f475727b32ca97745e46d1efa8a2164e3c89'
$archiveHash=Get-Sha $Archive
if($archiveHash -ne 'f59a06727f3920a46c0ccfbae044d987566460f0a474bdc79f21d68b8fe310d7'){throw 'Nicht die unabhaengig bekannte E190-Archivfassung.'}
Assert-Source $SourceRepo $track
$plan=Get-AssetPlan $SourceRepo $track
$name='E234-Notices-Only-E190-88899ed'
$stage=Join-Path $proof $name
[IO.Directory]::CreateDirectory($proof)|Out-Null
[IO.Compression.ZipFile]::ExtractToDirectory($Archive,$stage)
$mf=Join-Path $stage 'manifest.json'
if((Get-Sha $mf) -ne '6677625ed616e3e886ef2451568bbcd3811c62f2257b0ae2811f61468ba5a7e8' -or
   (Get-Sha (Join-Path $stage 'eisplanet.exe')) -ne $expectedExe){throw 'Historische EXE-/Manifestidentitaet falsch.'}
$m=Get-Content -LiteralPath $mf -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable
if($m.commit -cne $track){throw 'Historische Quellrevision falsch.'}
$existing=@{};foreach($f in $m.files){$existing[$f.path]=$f}
$added=@()
foreach($rel in $plan.Files){
    $source=Get-SafePath $SourceRepo $rel
    if($existing.Contains($rel)){continue}
    if($rel -notmatch '\.(?:md|txt)$' -and $rel -cne 'tools/firing_order/upstream/LICENSE'){throw "Unerwartete neue Nicht-Beilage: $rel"}
    $dest=Get-SafePath $stage $rel
    Copy-Safe $source $dest
    if((Get-Sha $dest) -ne (Get-Sha $source)){throw "Original nicht byteidentisch: $rel"}
    $m.files+=@([ordered]@{path=$rel;bytes=(Get-Item -LiteralPath $dest).Length;sha256=(Get-Sha $dest)})
    $added+=@($rel)
}
$verify=Join-Path $stage 'Verify-Playtest.ps1'
[IO.File]::Copy((Join-Path $PSScriptRoot 'Verify-Playtest.ps1'),$verify,$true)
$existing['Verify-Playtest.ps1'].bytes=(Get-Item -LiteralPath $verify).Length
$existing['Verify-Playtest.ps1'].sha256=Get-Sha $verify
$m.runtime_asset_count=$plan.Files.Count
$m['packaging_proof']=[ordered]@{gameplay_recompiled=$false;title='Local E234 supplementary notice regression only';original_archive_sha256=$archiveHash;original_binary_sha256=$expectedExe;additional_legal_files=$added}
$m.files=@($m.files|Sort-Object {$_['path']} -CaseSensitive)
Write-Utf8 $mf ($m|ConvertTo-Json -Depth 10)
$zip=Join-Path $proof "$name.zip"
[IO.Compression.ZipFile]::CreateFromDirectory($stage,$zip,[IO.Compression.CompressionLevel]::Optimal,$false)
Assert-Archive $zip $mf
$fresh=Join-Path $proof 'Fresh independent extraction'
[IO.Compression.ZipFile]::ExtractToDirectory($zip,$fresh)
& (Join-Path $fresh 'Verify-Playtest.ps1') -Directory $fresh
$pointer=[ordered]@{schema='eisplanet.latest/v1';directory=$name;archive="$name.zip";archive_sha256=(Get-Sha $zip);manifest_sha256=(Get-Sha $mf);version=$m.version;commit=$track}
# Isolated test pointer for the existing optional Smoke-Playtest tool, NOT either real LATEST.
Write-Utf8 (Join-Path $proof 'LATEST.json') ($pointer|ConvertTo-Json)
$report=[ordered]@{baseline_executable=$expectedExe;gameplay_commit=$track;no_recompile=$true;source_archive_sha256=$archiveHash;proof_archive_sha256=$pointer.archive_sha256;proof_manifest_sha256=$pointer.manifest_sha256;proof_archive_bytes=(Get-Item -LiteralPath $zip).Length;payload_count=$m.files.Count;dependency_notices=$m.dependency_notices;added_relative_paths=$added;verified_in_fresh_unzip=$true}
Write-Utf8 (Join-Path $proof 'E234-verifier-proof.json') ($report|ConvertTo-Json -Depth 4)
Write-Host "Geprueft: $zip"
