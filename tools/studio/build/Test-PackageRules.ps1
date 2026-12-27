#requires -Version 7.0
param([Parameter(Mandatory)][string]$ProofDirectory)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
$proof=[IO.Path]::GetFullPath($ProofDirectory)
if(Test-Path -LiteralPath $proof){throw 'Neuer Prüfpfad erforderlich.'}
Assert-NoReparse $proof
[IO.Directory]::CreateDirectory($proof)|Out-Null
$repo=[IO.Path]::GetFullPath((Get-Git $PSScriptRoot @('rev-parse','--show-toplevel')))
$plan=Get-AssetPlan $repo (Get-Git $repo @('rev-parse','HEAD'))
foreach($p in $plan.Files){
    if($p -match '/(studio|probes|preview[s]?|vehicle_previews|raw|source[s]?|review|proof[s]?|saves|tests?)/|\.(blend|py|ps1|rs|svg|pdb|eis)$'){
        throw "Nicht veröffentlichbares Asset: $p"
    }
}
$outsideAssets=@($plan.Files|Where-Object { !$_.StartsWith('assets/',[StringComparison]::Ordinal) })
if($outsideAssets.Count -ne 1 -or $outsideAssets[0] -cne 'tools/firing_order/upstream/LICENSE'){throw 'Unerwartete Datei ausserhalb von assets/.'}
foreach($sample in 'assets/fonts/Fira-Future-Licence.txt','assets/nature/NOTICE-Open.md','assets/fonts/OFL.txt','assets/fonts/LICENSES.txt'){
    if(!(Test-AssetNoticeName $sample)){throw "Lizenznamensregel uebersehen: $sample"}
}
foreach($sample in 'assets/fonts/Fira-License.ps1','assets/studio/Fira-License.txt','tools/private/NOTICE','assets/models/lasertool/unlicensed-stage.md'){
    if(Test-AssetNoticeName $sample){throw "Keine auslieferbare Legaldatei: $sample"}
}
foreach($r in $plan.Refs){if($r.model -notin $plan.Files -or $r.resource -notin $plan.Files){throw 'Unvollständige GLB-Hülle.'}}
foreach($bad in @('../outside','assets/../outside','C:\escape','\escape','foo:bar')){
    $rejected=$false;try{Get-SafePath $repo $bad|Out-Null}catch{$rejected=$true}
    if(!$rejected){throw "Pfad nicht abgelehnt: $bad"}
}
# Content blobs for the game are synthetic; asset fonts and all legal texts are
# genuine, copied byte-for-byte. The fixture has no claim to being a game build.
$fixture=Join-Path $proof 'Verifier Byte Fixture'
[IO.Directory]::CreateDirectory($fixture)|Out-Null
$required=@('eisplanet.exe','Play-Eisplanet.cmd','assets/balancing.toml',
    'assets/shaders/planet_surface.wesl','assets/shaders/e154_wear_surface.wesl')
foreach($rel in $required){
    $path=Get-SafePath $fixture $rel
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))|Out-Null
    Write-Utf8 $path "fixture:$rel"
}
$originalDocuments=@('assets/fonts/QUELLE.md','assets/fonts/FiraSans-License.txt','assets/fonts/FiraMono-License.txt',
    'assets/fonts/FiraSans-Regular.ttf','assets/fonts/FiraSans-Bold.ttf','assets/fonts/FiraMono-Medium.ttf',
    'assets/licenses/fastnoise-lite-1.1.1.txt','assets/licenses/bevy-planet-engine-0.1.1.txt',
    'tools/firing_order/upstream/LICENSE')
foreach($rel in $originalDocuments) {
    if($rel -cnotin $plan.Files){throw "Pflichtoriginal fehlt im Plan: $rel"}
    $src=Get-SafePath $repo $rel;$dst=Get-SafePath $fixture $rel
    Copy-Safe $src $dst
    if((Get-Sha $src) -cne (Get-Sha $dst)){throw "Ungleiche Originalbeilage: $rel"}
}
# The real published crate does not carry its own license file. A minimal
# source-directory fixture exercises the retained-copy branch of Write-Licenses
# without requiring a network connection or a populated Cargo registry.
$crateDir=Join-Path $proof 'synthetic-crate-layout'
[IO.Directory]::CreateDirectory($crateDir)|Out-Null
$pkg=@{name='fastnoise-lite';version='1.1.1';source='registry+https://github.com/rust-lang/crates.io-index';
    repository='https://github.com/Auburn/FastNoiseLite';authors=@('Jordan Peck','Keavon Chambers');
    license='MIT';license_file=$null;manifest_path=(Join-Path $crateDir 'Cargo.toml')}
$count=Write-Licenses @{packages=@($pkg)} $repo $fixture
$files=@(foreach($f in Get-ChildItem -LiteralPath $fixture -File -Recurse|Sort-Object FullName -CaseSensitive){
    [ordered]@{path=[IO.Path]::GetRelativePath($fixture,$f.FullName).Replace('\','/');bytes=$f.Length;sha256=(Get-Sha $f.FullName)}
})
$manifest=[ordered]@{schema='eisplanet.local-playtest/v1';commit='synthetic-verifier-test';locked=$true;profile='release';
    dependency_notices=$count;files=$files}
$mf=Join-Path $fixture 'manifest.json';Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $fixture
$zip=Join-Path $proof 'fixture.zip'
[IO.Compression.ZipFile]::CreateFromDirectory($fixture,$zip,[IO.Compression.CompressionLevel]::Optimal,$false)
Assert-Archive $zip $mf
$extracted=Join-Path $proof 'Fresh Extraction'
[IO.Compression.ZipFile]::ExtractToDirectory($zip,$extracted)
& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $extracted
$p=Join-Path $fixture 'assets/balancing.toml';$original=[IO.File]::ReadAllBytes($p);$changed=[byte[]]$original.Clone();$changed[0]=$changed[0] -bxor 1;[IO.File]::WriteAllBytes($p,$changed)
$rejected=$false;try{& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $fixture}catch{$rejected=$_.Exception.Message -match 'SHA256 stimmt nicht'}
if(!$rejected){throw 'Same-size mutation went undetected.'}
[IO.File]::WriteAllBytes($p,$original)
$extra=Join-Path $fixture 'extra.txt';Write-Utf8 $extra 'not in manifest'
$rejected=$false;try{& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $fixture}catch{$rejected=$_.Exception.Message -match 'Nicht inventarisierte Datei'}
if(!$rejected){throw 'Unexpected entry went undetected.'}
[IO.File]::Delete($extra)
# Removing the document AND its matching manifest entry must not make a bundle
# valid. Ordinary size/hash validation by itself cannot catch this omission.
$missing='assets/fonts/FiraMono-License.txt';$saved=Join-Path $proof 'temporarily-held-font-notice.txt'
$notice=Get-SafePath $fixture $missing
[IO.File]::Move($notice,$saved)
try{
    $manifest.files=@($files|Where-Object {$_.path -cne $missing})
    Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
    $rejected=$false;try{& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $fixture}
    catch{$rejected=$_.Exception.Message.Contains($missing,[StringComparison]::OrdinalIgnoreCase)}
    if(!$rejected){throw "Fehlende Beilage nicht korrekt erkannt: $missing"}
}finally{
    [IO.File]::Move($saved,$notice)
    $manifest.files=$files;Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
}
& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $fixture
$summary=[ordered]@{asset_count=$plan.Files.Count;glb_resource_links=$plan.Refs.Count;source_exclusion=$true;path_traversals_rejected=5;
    original_files_verified=$originalDocuments.Count;missing_notice_and_manifest_row_rejected=$true;fixture_validated=$true;zip_validated=$true;fresh_extraction_verified=$true;same_size_tampering_rejected=$true;untracked_file_rejected=$true}
Write-Utf8 (Join-Path $proof 'rules-summary.json') ($summary|ConvertTo-Json)
Write-Host 'PASS: asset closure, unsafe paths, byte mutation, unexpected file, omitted font notice, original legal bytes, ZIP.'
