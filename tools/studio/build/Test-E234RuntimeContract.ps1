#requires -Version 7.0
<#
Independent E234 cross-component check. Use only a newly generated Test-PackageRules
fixture.zip, never a game build or a user profile. No Cargo, GPU, game process or
network. All written files (including a tiny disposable Git repository) are below
the new ProofDirectory. The input archive and the source checkout remain read-only.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$ProofDirectory,
    [Parameter(Mandatory)][string]$FixtureArchive,
    # Only for a disposable local source snapshot; default is the checkout.
    [string]$SourceRepository
)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
$repo=[IO.Path]::GetFullPath((Get-Git $PSScriptRoot @('rev-parse','--show-toplevel')))
if($SourceRepository){
    $repo=[IO.Path]::GetFullPath($SourceRepository)
    $temp=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath([IO.Path]::GetTempPath()))+[IO.Path]::DirectorySeparatorChar
    if(!$repo.StartsWith($temp,[StringComparison]::OrdinalIgnoreCase) -or !(Test-Path -LiteralPath (Join-Path $repo '.git') -PathType Container)){
        throw 'SourceRepository is only for a disposable local Git repository below Temp.'
    }
    Assert-NoReparse $repo
}
$commit=Get-Git $repo @('rev-parse','HEAD')
$proof=[IO.Path]::GetFullPath($ProofDirectory)
$inputZip=[IO.Path]::GetFullPath($FixtureArchive)
$tempPrefix=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath([IO.Path]::GetTempPath()))+[IO.Path]::DirectorySeparatorChar
if(!$proof.StartsWith($tempPrefix,[StringComparison]::OrdinalIgnoreCase) -or (Test-Path -LiteralPath $proof)){throw 'Use a new proof subdirectory below the system temporary directory.'}
if(!(Test-Path -LiteralPath $inputZip -PathType Leaf)){throw 'Missing synthetic fixture archive.'}
Assert-NoReparse $proof
Assert-NoReparse $inputZip
[IO.Directory]::CreateDirectory($proof)|Out-Null
$initialZipSha=Get-Sha $inputZip

function Assert-ExactNames([string[]]$Expected,[string[]]$Actual,[string]$Context) {
    $left=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $right=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach($p in $Expected){if(!$left.Add($p)){throw "$Context duplicate expected path: $p"}}
    foreach($p in $Actual){if(!$right.Add($p)){throw "$Context duplicate actual path: $p"}}
    if(!$left.SetEquals($right)){
        $missing=@($left|Where-Object {!$right.Contains($_)})
        $extra=@($right|Where-Object {!$left.Contains($_)})
        throw "$Context missing [$($missing -join ', ')] unexpected [$($extra -join ', ')]"
    }
}

# Independent test-only support for two reviewed source revisions. Production
# plan/verifier each have ONE active pin; this harness cannot override either.
$contractRel='tools/e191_runtime_assets.json'
$contractFile=Join-Path $repo $contractRel
$utf8=[Text.UTF8Encoding]::new($false,$true)
$raw=$utf8.GetString([IO.File]::ReadAllBytes($contractFile))
$normalized=$raw.Replace([string]([char]13)+[char]10,[string][char]10)
$contractDigest=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($utf8.GetBytes($normalized))).ToLowerInvariant()
$cozyCandidate=$contractDigest -ceq 'b4681618f3a5c3c4b2ecc63bc01c33974fd8052daaa726a59c93874b7a33c659'
if(!$cozyCandidate -and $contractDigest -cne '392b32f08d307c3ffc5f801ffba0624e51f04781087eedb99cd6745be3413395'){throw 'Unreviewed source runtime contract.'}
$contract=$raw|ConvertFrom-Json -AsHashtable
if($contract.schema -cne 'eisplanet.e191-runtime-assets/v1'){throw 'Core runtime schema changed.'}
$expected=@($contract.base)+@($contract.ambience)
$sides=@('assets/studio/skybox-probe/painted.wesl','assets/studio/skybox-probe/cloud-relief.png')
foreach($p in $sides){if($p -cnotin $contract.base){throw "Missing E235 core runtime asset: $p"}}
if(@($contract.ambience).Count -ne 6 -or $expected.Count -ne $(if($cozyCandidate){467}else{17})){throw 'Wrong reviewed contract count.'}

# Exact independent ID/tier enumeration, not a broad packaging glob.
$statusIds='ice-alien ice-ancient ice-black ice-blue ice-crystal ice-glacier ice-normal ice-snow nav-homebase nav-map nav-shop nav-statistics resource-gas resource-money resource-plasma resource-power warning weather-blizzard weather-clear weather-fog weather-freezing-rain weather-thunderstorm' -split ' '
$equipmentIds='atem bunsenbrenner cessna doppel_unkrautbrenner feuerstock feuerzeug flammenwerfer g_klasse grosser_flammenwerfer hovercraft lava_gun lavawerfer plasmagewehr plasmapistole plasmawerfer raumschiff sturmfeuerzeug unimog unkrautbrenner' -split ' '
$cozy=@()
if($cozyCandidate){
    $cozy=@(foreach($id in $statusIds){foreach($style in '','-ink','-light','-snow'){foreach($tier in 16,24,48,96){"assets/studio/cozy/icons/status/raster/$($id)$($style)-$($tier).png"}}})
    $cozy+=@(foreach($id in $equipmentIds){foreach($tier in 16,24,48,96){"assets/studio/cozy/icons/equipment/raster/$id-$tier.png"}})
    $cozy+=@(foreach($name in ('fieldbook button-primary button-rest button-hot button-down button-disabled focus-ring error-ring icon-solo icon-duo icon-settings icon-back postcard-radio postcard-camp' -split ' ')){"assets/studio/cozy/menus/$name.png"})
    $cozy+=@(foreach($name in ('pouch radio instrument scan notice price reticle track' -split ' ')){"assets/studio/cozy/hud/$name.png"})
    [string[]]$cozy=$cozy
    [Array]::Sort($cozy,[StringComparer]::Ordinal)
    if($cozy.Count -ne 450 -or ($contract.base[11..460] -join '|') -cne ($cozy -join '|')){throw 'Wrong exact Cozy suffix.'}
}
Assert-ExactNames $cozy @($expected|Where-Object {$_ -cmatch '^assets/studio/cozy/'}) 'Reviewed Cozy subset'
foreach($p in $expected){
    if($p -cnotmatch '^assets/studio/' -or $p -match '/probes?/|/proofs?/|/sources?/|/trims/|\.(py|blend|rs|svg)$'){throw "Unexpected source: $p"}
}
$plan=Get-AssetPlan $repo $commit
Assert-ExactNames $expected @($plan.Files|Where-Object {$_ -match '^assets/studio/'}) 'Production Studio plan'
Assert-ExactNames $expected @($plan.RuntimeStudioFiles) 'Runtime subset'
if($plan.RuntimeContractPath -cne $contractRel){throw 'Wrong contract destination.'}
Assert-ExactNames @($contractRel,'tools/firing_order/upstream/LICENSE') @($plan.Files|Where-Object {$_ -notmatch '^assets/'}) 'Outside-asset plan'
$allRuntime=@($contractRel)+$expected
$sourceHashes=[Collections.Generic.Dictionary[string,string]]::new([StringComparer]::Ordinal)
# Batch Git identities to remain practical for 468 files.
$tree=[Collections.Generic.Dictionary[string,string]]::new([StringComparer]::Ordinal)
foreach($row in (Get-Git $repo @('-c','core.quotepath=false','ls-tree','-r',$commit,'--','assets/studio',$contractRel))){
    if($row -cmatch '^100(?:644|755) blob ([a-f0-9]{40,64})\t(.+)$'){$tree.Add($Matches[2],$Matches[1])}
}
$working=@($allRuntime|& git -C $repo hash-object --stdin-paths)
if($LASTEXITCODE -ne 0 -or $working.Count -ne $allRuntime.Count){throw 'Git source batch hash failed.'}
for($i=0;$i -lt $allRuntime.Count;$i++){
    $p=$allRuntime[$i]
    if(!$tree.ContainsKey($p) -or $working[$i] -cne $tree[$p]){throw "Source blob mismatch: $p"}
    $full=Join-Path $repo $p
    if((Get-Item -LiteralPath $full).Length -le 0){throw "Empty source: $p"}
    $hash=Get-Sha $full
    if($plan.RuntimeHashes[$p] -cne $hash){throw "Wrong plan byte snapshot: $p"}
    $sourceHashes.Add($p,$hash)
}
$cozyBytes=0L
$cozyFamilies=[ordered]@{}
foreach($p in $cozy){
    $bytes=[IO.File]::ReadAllBytes((Get-SafePath $repo $p))
    $cozyBytes+=$bytes.Length
    if($bytes.Length -lt 33 -or [Convert]::ToHexString([byte[]]$bytes[0..7]) -cne '89504E470D0A1A0A' -or
       [Text.Encoding]::ASCII.GetString($bytes,12,4) -cne 'IHDR'){throw "Not a real PNG: $p"}
    if($p -cmatch '/icons/(status|equipment)/raster/.+-(16|24|48|96)\.png$'){
        $family=$Matches[1];$tier=[int]$Matches[2]
        $w=[Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($bytes,16))
        $h=[Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($bytes,20))
        if($w -ne $tier -or $h -ne $tier){throw "Wrong tier geometry: $p"}
    }elseif($p -cmatch '/cozy/(menus|hud)/'){$family=$Matches[1]}
    else{throw "Unreviewed Cozy family: $p"}
    if(!$cozyFamilies.Contains($family)){$cozyFamilies[$family]=[ordered]@{count=0;bytes=0L}}
    $cozyFamilies[$family].count++
    $cozyFamilies[$family].bytes+=$bytes.Length
}
if($cozyCandidate -and ($cozyBytes -ne 947136 -or $cozyFamilies.status.count -ne 352 -or
    $cozyFamilies.equipment.count -ne 76 -or $cozyFamilies.menus.count -ne 14 -or $cozyFamilies.hud.count -ne 8)){
    throw 'Cozy candidate does not match the reviewed original PNG snapshot.'
}
$excludedCozy=@($tree.Keys|Where-Object {$_ -cmatch '^assets/studio/cozy/' -and $_ -cnotin $cozy})
$excludedHeater=@($excludedCozy|Where-Object {$_ -cmatch '/icons/heater/raster/[^/]+\.png$'})
if($cozyCandidate -and $excludedHeater.Count -ne 20){throw 'Expected all 20 Heater raster proposals to remain excluded.'}
foreach($p in $excludedCozy){if($p -in $plan.Files){throw "Excluded Cozy path unexpectedly planned: $p"}}

# The E180 source metadata independently closes the four rendered WAVs and the
# already packaged five project samples. Credits alone do not prove their identity.
$audio=Get-Content -LiteralPath (Join-Path $repo 'assets/studio/ambience/manifest.json') -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable
Assert-ExactNames @($contract.ambience|Where-Object {$_ -cmatch '\.wav$'}) @($audio.layers|ForEach-Object {"assets/studio/ambience/$($_.file)"}) 'E180 wave provenance'
Assert-ExactNames @('audio/world/wind.wav','audio/ice_layers/forest_wind.wav','audio/ice_layers/forest_call_0.wav','audio/ice_layers/forest_call_1.wav','audio/ice_layers/forest_call_2.wav') @($audio.project_sources.asset) 'E180 project source provenance'
foreach($layer in $audio.layers){
    $p="assets/studio/ambience/$($layer.file)"
    if(!$sourceHashes.ContainsKey($p) -or $sourceHashes[$p] -cne $layer.sha256){
        throw "E180 generated waveform differs from provenance: $p"
    }
}
foreach($sample in $audio.project_sources){
    $p="assets/$($sample.asset)"
    if($p -cnotin $plan.Files -or (Get-Sha (Get-SafePath $repo $p)) -cne $sample.sha256){
        throw "E180 source reference changed or omitted: $p"
    }
}

# Tiny disposable source repository: unlike a damaged packaged manifest, this
# catches an omitted input even before staging. The legacy names are minimal
# synthetic prerequisites; only the real allowlist is copied.
$mini=Join-Path $proof 'Synthetic source repository'
[IO.Directory]::CreateDirectory($mini)|Out-Null
Get-Git $mini @('-c','init.defaultBranch=main','init','-q')|Out-Null
foreach($entry in @(@('core.autocrlf','false'),@('user.name','E234 synthetic QA'),@('user.email','qa@example.invalid'),@('commit.gpgsign','false'))){
    Get-Git $mini @('config','--local',$entry[0],$entry[1])|Out-Null
}
$hooks=Join-Path $mini '.git/no-hooks'
[IO.Directory]::CreateDirectory($hooks)|Out-Null
Get-Git $mini @('config','--local','core.hooksPath',$hooks)|Out-Null
$base=@('assets/balancing.toml','assets/fonts/FiraSans-Regular.ttf',
    'assets/shaders/planet_surface.wesl','assets/shaders/e154_wear_surface.wesl','assets/audio/engines/mix.toml',
    'assets/nature/manifest.toml','assets/models/transport/g_klasse.glb','assets/materials/trims/vehicles/base_color.png',
    'assets/fonts/FiraSans-Bold.ttf','assets/fonts/FiraMono-Medium.ttf','assets/fonts/QUELLE.md','assets/fonts/FiraSans-License.txt',
    'assets/fonts/FiraMono-License.txt','assets/audio/engines/CREDITS.md','assets/audio/CREDITS.md','assets/nature/README.md',
    'assets/licenses/fastnoise-lite-1.1.1.txt','assets/licenses/bevy-planet-engine-0.1.1.txt','assets/audio/world/CREDITS.md',
    'assets/audio/ice_layers/README.md','tools/firing_order/upstream/LICENSE')
$unapproved=@('assets/studio/cozy/trims/station/base_color.png','assets/studio/skybox-probe/sculpt_clouds.py',
    'assets/studio/e177/render_proof.png','assets/studio/ambience/unreviewed.wav','assets/studio/e169/OTHER-README.md',
    'assets/studio/cozy/icons/heater/raster/jubeln-48.png','assets/studio/cozy/icons/status/raster/unreviewed-96.png',
    'assets/studio/cozy/icons/equipment/raster/unreviewed-24.png','assets/studio/cozy/menus/postcard-thaw.png',
    'assets/studio/cozy/hud/source/pouch.svg','assets/studio/cozy/menus/preview-sheet.png')
foreach($p in ($base+$expected+$unapproved)){
    $destination=Get-SafePath $mini $p
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($destination))|Out-Null
    if($p.EndsWith('.glb')){
        # Valid GLB v2 container with no external references; not a model.
        $json=[Text.Encoding]::UTF8.GetBytes('{"asset":{"version":"2.0"},"images":[],"buffers":[]}')
        $jsonSize=[int]([Math]::Ceiling($json.Length/4)*4)
        $buffer=[IO.MemoryStream]::new()
        $writer=[IO.BinaryWriter]::new($buffer)
        try{
            $writer.Write([uint32]0x46546C67);$writer.Write([uint32]2)
            $writer.Write([uint32](20+$jsonSize));$writer.Write([uint32]$jsonSize)
            $writer.Write([uint32]0x4E4F534A);$writer.Write($json)
            for($i=$json.Length;$i -lt $jsonSize;$i++){$writer.Write([byte]32)}
            $writer.Flush();[IO.File]::WriteAllBytes($destination,$buffer.ToArray())
        }finally{$writer.Dispose();$buffer.Dispose()}
    }else{
        Write-Utf8 $destination "Synthetic input: $p"
    }
}
Copy-Safe $contractFile (Get-SafePath $mini $contractRel)
Get-Git $mini @('add','--','assets','tools')|Out-Null
Get-Git $mini @('commit','--no-verify','-qm','Synthetic E234 plan fixture')|Out-Null
$good=Get-Git $mini @('rev-parse','HEAD')
$miniPlan=Get-AssetPlan $mini $good
Assert-ExactNames ($base+$allRuntime) $miniPlan.Files 'Tiny fixture plan'
foreach($p in $unapproved){if($p -in $miniPlan.Files){throw "Unapproved payload admitted: $p"}}
$missing=$sides[1]
$miniMissing=Get-SafePath $mini $missing
$held=Join-Path $proof 'held-fixture-cloud.txt'
[IO.File]::Move($miniMissing,$held)
$rejected=$false
try{Get-AssetPlan $mini $good|Out-Null}
catch{$rejected=$_.Exception.Message.Contains($missing,[StringComparison]::Ordinal)}
if(!$rejected){throw 'Planner accepted a tracked-but-missing E235 source.'}
# Commit the removal *only in the disposable repository* to distinguish missing
# on disk from a truly incomplete revision. The original source repo is untouched.
Get-Git $mini @('add','-u','--',$missing)|Out-Null
Get-Git $mini @('commit','--no-verify','-qm','Synthetic missing E235 asset')|Out-Null
$bad=Get-Git $mini @('rev-parse','HEAD')
[IO.File]::Move($held,$miniMissing)
$rejected=$false
try{Get-AssetPlan $mini $bad|Out-Null}
catch{$rejected=$_.Exception.Message.Contains($missing,[StringComparison]::Ordinal)}
if(!$rejected){throw 'Planner accepted an available but untracked E235 source.'}

# Independently compare actual archived source bytes, not just self-consistent
# manifest hashes. Refuse non-fixture input; there is no executable launch.
$archive=[IO.Compression.ZipFile]::OpenRead($inputZip)
try{
    $mf=@($archive.Entries|Where-Object {$_.FullName -ceq 'manifest.json'})
    if($mf.Count -ne 1){throw 'Expected one fixture manifest.'}
    $r=[IO.StreamReader]::new($mf[0].Open(),[Text.Encoding]::UTF8)
    try{$manifest=$r.ReadToEnd()|ConvertFrom-Json -AsHashtable}finally{$r.Dispose()}
    if($manifest.commit -cne 'synthetic-verifier-test'){throw 'Input must be the synthetic Test-PackageRules fixture, not a Release.'}
    $payload=@($archive.Entries|Where-Object {!$_.FullName.EndsWith('/')})
    $zipNames=@($payload|ForEach-Object {$_.FullName.Replace('\','/')})
    Assert-ExactNames $expected @($zipNames|Where-Object {$_ -match '^assets/studio/'}) 'Archive Studio payload'
    Assert-ExactNames $expected @($manifest.files.path|Where-Object {$_ -match '^assets/studio/'}) 'Archive manifest Studio payload'
    foreach($p in $allRuntime){
        $e=@($payload|Where-Object {$_.FullName.Replace('\','/') -ceq $p})
        if($e.Count -ne 1){throw "Missing/duplicate archive entry: $p"}
        $s=$e[0].Open();try{$sha=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($s)).ToLowerInvariant()}finally{$s.Dispose()}
        if($sha -cne $sourceHashes[$p]){throw "Not byte-identical to source: $p"}
    }
}finally{$archive.Dispose()}

# Exercise the exact smoke recipe without starting the native process. The
# sibling fake official save is only a sentinel for the launcher's setup.
$fakeOfficial=Join-Path $proof 'Synthetic official sibling'
[IO.Directory]::CreateDirectory((Join-Path $fakeOfficial 'Eisplanet'))|Out-Null
$fakeSave=Join-Path $fakeOfficial 'Eisplanet/spielstand.eis'
Write-Utf8 $fakeSave 'EISPLAN1-synthetic-sentinel-not-a-real-save'
$fakeHash=Get-Sha $fakeSave
$reviewProof=Join-Path $proof 'Marked review fixture'
& {
    . (Join-Path $PSScriptRoot 'Smoke-Playtest.ps1') -LibraryOnly
    $paths=New-SmokeTestRoot $reviewProof
    [IO.Compression.ZipFile]::ExtractToDirectory($inputZip,$paths.extract)
    & (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $paths.extract
    $launcher=Join-Path $paths.extract 'Play-Eisplanet.cmd'
    if((Get-Sha $launcher) -cne (Get-Sha (Join-Path $PSScriptRoot 'Play-Eisplanet.cmd'))){throw 'Packaged normal launcher changed.'}
    $cmdText=Get-Content -LiteralPath $launcher -Raw -Encoding utf8
    if($cmdText -match 'EISPLANET_TEST_WORLD|EISPLANET_REVIEW_|--demo|set\s+"?(LOCALAPPDATA|APPDATA|XDG_DATA_HOME)='){
        throw 'Normal launcher must not opt in to a test fixture or override the user data directory.'
    }
    $psi=[Diagnostics.ProcessStartInfo]::new()
    $psi.Environment['LOCALAPPDATA']=$fakeOfficial
    $psi.Environment['APPDATA']=$fakeOfficial
    $psi.Environment['XDG_DATA_HOME']=$fakeOfficial
    Set-SmokeLaunchRecipe $psi $paths (Get-SmokeReviewSize 1.5)|Out-Null
    if($psi.Environment['EISPLANET_TEST_WORLD'] -cne $paths.root){throw 'Smoke launcher failed to opt in to the marked test root.'}
    foreach($key in 'LOCALAPPDATA','APPDATA','XDG_DATA_HOME'){
        if($psi.Environment[$key] -cne $paths.profile){throw "Smoke recipe could escape to the fake official profile: $key"}
    }
    if($psi.Environment['E171_PROOF_LAUNCHER'] -cne $launcher){throw 'Smoke recipe uses a different game bundle.'}
    $prefix=[IO.Path]::TrimEndingDirectorySeparator($paths.root)+[IO.Path]::DirectorySeparatorChar
    foreach($p in @($paths.extract,$paths.profile,$paths.cwd)){
        if(!$p.StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)){throw 'Smoke descendants are not contained.'}
    }
    if($paths.extract -eq $paths.profile -or $paths.extract -eq $paths.cwd -or $paths.profile -eq $paths.cwd){throw 'Smoke layout aliases package, CWD and profile.'}
    # Literal marker contract agrees with core parser (UTF-8 without BOM).
    $raw=[Text.UTF8Encoding]::new($false,$true).GetString([IO.File]::ReadAllBytes((Join-Path $paths.root '.eisplanet-test-world')))
    if($raw -cnotmatch '\AEISPLANET_TEST_WORLD_V1\nkind=review\nid=[0-9a-f]{32}\n\z'){
        throw 'Marker does not match the strict Rust bootstrap format.'
    }
    if(!(Test-Path -LiteralPath (Join-Path $paths.profile 'E155-ISOLATED-REVIEW') -PathType Leaf)){throw 'Legacy E155 specialization omitted.'}
    if(@(Get-ChildItem -LiteralPath $paths.profile -Force).Count -ne 1){throw 'Smoke starts with unexpected test profile content.'}
    # The standalone smoke test exhaustively exercises environment clearing and
    # PNG IHDR checks; we intentionally do not duplicate them here.
}
if((Get-Sha $fakeSave) -cne $fakeHash){throw 'Launch recipe mutated an outside sentinel.'}
if((Get-Sha $inputZip) -cne $initialZipSha){throw 'Original fixture archive changed.'}
$summary=[ordered]@{
    source_commit=$commit;contract_lf_sha256=$contractDigest;runtime_count=$expected.Count;plan_count=$plan.Files.Count;exact_runtime_contract=$true
    candidate_snapshot_only=[bool]$SourceRepository;cozy_candidate=$cozyCandidate;cozy_count=$cozy.Count;cozy_bytes=$cozyBytes;cozy_families=$cozyFamilies
    excluded_cozy_count=$excludedCozy.Count;excluded_heater_raster_count=$excludedHeater.Count
    required_e235_present=$true;no_unapproved_studio=$true;source_git_and_byte_hashes=$sourceHashes
    ambience_output_manifest_hashes=$audio.layers.Count;ambience_project_source_hashes=$audio.project_sources.Count
    tiny_source_positive=$true;tracked_worktree_missing_e235_rejected=$true;committed_missing_e235_rejected_even_if_untracked_on_disk=$true
    rejected_unapproved_tracked_candidates=$unapproved.Count;fixture_archive_matches_all_runtime_source_files=$true;runtime_source_files_compared=$allRuntime.Count
    package_verifier_positive=$true;normal_launcher_no_test_optin=$true;smoke_marker_and_recipe_compatible=$true
    fake_official_sentinel_unchanged_during_setup=$true;fixture_archive_unchanged=$true
    native_game_launched=$false;cargo_run=$false;real_save_isolation_demonstrated_by_this_test=$false
}
Write-Utf8 (Join-Path $proof 'runtime-contract-summary.json') ($summary|ConvertTo-Json -Depth 7)
Write-Host 'PASS: E234 independent Git/plan/archive bytes, missing E235 source, excluded proposals, packaged verifier and marked smoke recipe (no native launch).'
