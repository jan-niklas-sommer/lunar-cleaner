#requires -Version 7.0
param([Parameter(Mandatory)][string]$ProofDirectory,
      # For cross-worktree development tests only. Never used by Build-Playtest.
      [string]$VerifierPath=(Join-Path $PSScriptRoot 'Verify-Playtest.ps1'),
      # Provisional contract tests can supply a disposable Git source snapshot;
      # this does not change the pinned contract or Build-Playtest's source checkout.
      [string]$SourceRepository)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
$verify=[IO.Path]::GetFullPath($VerifierPath)
Assert-NoReparse $verify
$proof=[IO.Path]::GetFullPath($ProofDirectory)
if(Test-Path -LiteralPath $proof){throw 'Neuer Prüfpfad erforderlich.'}
Assert-NoReparse $proof
[IO.Directory]::CreateDirectory($proof)|Out-Null
if(!$SourceRepository){$SourceRepository=$PSScriptRoot}
$repo=[IO.Path]::GetFullPath((Get-Git $SourceRepository @('rev-parse','--show-toplevel')))
$plan=Get-AssetPlan $repo (Get-Git $repo @('rev-parse','HEAD'))
$contract=$plan.RuntimeContractPath
$sourceContract=(Get-Content -LiteralPath (Get-SafePath $repo $contract) -Raw -Encoding utf8)|ConvertFrom-Json -AsHashtable
$expectedStudio=@($sourceContract.base+$sourceContract.ambience|Sort-Object -CaseSensitive)
$actualStudio=@($plan.Files|Where-Object {$_ -cmatch '^assets/studio/'})
if(Compare-Object $actualStudio $expectedStudio -CaseSensitive){throw 'E191-Studio-Laufzeitpfade stimmen nicht exakt mit dem Produktionsvertrag überein.'}
if($actualStudio.Count -ne $expectedStudio.Count -or $contract -cnotin $plan.Files){throw 'E191-Vertrag oder Pfade fehlen, oder doppelt.'}
$cozyGroups=[ordered]@{
    'assets/studio/cozy/icons/status/raster/'=352
    'assets/studio/cozy/icons/equipment/raster/'=76
    'assets/studio/cozy/menus/'=14
    'assets/studio/cozy/hud/'=8
}
$cozyExamples=@()
foreach($prefix in $cozyGroups.Keys){
    $paths=@($expectedStudio | Where-Object {$_.StartsWith($prefix,[StringComparison]::Ordinal)})
    if($paths.Count -ne $cozyGroups[$prefix] -or @($paths|Where-Object {$_ -cnotmatch '\.png$'}).Count){
        throw "Unerwartete Cozy-Laufzeitfamilie: $prefix"
    }
    $cozyExamples+=@($paths[0])
}
$legacyStudio=@($expectedStudio|Where-Object {!$_.StartsWith('assets/studio/cozy/',[StringComparison]::Ordinal)})
if($legacyStudio.Count -ne 17 -or $expectedStudio.Count -ne 467){throw 'Unerwartete Anzahl bestehender oder neuer E191-Laufzeitpfade.'}
foreach($p in $plan.Files){
    if($p -cin $expectedStudio){continue}
    if($p -match '/(studio|probes|preview[s]?|vehicle_previews|raw|source[s]?|review|proof[s]?|saves|tests?)/|\.(blend|py|ps1|rs|svg|pdb|eis)$'){
        throw "Nicht veröffentlichbares Asset: $p"
    }
}
$outsideAssets=@($plan.Files|Where-Object { !$_.StartsWith('assets/',[StringComparison]::Ordinal) })
if($outsideAssets.Count -ne 2 -or 'tools/firing_order/upstream/LICENSE' -cnotin $outsideAssets -or $contract -cnotin $outsideAssets){throw 'Unerwartete Datei ausserhalb von assets/.'}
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
# Source-side negatives live in a tiny disposable Git repository. This tests
# actual Git trees, independent of the offline fixture and without any renderer.
$modelRepo=Join-Path $proof 'Synthetic E236 source'
[IO.Directory]::CreateDirectory((Join-Path $modelRepo 'src/models'))|Out-Null
[IO.Directory]::CreateDirectory((Join-Path $modelRepo 'assets/models/e226'))|Out-Null
Get-Git $modelRepo @('init','-q')|Out-Null
function Save-ModelFixture([string]$Label){
    Get-Git $modelRepo @('add','--','src','assets')|Out-Null
    Get-Git $modelRepo @('-c','user.name=E236 fixture','-c','user.email=e236@invalid.invalid','commit','--no-verify','-qm',$Label)|Out-Null
    Get-Git $modelRepo @('rev-parse','HEAD')
}
function Expect-ModelPlanFailure([string]$Revision,[string]$Reason){
    $rejected=$false;try{Get-RegisteredModelExports $modelRepo $Revision|Out-Null}
    catch{$rejected=$_.Exception.Message.Contains($Reason,[StringComparison]::Ordinal)}
    if(!$rejected){throw "E236-Quellmutation nicht korrekt abgelehnt: $Reason"}
}
foreach($unit in 'early','heavy','transport','work'){Write-Utf8 (Join-Path $modelRepo "src/models/$unit.rs") '// empty fixture family'}
$sourceFile=Join-Path $modelRepo 'src/models/early.rs'
$slots=@(foreach($i in 0..2){'"models/e226/probe_lod'+$i+'.glb"'})
$testOnly='#['+'cfg(test)]'+"`n"+'mod tests { const IGNORE: &str = "models/e226/test_only_lod2.glb"; }'
Write-Utf8 $sourceFile (($slots -join "`n")+"`n"+$testOnly)
$mkRel='assets/models/e226/'
foreach($i in 0..2){Write-Utf8 (Join-Path $modelRepo ($mkRel+"probe_lod$i.glb")) "identity-fixture-$i"}
$readme=Join-Path $modelRepo ($mkRel+'README.md');Write-Utf8 $readme 'identification, not a game asset'
$good=Save-ModelFixture 'complete model fixture'
if(@(Get-RegisteredModelExports $modelRepo $good).Count -ne 4){throw 'E236: Vollstaendiger Testslot oder isolierter Testcode falsch behandelt.'}
$l1=Join-Path $modelRepo ($mkRel+'probe_lod1.glb')
Write-Utf8 $l1 'dirty-fixture'
Expect-ModelPlanFailure $good 'stimmt nicht mit angefordertem Commit'
Write-Utf8 $l1 'identity-fixture-1'
Write-Utf8 $sourceFile (($slots[0],$slots[2] -join "`n")+"`n"+$testOnly)
Expect-ModelPlanFailure (Save-ModelFixture 'partial slot activation') 'Unvollstaendiger produktiver Slot'
Write-Utf8 $sourceFile (($slots -join "`n")+"`n"+$testOnly)
[IO.File]::Delete($l1)
Expect-ModelPlanFailure (Save-ModelFixture 'missing actual export') 'fehlt im Git-Baum'
Write-Utf8 $l1 'identity-fixture-1'
[IO.File]::Delete($readme)
Expect-ModelPlanFailure (Save-ModelFixture 'missing family provenance') 'fehlt im Git-Baum'
Write-Utf8 $readme 'identification, not a game asset'
foreach($i in 0..2){Write-Utf8 (Join-Path $modelRepo ($mkRel+"unregistered_lod$i.glb")) "unregistered-$i"}
Expect-ModelPlanFailure (Save-ModelFixture 'unregistered complete model') 'Nicht registrierter Export'
# Content blobs for the game are synthetic; runtime Studio payloads, fonts and
# legal texts are genuine, copied byte-for-byte. The fixture is NOT a game build.
$fixture=Join-Path $proof 'Verifier Byte Fixture'
[IO.Directory]::CreateDirectory($fixture)|Out-Null
$required=@('eisplanet.exe','assets/balancing.toml',
    'assets/shaders/planet_surface.wesl','assets/shaders/e154_wear_surface.wesl')
foreach($rel in $required){
    $path=Get-SafePath $fixture $rel
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))|Out-Null
    Write-Utf8 $path "fixture:$rel"
}
Copy-Safe (Join-Path $PSScriptRoot 'Play-Eisplanet.cmd') (Join-Path $fixture 'Play-Eisplanet.cmd')
$originalDocuments=@('assets/fonts/QUELLE.md','assets/fonts/FiraSans-License.txt','assets/fonts/FiraMono-License.txt',
    'assets/fonts/FiraSans-Regular.ttf','assets/fonts/FiraSans-Bold.ttf','assets/fonts/FiraMono-Medium.ttf',
    'assets/licenses/fastnoise-lite-1.1.1.txt','assets/licenses/bevy-planet-engine-0.1.1.txt',
    'tools/firing_order/upstream/LICENSE','assets/audio/CREDITS.md','assets/audio/engines/CREDITS.md',
    'assets/audio/world/CREDITS.md','assets/audio/ice_layers/README.md')
$e236Expected=@($plan.ActiveModelExports)
$e236Planned=@($plan.Files|Where-Object {$_ -cmatch '^assets/models/e226/'})
if(!$e236Expected.Count -or (Compare-Object $e236Expected $e236Planned -CaseSensitive)){throw 'E236-Plan ist nicht exakt der produktive Modellpfad-Satz.'}
foreach($rel in $e236Expected){Copy-Safe (Get-SafePath $repo $rel) (Get-SafePath $fixture $rel)}
foreach($rel in $originalDocuments) {
    if($rel -cnotin $plan.Files){throw "Pflichtoriginal fehlt im Plan: $rel"}
    $src=Get-SafePath $repo $rel;$dst=Get-SafePath $fixture $rel
    Copy-Safe $src $dst
    if((Get-Sha $src) -cne (Get-Sha $dst)){throw "Ungleiche Originalbeilage: $rel"}
}
foreach($rel in @($expectedStudio)+@($contract)){
    $src=Get-SafePath $repo $rel;$dst=Get-SafePath $fixture $rel
    Copy-Safe $src $dst
    if((Get-Sha $dst) -cne $plan.RuntimeHashes[$rel]){throw "E191-Original weicht ab: $rel"}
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
$manifest=[ordered]@{schema='eisplanet.local-playtest/v1';version='0.0.0-test';commit='synthetic-verifier-test';locked=$true;profile='release';
    dependency_notices=$count;files=$files}
$mf=Join-Path $fixture 'manifest.json';Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
& $verify -Directory $fixture
$zip=Join-Path $proof 'fixture.zip'
[IO.Compression.ZipFile]::CreateFromDirectory($fixture,$zip,[IO.Compression.CompressionLevel]::Optimal,$false)
Assert-Archive $zip $mf
$extracted=Join-Path $proof 'Fresh Extraction'
[IO.Compression.ZipFile]::ExtractToDirectory($zip,$extracted)
& $verify -Directory $extracted
$p=Join-Path $fixture 'assets/balancing.toml';$original=[IO.File]::ReadAllBytes($p);$changed=[byte[]]$original.Clone();$changed[0]=$changed[0] -bxor 1;[IO.File]::WriteAllBytes($p,$changed)
$rejected=$false;try{& $verify -Directory $fixture}catch{$rejected=$_.Exception.Message -match 'SHA256 stimmt nicht'}
if(!$rejected){throw 'Same-size mutation went undetected.'}
[IO.File]::WriteAllBytes($p,$original)
$extra=Join-Path $fixture 'extra.txt';Write-Utf8 $extra 'not in manifest'
$rejected=$false;try{& $verify -Directory $fixture}catch{$rejected=$_.Exception.Message -match 'Nicht inventarisierte Datei'}
if(!$rejected){throw 'Unexpected entry went undetected.'}
[IO.File]::Delete($extra)
# E236: alter the payload AND inventory together. Baseline positive cases above
# use real, Git-checked model bytes; these negatives do not touch the checkout.
$e236Glbs=@($e236Expected|Where-Object {$_ -cmatch '\.glb$'})
$triplet=@($e236Glbs|Select-Object -First 3)
if($triplet.Count -ne 3 -or $triplet[0] -cnotmatch '_lod0\.glb$'){throw 'E236-Test benoetigt mindestens ein freigegebenes Tripel.'}
function Test-ModelOmission([string[]]$Paths,[string]$Reason){
    $moved=@()
    try {
        foreach($path in $Paths){
            $from=Get-SafePath $fixture $path;$to=Join-Path $proof ('hold-'+[IO.Path]::GetFileName($path))
            [IO.File]::Move($from,$to);$moved+=,@($from,$to)
        }
        $manifest.files=@($files|Where-Object {$_.path -cnotin $Paths})
        Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
        $rejected=$false;try{& $verify -Directory $fixture}catch{$rejected=$_.Exception.Message.Contains($Reason,[StringComparison]::Ordinal)}
        if(!$rejected){throw "E236: Mutation nicht abgelehnt: $($Paths -join ', ')"}
    } finally {
        foreach($pair in $moved){[IO.File]::Move($pair[1],$pair[0])}
        $manifest.files=$files;Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
    }
}
Test-ModelOmission @($triplet[1]) 'Unvollstaendiges Modell-Tripel'
Test-ModelOmission $triplet 'freigegebenen Produktionssatz'
Test-ModelOmission @('assets/models/e226/README.md') 'Familienprovenienz'
foreach($case in @(
    @{path=$triplet[0];source=$triplet[2];reason='freigegebenen Produktionssatz'},
    @{path='assets/models/e226/README.md';source=$null;reason='Familienprovenienz'},
    @{path='assets/models/e226/not-shipped.preview';source=$null;reason='Unerwarteter Familienpfad'},
    @{path='art/muster/source.glb';source=$triplet[0];reason='Raw-Art'}
)){
    $path=$case.path;$dest=Get-SafePath $fixture $path;$exists=[IO.File]::Exists($dest)
    if($exists){$prev=[IO.File]::ReadAllBytes($dest)}
    try {
        [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))|Out-Null
        if($case.source){[IO.File]::Copy((Get-SafePath $fixture $case.source),$dest,$true)}
        else{Write-Utf8 $dest 'E236 synthetic substitute'}
        $manifest.files=@($files|Where-Object {$_.path -cne $path})+@([ordered]@{path=$path;bytes=([IO.FileInfo]::new($dest)).Length;sha256=(Get-Sha $dest)})
        Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
        $rejected=$false;try{& $verify -Directory $fixture}catch{$rejected=$_.Exception.Message.Contains($case.reason,[StringComparison]::Ordinal)}
        if(!$rejected){throw "E236: Mutation nicht korrekt abgelehnt: $path"}
    } finally {
        if($exists){[IO.File]::WriteAllBytes($dest,$prev)}else{[IO.File]::Delete($dest)}
        $manifest.files=$files;Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
    }
}
# Removing the document AND its matching manifest entry must not make a bundle
# valid. Ordinary size/hash validation by itself cannot catch this omission.
$missing='assets/fonts/FiraMono-License.txt';$saved=Join-Path $proof 'temporarily-held-font-notice.txt'
$notice=Get-SafePath $fixture $missing
[IO.File]::Move($notice,$saved)
try{
    $manifest.files=@($files|Where-Object {$_.path -cne $missing})
    Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
    $rejected=$false;try{& $verify -Directory $fixture}
    catch{$rejected=$_.Exception.Message.Contains($missing,[StringComparison]::OrdinalIgnoreCase)}
    if(!$rejected){throw "Fehlende Beilage nicht korrekt erkannt: $missing"}
}finally{
    [IO.File]::Move($saved,$notice)
    $manifest.files=$files;Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
}

# Every path is enforced by one exact pinned contract and verifier membership
# test. Exhaustively omit the 17 original paths and the contract as before;
# representative omissions cover each new Cozy family without redundantly
# rehashing the entire 490-file fixture 450 more times. These mutations never
# touch the real source or a release.
$missingRuntimeCases=0
$held=Join-Path $proof 'temporarily-held-runtime-file'
foreach($missing in @($legacyStudio)+@($cozyExamples)+@($contract)){
    $originalPath=Get-SafePath $fixture $missing
    [IO.File]::Move($originalPath,$held)
    try{
        $manifest.files=@($files|Where-Object {$_.path -cne $missing})
        Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
        $rejected=$false;try{& $verify -Directory $fixture}
        catch{$rejected=$_.Exception.Message.Contains($missing,[StringComparison]::OrdinalIgnoreCase)}
        if(!$rejected){throw "Fehlende E191-Laufzeitdatei nicht korrekt erkannt: $missing"}
        $missingRuntimeCases++
    }finally{
        [IO.File]::Move($held,$originalPath)
        $manifest.files=$files;Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
    }
}
$unapproved='assets/studio/cozy/fixture-preview.png'
$unapprovedPath=Get-SafePath $fixture $unapproved
[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($unapprovedPath))|Out-Null
Write-Utf8 $unapprovedPath 'fixture:unapproved'
try{
    $manifest.files=@($files)+@([ordered]@{path=$unapproved;bytes=(Get-Item -LiteralPath $unapprovedPath).Length;sha256=(Get-Sha $unapprovedPath)})
    Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
    $rejected=$false;try{& $verify -Directory $fixture}catch{$rejected=$_.Exception.Message.Contains($unapproved,[StringComparison]::OrdinalIgnoreCase)}
    if(!$rejected){throw 'Nicht freigegebene Studio-Vorschau akzeptiert.'}
}finally{
    [IO.File]::Delete($unapprovedPath)
    $manifest.files=$files;Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
}
$duplicate=$expectedStudio[0]
try{
    $manifest.files=@($files)+@($files|Where-Object {$_.path -ceq $duplicate})
    Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
    $rejected=$false;try{& $verify -Directory $fixture}catch{$rejected=$_.Exception.Message -match 'doppelter Manifestpfad' -and $_.Exception.Message.Contains($duplicate)}
    if(!$rejected){throw 'Doppelter Studio-Pfad akzeptiert.'}
}finally{$manifest.files=$files;Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)}
# A maliciously shortened contract and matching recomputed payload inventory
# are still a different source contract and must fail its independent pin.
$contractFile=Get-SafePath $fixture $contract
$contractBytes=[IO.File]::ReadAllBytes($contractFile)
$missing=$sourceContract.base[0];$missingPath=Get-SafePath $fixture $missing
[IO.File]::Move($missingPath,$held)
try{
    $shortened=[ordered]@{schema=$sourceContract.schema;base=@($sourceContract.base|Where-Object {$_ -cne $missing});ambience=@($sourceContract.ambience)}
    Write-Utf8 $contractFile ($shortened|ConvertTo-Json -Depth 6)
    $manifest.files=@($files|Where-Object {$_.path -cnotin @($missing,$contract)})+@([ordered]@{
       path=$contract;bytes=(Get-Item -LiteralPath $contractFile).Length;sha256=(Get-Sha $contractFile)})
    Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
    $rejected=$false;try{& $verify -Directory $fixture}catch{$rejected=$_.Exception.Message.Contains($contract,[StringComparison]::OrdinalIgnoreCase)}
    if(!$rejected){throw 'Gekürzter Runtime-Vertrag mit aktualisiertem Inventar akzeptiert.'}
}finally{
    [IO.File]::WriteAllBytes($contractFile,$contractBytes);[IO.File]::Move($held,$missingPath)
    $manifest.files=$files;Write-Utf8 $mf ($manifest|ConvertTo-Json -Depth 6)
}
& $verify -Directory $fixture
$summary=[ordered]@{asset_count=$plan.Files.Count;glb_resource_links=$plan.Refs.Count;source_exclusion=$true;path_traversals_rejected=5;
    e236_active_glbs=$e236Glbs.Count;e236_negative_package_cases=7;e236_negative_source_cases=5;original_files_verified=$originalDocuments.Count;runtime_original_files_verified=$expectedStudio.Count+1;runtime_studio_files=$expectedStudio.Count;
    cozy_runtime_counts=$cozyGroups;cozy_omission_examples=$cozyExamples;legacy_runtime_files=$legacyStudio.Count;
    missing_runtime_and_manifest_row_cases=$missingRuntimeCases;unapproved_studio_with_manifest_row_rejected=$true;
    duplicate_studio_manifest_row_rejected=$true;shortened_contract_and_manifest_rejected=$true;
    missing_notice_and_manifest_row_rejected=$true;fixture_validated=$true;zip_validated=$true;fresh_extraction_verified=$true;same_size_tampering_rejected=$true;untracked_file_rejected=$true}
Write-Utf8 (Join-Path $proof 'rules-summary.json') ($summary|ConvertTo-Json)
Write-Host 'PASS: exact E191/E235 runtime closure, original contract and notices, unsafe paths, byte mutation, missing/extra/duplicate Studio files, ZIP.'
