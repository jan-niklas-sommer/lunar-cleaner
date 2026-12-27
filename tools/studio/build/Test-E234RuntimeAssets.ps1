#requires -Version 7.0
<#
   E234 runtime omission regression. Only a synthetic one-component
   Test-PackageRules archive is accepted. No EXE start, Cargo or GPU use.
   Every negative gets a fresh private extraction and matching payload hashes;
   the input archive and the positive extraction are never altered.
#>
[CmdletBinding()]
param([Parameter(Mandatory)][string]$FixtureArchive,
      [string]$ProofDirectory=(Join-Path ([IO.Path]::GetTempPath()) ('E234-runtime-'+[guid]::NewGuid().ToString('N'))),
      # Test-only explicit source contract for the not-yet-integrated candidate.
      # Never forwarded to Verify-Playtest, which has its one independent pin.
      [string]$SourceContract)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
$verify=Join-Path $PSScriptRoot 'Verify-Playtest.ps1'
$repo=[IO.Path]::GetFullPath((Get-Git $PSScriptRoot @('rev-parse','--show-toplevel')))
$archive=[IO.Path]::GetFullPath($FixtureArchive)
$proof=[IO.Path]::GetFullPath($ProofDirectory)
$temp=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath([IO.Path]::GetTempPath()))+[IO.Path]::DirectorySeparatorChar
if (!$proof.StartsWith($temp,[StringComparison]::OrdinalIgnoreCase) -or (Test-Path -LiteralPath $proof)) {throw 'Neuer Unterordner im Temp-Verzeichnis erforderlich.'}
Assert-NoReparse $archive
Assert-NoReparse $proof
$archiveHash=Get-Sha $archive
[IO.Directory]::CreateDirectory($proof)|Out-Null
$baseline=Join-Path $proof 'good'
[IO.Compression.ZipFile]::ExtractToDirectory($archive,$baseline)
$mf=Join-Path $baseline 'manifest.json'
$meta=Get-Content -LiteralPath $mf -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable
if($meta.commit -cne 'synthetic-verifier-test' -or $meta.dependency_notices -ne 1){throw 'Nur synthetische Ein-Komponenten-Fixture akzeptiert.'}
& $verify -Directory $baseline
Assert-Archive $archive $mf
$contractPath='tools/e191_runtime_assets.json'
$sourceContractFile=Join-Path $repo $contractPath
if($SourceContract){$sourceContractFile=[IO.Path]::GetFullPath($SourceContract)}
Assert-NoReparse $sourceContractFile
$sourceContractData=Get-Content -LiteralPath $sourceContractFile -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable
$runtime=@($sourceContractData.base)+@($sourceContractData.ambience)
if($sourceContractData.base.Count -ne 461 -or $sourceContractData.ambience.Count -ne 6){throw 'Aktualisierte Runtime-Liste braucht eine abgestimmte Regression.'}
if((Get-Sha $sourceContractFile) -cne (Get-Sha (Join-Path $baseline $contractPath))){throw 'Fixture-Vertrag entspricht nicht der expliziten Originalquelle.'}
foreach($p in $runtime) {
    if((Get-Sha (Join-Path $repo $p)) -cne (Get-Sha (Join-Path $baseline $p))){throw "Fixture entspricht nicht der Originalquelle: $p"}
}
# Test all 467 genuine originals above; exercise the exact mandatory-set branch
# exhaustively for the previous 17 entries and representative Cozy size/variant,
# equipment, menu and HUD entries, without rehashing 490 files 467 times.
$legacyRuntime=@($sourceContractData.base[0..10])+@($sourceContractData.ambience)
$cozySamples=@(
    'assets/studio/cozy/icons/status/raster/ice-alien-16.png',
    'assets/studio/cozy/icons/status/raster/ice-alien-ink-24.png',
    'assets/studio/cozy/icons/status/raster/ice-ancient-light-48.png',
    'assets/studio/cozy/icons/status/raster/ice-ancient-snow-96.png',
    'assets/studio/cozy/icons/equipment/raster/atem-16.png',
    'assets/studio/cozy/icons/equipment/raster/g_klasse-24.png',
    'assets/studio/cozy/icons/equipment/raster/feuerzeug-48.png',
    'assets/studio/cozy/icons/equipment/raster/cessna-96.png',
    'assets/studio/cozy/menus/fieldbook.png',
    'assets/studio/cozy/menus/button-disabled.png',
    'assets/studio/cozy/menus/postcard-radio.png',
    'assets/studio/cozy/menus/icon-settings.png',
    'assets/studio/cozy/hud/reticle.png',
    'assets/studio/cozy/hud/track.png',
    'assets/studio/cozy/hud/notice.png',
    'assets/studio/cozy/hud/radio.png'
)
foreach($p in $cozySamples){if($p -cnotin $runtime){throw "Cozy-Stichprobe fehlt im Runtime-Vertrag: $p"}}
# Stream hash is equivalent SHA256; avoids per-file cmdlet overhead in the
# test harness only. Verifier keeps its production payload checking unchanged.
function Get-FixtureSha([string]$Path) {
    $stream=[IO.File]::OpenRead($Path)
    $sha=[Security.Cryptography.SHA256]::Create()
    try { ([BitConverter]::ToString($sha.ComputeHash($stream))).Replace('-','').ToLowerInvariant() }
    finally {$sha.Dispose();$stream.Dispose()}
}

$results=[Collections.Generic.List[object]]::new()
function Case([string]$Name,[scriptblock]$Change,[string]$Expected,[scriptblock]$Records={},[switch]$Pass) {
    $dir=Join-Path $proof $Name
    [IO.Compression.ZipFile]::ExtractToDirectory($archive,$dir)
    $mf=Join-Path $dir 'manifest.json'
    $meta=Get-Content -LiteralPath $mf -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable
    & $Change
    # Deliberately recalculate all lengths and SHA256, then optionally mutate
    # names/duplicates without changing the authentic bytes or their hashes.
    $meta.files=@(foreach($f in Get-ChildItem -LiteralPath $dir -File -Recurse -Force|Where-Object {$_.FullName -cne $mf}){
       [ordered]@{path=[IO.Path]::GetRelativePath($dir,$f.FullName).Replace('\','/');bytes=$f.Length;sha256=(Get-FixtureSha $f.FullName)}
    })
    $extraRows=@(& $Records)
    # Records receives $meta by dynamic scope; use append-only output when desired.
    $meta.files+=@($extraRows|Where-Object {$_})
    Write-Utf8 $mf ($meta|ConvertTo-Json -Depth 10)
    $errorText=$null
    try {& $verify -Directory $dir} catch {$errorText=$_.Exception.Message}
    if($Pass) {
        if($errorText){throw "Korrekte Fixture abgelehnt (${Name}): $errorText"}
        $results.Add([ordered]@{case=$Name;outcome='accepted-as-expected';payload_rehashed=$true})
    } else {
        if(!$errorText){throw "Paket trotz Defekt akzeptiert: $Name"}
        if($errorText -notmatch $Expected){throw "Unerwartete Ablehnung (${Name}): $errorText"}
        $results.Add([ordered]@{case=$Name;outcome='rejected-as-expected';payload_rehashed=$true;reason=$errorText})
    }
    # Keep baseline and results; discard only our own just-extracted test case,
    # after checking the exact absolute directory and no reparse descendants.
    $resolved=[IO.Path]::GetFullPath($dir)
    if([IO.Path]::GetDirectoryName($resolved) -cne $proof -or [IO.Path]::GetFileName($resolved) -cne $Name){throw 'Pruefpfad ausserhalb des eigenen Proof-Roots.'}
    Assert-NoReparse $resolved
    foreach($item in Get-ChildItem -LiteralPath $resolved -Recurse -Force){
        if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Kein loeschbarer Testbaum mit Reparse-Point.'}
    }
    [IO.Directory]::Delete($resolved,$true)
}
function Rewrite-Contract([scriptblock]$Edit) {
    $cp=Join-Path $dir $contractPath
    $c=Get-Content -LiteralPath $cp -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable
    & $Edit
    Write-Utf8 $cp ($c|ConvertTo-Json -Depth 5)
}

# Exhaustive legacy omissions, representative Cozy omissions. Every one of
# the 467 entries is independently required by the same pinned runtime set.
$i=0
foreach($missing in $legacyRuntime){
    $i++
    Case ("omitted-runtime-{0:D2}" -f $i) {[IO.File]::Delete((Join-Path $dir $missing))} ("Runtime-Pflichtasset.*"+[regex]::Escape($missing))
}
$i=0
foreach($missing in $cozySamples){
    $i++
    Case ("omitted-cozy-{0:D2}" -f $i) {[IO.File]::Delete((Join-Path $dir $missing))} ("Runtime-Pflichtasset.*"+[regex]::Escape($missing))
}
Case 'contract-and-cozy-icon-omitted' {
    Rewrite-Contract {$c.base=@($c.base|Where-Object {$_ -cne 'assets/studio/cozy/icons/equipment/raster/atem-16.png'})}
    [IO.File]::Delete((Join-Path $dir 'assets/studio/cozy/icons/equipment/raster/atem-16.png'))
} 'Runtime-Vertrag abweichend'
Case 'omitted-contract' {[IO.File]::Delete((Join-Path $dir $contractPath))} 'Runtime-Vertrag nicht exakt inventarisiert'
Case 'contract-and-shader-omitted' {
    Rewrite-Contract {$c.base=@($c.base|Where-Object {$_ -cne 'assets/studio/e169/sky.wesl'})}
    [IO.File]::Delete((Join-Path $dir 'assets/studio/e169/sky.wesl'))
} 'Runtime-Vertrag abweichend'
Case 'contract-duplicate' {
    Rewrite-Contract {$c.ambience+=@($c.ambience[0])}
} 'Runtime-Vertrag abweichend'
Case 'contract-expanded-with-preview' {
    $p='assets/studio/e177/burner_reference.png'
    Rewrite-Contract {$c.base+=@($p)}
    Copy-Safe (Join-Path $repo $p) (Join-Path $dir $p)
} 'Runtime-Vertrag abweichend'
Case 'contract-shape-altered' {
    Rewrite-Contract {$c.schema='eisplanet.new-runtime/v1'}
} 'Runtime-Vertrag abweichend'
Case 'contract-only-reformatted' {
    $p=Join-Path $dir $contractPath
    Write-Utf8 $p ((Get-Content -LiteralPath $p -Raw -Encoding utf8)|ConvertFrom-Json -AsHashtable|ConvertTo-Json -Depth 5 -Compress)
} 'Runtime-Vertrag abweichend'
Case 'contract-lf-checkout' {
    $p=Join-Path $dir $contractPath
    Write-Utf8 $p ([IO.File]::ReadAllText($p).Replace("`r`n","`n"))
} '' -Pass
Case 'contract-crlf-checkout' {
    $p=Join-Path $dir $contractPath
    $lf=[IO.File]::ReadAllText($p).Replace("`r`n","`n")
    Write-Utf8 $p ($lf.Replace("`n","`r`n"))
} '' -Pass
Case 'empty-cozy-hud-asset' {
    [IO.File]::WriteAllBytes((Join-Path $dir 'assets/studio/cozy/hud/scan.png'),[byte[]]@())
} 'Leere Pflichtbeilage.*hud/scan'
Case 'empty-studio-asset' {
    [IO.File]::WriteAllBytes((Join-Path $dir 'assets/studio/skybox-probe/cloud-relief.png'),[byte[]]@())
} 'Leere Pflichtbeilage.*cloud-relief'
Case 'unauthorised-preview' {
    $p='assets/studio/e177/burner_reference.png'
    Copy-Safe (Join-Path $repo $p) (Join-Path $dir $p)
} 'Nicht freigegebene Studio-Datei.*burner_reference'
Case 'unauthorised-baker' {
    $p='assets/studio/skybox-probe/sculpt_clouds.py'
    Copy-Safe (Join-Path $repo $p) (Join-Path $dir $p)
} 'Nicht freigegebene Studio-Datei.*sculpt_clouds'
# The complete path set is exact. The same approved broad visual family does
# not authorise additional heater PNGs, SVG masters, decorative or trim files.
$blockedCozy=@(
    'assets/studio/cozy/icons/heater/raster/erklaeren-16.png',
    'assets/studio/cozy/icons/status/ice-alien.svg',
    'assets/studio/cozy/menus/glutchen-sticker.png',
    'assets/studio/cozy/trims/common/base_color.png'
)
$i=0
foreach($extra in $blockedCozy) {
    $i++
    Case ("unauthorised-cozy-{0:D2}" -f $i) {Copy-Safe (Join-Path $repo $extra) (Join-Path $dir $extra)} ("Nicht freigegebene Studio-Datei.*"+[regex]::Escape($extra))
}
Case 'duplicate-runtime-row' {} 'doppelter Manifestpfad' {
    $meta.files|Where-Object {$_.path -ceq 'assets/studio/e169/sky.wesl'}
}
Case 'duplicate-runtime-row-case' {} 'doppelter Manifestpfad' {
    $original=$meta.files|Where-Object {$_.path -ceq 'assets/studio/e169/sky.wesl'}
    @{path='ASSETS/studio/e169/sky.wesl';bytes=$original.bytes;sha256=$original.sha256}
}
Case 'runtime-row-wrong-case' {} 'Nicht inventarisierte Datei' {
    ($meta.files|Where-Object {$_.path -ceq 'assets/studio/e169/sky.wesl'}).path='assets/Studio/e169/sky.wesl'
}
Case 'runtime-row-dot-alias' {} 'Ung.ltiger oder doppelter Manifestpfad' {
    ($meta.files|Where-Object {$_.path -ceq 'assets/studio/e169/sky.wesl'}).path='assets/./studio/e169/sky.wesl'
}
Case 'runtime-row-backslash-alias' {} 'Ung.ltiger oder doppelter Manifestpfad' {
    ($meta.files|Where-Object {$_.path -ceq 'assets/studio/e169/sky.wesl'}).path='assets\studio\e169\sky.wesl'
}
Case 'runtime-row-trailing-dot-alias' {} 'Ung.ltiger oder doppelter Manifestpfad' {
    ($meta.files|Where-Object {$_.path -ceq 'assets/studio/e169/sky.wesl'}).path='assets/studio./e169/sky.wesl'
}
Case 'ambience-world-credit-omitted' {[IO.File]::Delete((Join-Path $dir 'assets/audio/world/CREDITS.md'))} 'Pflichtbeilage.*world/CREDITS'
Case 'ambience-ice-credit-omitted' {[IO.File]::Delete((Join-Path $dir 'assets/audio/ice_layers/README.md'))} 'Pflichtbeilage.*ice_layers/README'
Case 'ambience-engine-credit-omitted' {[IO.File]::Delete((Join-Path $dir 'assets/audio/engines/CREDITS.md'))} 'Pflichtbeilage.*engines/CREDITS'
Case 'ambience-firing-license-omitted' {[IO.File]::Delete((Join-Path $dir 'tools/firing_order/upstream/LICENSE'))} 'Pflichtbeilage.*firing_order/upstream/LICENSE'
Case 'ambience-reference-altered' {
    $p=Join-Path $dir 'assets/studio/ambience/CREDITS.md'
    Write-Utf8 $p ([IO.File]::ReadAllText($p).Replace('../../audio/world/CREDITS.md','../../audio/world/unrelated.md'))
} 'Fehlender Quellenverweis.*world/CREDITS'

if((Get-Sha $archive) -cne $archiveHash){throw 'Original-Fixture veraendert.'}
& $verify -Directory $baseline
$negatives=@($results|Where-Object {$_.outcome -ceq 'rejected-as-expected'}).Count
$positives=@($results|Where-Object {$_.outcome -ceq 'accepted-as-expected'}).Count
$summary=[ordered]@{schema='eisplanet.e234-runtime-verifier-regression/v1';baseline='PASS';baseline_fixture_sha256=$archiveHash;
    runtime_originals_verified=$runtime.Count;contract_original_verified=$true;negative_cases=$negatives;additional_positive_cases=$positives;
    legacy_runtime_omissions=$legacyRuntime.Count;cozy_omission_samples=$cozySamples.Count;excluded_cozy_samples=$blockedCozy.Count;
    cases=$results.ToArray();synthetic_fixture_only=$true;native_game_started=$false}
Write-Utf8 (Join-Path $proof 'runtime-verify.json') ($summary|ConvertTo-Json -Depth 8)
Write-Host "PASS: $($runtime.Count) genuine runtime originals + contract, $negatives negative cases, $positives additional positive case; $proof"
