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
foreach($r in $plan.Refs){if($r.model -notin $plan.Files -or $r.resource -notin $plan.Files){throw 'Unvollständige GLB-Hülle.'}}
foreach($bad in @('../outside','assets/../outside','C:\escape','\escape','foo:bar')){
    $rejected=$false;try{Get-SafePath $repo $bad|Out-Null}catch{$rejected=$true}
    if(!$rejected){throw "Pfad nicht abgelehnt: $bad"}
}
# Synthetic *small byte fixture* for verifier only, never a game/native screenshot.
$fixture=Join-Path $proof 'Verifier Byte Fixture'
[IO.Directory]::CreateDirectory($fixture)|Out-Null
$required=@('eisplanet.exe','Play-Eisplanet.cmd','assets/balancing.toml','assets/fonts/FiraSans-Regular.ttf',
    'assets/shaders/planet_surface.wesl','assets/shaders/e154_wear_surface.wesl','LICENSES/INDEX.json')
$files=@()
foreach($rel in $required){
    $path=Get-SafePath $fixture $rel
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))|Out-Null
    Write-Utf8 $path "fixture:$rel"
    $files+=@([ordered]@{path=$rel;bytes=(Get-Item -LiteralPath $path).Length;sha256=(Get-Sha $path)})
}
$manifest=[ordered]@{schema='eisplanet.local-playtest/v1';commit='synthetic-verifier-test';locked=$true;profile='release';files=$files}
$mf=Join-Path $fixture 'manifest.json';Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $fixture
$zip=Join-Path $proof 'fixture.zip'
[IO.Compression.ZipFile]::CreateFromDirectory($fixture,$zip,[IO.Compression.CompressionLevel]::Optimal,$false)
Assert-Archive $zip $mf
$p=Join-Path $fixture 'assets/balancing.toml';$original=[IO.File]::ReadAllBytes($p);$changed=[byte[]]$original.Clone();$changed[0]=$changed[0] -bxor 1;[IO.File]::WriteAllBytes($p,$changed)
$rejected=$false;try{& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $fixture}catch{$rejected=$_.Exception.Message -match 'SHA256 stimmt nicht'}
if(!$rejected){throw 'Same-size mutation went undetected.'}
[IO.File]::WriteAllBytes($p,$original)
$extra=Join-Path $fixture 'extra.txt';Write-Utf8 $extra 'not in manifest'
$rejected=$false;try{& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $fixture}catch{$rejected=$_.Exception.Message -match 'Nicht inventarisierte Datei'}
if(!$rejected){throw 'Unexpected entry went undetected.'}
[IO.File]::Delete($extra)
$summary=[ordered]@{asset_count=$plan.Files.Count;glb_resource_links=$plan.Refs.Count;source_exclusion=$true;path_traversals_rejected=5;
    fixture_validated=$true;zip_validated=$true;same_size_tampering_rejected=$true;untracked_file_rejected=$true}
Write-Utf8 (Join-Path $proof 'rules-summary.json') ($summary|ConvertTo-Json)
Write-Host 'PASS: asset closure, unsafe paths, byte mutation, unexpected file, ZIP.'
