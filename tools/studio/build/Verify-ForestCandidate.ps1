#requires -Version 7.0
# Offline integrity/read-only check of the actual local candidate package.
# A manifest is not a trusted signature or native/redistribution approval.
[CmdletBinding()]param([string]$Directory=$PSScriptRoot)
$ErrorActionPreference='Stop';Set-StrictMode -Version Latest
$root=[IO.Path]::GetFullPath($Directory)
$prefix=[IO.Path]::TrimEndingDirectorySeparator($root)+[IO.Path]::DirectorySeparatorChar
function No-Reparse([string]$Path) {
    $p=[IO.Path]::GetFullPath($Path)
    while($p){if(Test-Path -LiteralPath $p){if((Get-Item -LiteralPath $p -Force).Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Candidate reparse path refused: $p"}}
        $p=[IO.Path]::GetDirectoryName($p)}
}
function Read-Json([string]$Relative,[long]$Limit) {
    $path=Join-Path $root $Relative;No-Reparse $path
    $item=Get-Item -LiteralPath $path
    if($item.PSIsContainer -or $item.Length -lt 1 -or $item.Length -gt $Limit){throw "Invalid candidate JSON: $Relative"}
    [IO.File]::ReadAllText($path,[Text.Encoding]::UTF8)|ConvertFrom-Json -AsHashtable
}
function Sha([string]$Path){(Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()}
function Safe-Relative([string]$Relative){
    if(!$Relative -or [IO.Path]::IsPathRooted($Relative) -or $Relative -match '^[\/]|\/$|//|[\\:\x00-\x1f<>|?*]|[. ](/|$)'){
        throw "Unsafe candidate relative path: $Relative"
    }
    $full=[IO.Path]::GetFullPath([IO.Path]::Combine($root,$Relative))
    if(!$full.StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)){throw "Candidate path escaped: $Relative"}
    $full
}
# Read only the canonical [waldflotte] boolean. Reject duplicates or alternate
# spellings rather than treating an unrecognised opt-in as an archived profile.
# The complete TOML is also parsed and validated by the actual Rust owner.
function Read-RobotPower([string]$Source) {
    $inside=$false;$tables=0;$keys=0;$active=$false
    foreach($line in ($Source -split '\r?\n')){
        if($line -cmatch '^\s*#'){continue}
        if($line -cmatch '^\s*\['){
            $inside=$line -cmatch '^\s*\[waldflotte\]\s*(?:#.*)?$'
            if($inside){$tables++}
            continue
        }
        if($line -cmatch '^\s*(?:waldflotte\.)?["'']?energy_free_players["'']?\s*='){
            $keys++
            if(!$inside -or $keys -ne 1 -or $line -cnotmatch '^\s*energy_free_players\s*=\s*(true|false)\s*(?:#.*)?$'){
                throw 'Malformed/duplicate canonical E288 fleet capability.'
            }
            $active=$line -cmatch '^\s*energy_free_players\s*=\s*true\s*(?:#.*)?$'
        }
    }
    if($tables -ne 1){throw 'Expected one canonical waldflotte table.'}
    return $active
}
# This is a package presence guard, not a second gameplay settings parser.
# Actual ranges, geometry and the complete TOML are validated by PlanetSizeProfiles.
function Assert-SelectedSizeTable([string]$Source) {
    $expected=@('radius_m','face_resolution','graph_face_side','village_count','additional_links','vegetation_subdivisions')
    $groups=[Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    $table=''
    foreach($line in ($Source -split '\r?\n')){
        if($line -cmatch '^\s*(?:#.*)?$'){continue}
        if($line -cmatch '^\s*\['){
            $table=''
            if($line -cmatch '^\s*\[(waldplanet_sizes(?:\.(?:small|medium|large))?)\]\s*(?:#.*)?$'){
                $table=$Matches[1]
                if($groups.ContainsKey($table)){throw 'Duplicate E289 selected planet-size table.'}
                $groups.Add($table,[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal))
            }elseif($line -cmatch 'waldplanet_sizes'){throw 'Malformed E289 selected planet-size table.'}
            continue
        }
        if(!$table){continue}
        if($line -cnotmatch '^\s*([a-z_]+)\s*=\s*([0-9]+(?:\.[0-9]+)?)\s*(?:#.*)?$'){throw 'Malformed E289 selected planet-size entry.'}
        $key=$Matches[1];$value=$Matches[2]
        if($table -ceq 'waldplanet_sizes'){
            if($key -cne 'version' -or $value -cne '1'){throw 'Unsupported E289 planet-size source version.'}
        }elseif($key -cnotin $expected){throw 'Unknown E289 size term.'}
        if(!$groups[$table].Add($key)){throw 'Duplicate E289 size term.'}
    }
    if($groups.Count -ne 4 -or !$groups.ContainsKey('waldplanet_sizes') -or !$groups['waldplanet_sizes'].Contains('version')){
        throw 'V19 requires the exact E289 selected size source table.'
    }
    foreach($key in @('small','medium','large')){
        $name='waldplanet_sizes.'+$key
        if(!$groups.ContainsKey($name) -or $groups[$name].Count -ne $expected.Count){throw 'Incomplete E289 selected size terms.'}
    }
}
No-Reparse $root
$m=Read-Json 'manifest.json' (64MB)
$commit=[string]$m.commit;$candidateKind=[string]$m.candidate_profile;$id=[string]$m.package_id
if($m.schema -cne 'eisplanet.forest-candidate/v1' -or $m.world_family -cne 'ForestSurfaceV1' -or $m.project -cne 'Eisplanet' -or
   $m.locked -ne $true -or $m.source_clean_verified -ne $true -or $m.target -cne 'x86_64-pc-windows-msvc' -or
   $m.profile -cne 'release' -or $m.cargo_target_kind -cne 'example' -or $m.cargo_target -cne 'forest_planet_global_play' -or
   $commit -cnotmatch '^(?:[a-f0-9]{40}|[a-f0-9]{64})$' -or $candidateKind -cnotin @('NormalStationHd','CompactStationHd','CombinedStationHd','CompactCombinedStationHd','CompactExtendedNetwork','CompactExtendedIndustryV15','CompactExtendedHdNetworkV16','CompactExtendedHdCombinedV17','CompactExtendedHdCombinedGeneratorV19','CompactExtendedHdCombinedLocalSplit','CombinedStationJetpackHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd') -or
   $id -cnotmatch '^ForestCandidate-[a-f0-9]{12}-(NormalStationHd|CompactStationHd|CombinedStationHd|CompactCombinedStationHd|CompactExtendedNetwork|CompactExtendedIndustryV15|CompactExtendedHdNetworkV16|CompactExtendedHdCombinedV17|CompactExtendedHdCombinedGeneratorV19|CompactExtendedHdCombinedLocalSplit|CombinedStationJetpackHd|CompactCombinedStationJetpackHd|CompactCombinedStationJetpackTracksHd|CompactCombinedStationJetpackTracksGeneratorHd)-[a-f0-9]{12}$' -or
   !$id.StartsWith(('ForestCandidate-'+$commit.Substring(0,12)+'-'+$candidateKind+'-'),[StringComparison]::Ordinal) -or
   $m.source_lock_sha256 -cnotmatch '^[a-f0-9]{64}$' -or $m.release_approved -ne $false -or
   $m.native_gameplay_proof -ne $false -or $m.visual_audio_performance_proof -ne $false -or
   @($m.files).Count -lt 1 -or @($m.files).Count -gt 100000){throw 'Unexpected local candidate identity/provenance state.'}
$seen=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
$all=[Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
foreach($row in $m.files){
    if($row.path -isnot [string] -or !$seen.Add($row.path) -or $row.path -ieq 'manifest.json' -or
       $row.sha256 -cnotmatch '^[a-f0-9]{64}$' -or ($row.bytes -isnot [int] -and $row.bytes -isnot [long]) -or [long]$row.bytes -lt 0){throw 'Invalid/duplicate candidate manifest row.'}
    $path=Safe-Relative $row.path;No-Reparse $path
    $item=Get-Item -LiteralPath $path -Force
    if($item.PSIsContainer -or $item.Length -ne [long]$row.bytes -or (Sha $path) -cne $row.sha256){throw "Candidate payload size/type/hash differs: $($row.path)"}
    $all.Add($row.path,$row)
}
foreach($f in (Get-ChildItem -LiteralPath $root -Force -Recurse)){
    if($f.Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Candidate reparse indirection: $($f.FullName)"}
    if(!$f.PSIsContainer){$relative=[IO.Path]::GetRelativePath($root,$f.FullName).Replace('\','/')
        if($relative -cne 'manifest.json' -and !$all.ContainsKey($relative)){throw "Unlisted candidate file: $relative"}}
}
$expected=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
function Require-File([string]$Path){
    if(!$all.ContainsKey($Path)){throw "Required local candidate file absent: $Path"}
    [void]$expected.Add($Path)
}
foreach($p in @('eisplanet.exe','candidate-profile.json','Start-ForestCandidate.ps1','Start-ForestCandidate.cmd','Verify-ForestCandidate.ps1','START-HERE.txt',
    'asset-contract-report.json','runtime-assets/forest/asset-manifest.json','LICENSES/INDEX.json','LICENSES/README.txt','LICENSES/FOREST-ASSET-SOURCES.txt')){Require-File $p;if($all[$p].bytes -lt 1){throw "Empty required local candidate file: $p"}}
if($all['eisplanet.exe'].sha256 -cne $m.executable_sha256 -or $all['runtime-assets/forest/asset-manifest.json'].sha256 -cne $m.asset_manifest_sha256){
    throw 'Compiler executable / actual runtime manifest digest witness differs.'
}
$d=Read-Json 'candidate-profile.json' 65536
$compact=$candidateKind -cin @('CompactStationHd','CompactCombinedStationHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')
$jetpack=$candidateKind -cin @('CombinedStationJetpackHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')
$combined=$candidateKind -cin @('CombinedStationHd','CompactCombinedStationHd','CombinedStationJetpackHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')
$generator=$candidateKind -ceq 'CompactCombinedStationJetpackTracksGeneratorHd'
$tracks=$generator -or $candidateKind -ceq 'CompactCombinedStationJetpackTracksHd'
$v15=$candidateKind -ceq 'CompactExtendedIndustryV15'
$v16=$candidateKind -ceq 'CompactExtendedHdNetworkV16'
$localSplit=$candidateKind -ceq 'CompactExtendedHdCombinedLocalSplit'
$v19=$localSplit -or $candidateKind -ceq 'CompactExtendedHdCombinedGeneratorV19'
$v17=$v19 -or $candidateKind -ceq 'CompactExtendedHdCombinedV17'
$generatorAssets=$generator -or $v19
$network=$v15 -or $v16 -or $v17 -or $candidateKind -ceq 'CompactExtendedNetwork'
$ownerTrees=!$network -or $v16 -or $v17
$tracksAssets=$tracks -or $v17
$jetpackAssets=$jetpack -or $v17
Require-File 'runtime-assets/balancing.toml'
$balancePath=Safe-Relative 'runtime-assets/balancing.toml'
if($all['runtime-assets/balancing.toml'].bytes -lt 1 -or $all['runtime-assets/balancing.toml'].bytes -gt 2MB){throw 'Invalid sealed fleet configuration file.'}
$balanceText=[IO.File]::ReadAllText($balancePath,[Text.Encoding]::UTF8)
$robotPower=Read-RobotPower $balanceText
if($v19){
    if(!$robotPower){throw 'V19 requires the actual E288 robot-only power source.'}
    Assert-SelectedSizeTable $balanceText
}
$robotPowerSlotKey=if($localSplit){'FOREST_BOOK_COMPACT_LOCAL_SPLIT_SLOT'}elseif($v19){'FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT'}elseif($v17){'FOREST_BOOK_COMPACT_ROBOT_POWER_V17_HOST_SLOT'}else{'FOREST_BOOK_COMPACT_ROBOT_POWER_SOLO_SLOT'}
if($robotPower){
    if((!$generator -and !$v17) -or !$d.ContainsKey('robot_only_power') -or !$m.ContainsKey('robot_only_power')){
        throw 'E288 fleet configuration needs its matching sealed Generator Solo or combined HD V17/V19 capability.'
    }
    foreach($row in @($d.robot_only_power,$m.robot_only_power)){
        if($null -eq $row -or $row -isnot [System.Collections.IDictionary]){throw 'Missing sealed E288 role selection.'}
        $keys=@($row.Keys)
        if($keys.Count -ne 2 -or @($keys|Where-Object {$_ -cnotin @('energy_free_players','slot_key')}).Count -or
           $row.energy_free_players -isnot [bool] -or !$row.energy_free_players -or $row.slot_key -cne $robotPowerSlotKey){
            throw 'E288 sealed fleet rule/private role slot differs.'
        }
    }
}elseif($d.ContainsKey('robot_only_power') -or $m.ContainsKey('robot_only_power')){throw 'Archived charged profile cannot claim E288 role selection.'}
$v17SlotKey=if($robotPower){$robotPowerSlotKey}else{'FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT'}
$hostExtension=if($localSplit){'forest-globe-compact-extended-host-hd-combined-local-split-checkpoint'}elseif($v19){'forest-globe-compact-extended-host-hd-combined-generator-v19-checkpoint'}elseif($v17){'forest-globe-compact-extended-host-hd-combined-v17-checkpoint'}elseif($v16){'forest-globe-compact-extended-host-hd-v16-checkpoint'}elseif($v15){'forest-globe-compact-extended-host-v15-checkpoint'}else{'forest-globe-compact-extended-host-checkpoint'}
$extension=if($v15 -or $v16 -or $v17){$hostExtension}elseif($compact -or $network){'forest-globe-compact-extended-checkpoint'}else{'forest-globe-checkpoint'}
if($d.schema -cne 'eisplanet.forest-candidate-profile/v1' -or $d.source_commit -cne $commit -or $d.package_id -cne $id -or
   $d.profile -cne $candidateKind -or $d.checkpoint_extension -cne $extension -or $d.entrypoint -cne 'eisplanet.exe' -or
   $d.asset_root -cne 'runtime-assets' -or $d.solo_only -ne (!$network) -or $d.release_approved -ne $false){throw 'Explicit candidate launcher descriptor differs.'}
if($network){
    $cap=$d.network;$manifestCap=$m.network
    if($null -eq $cap -or $null -eq $manifestCap -or $d.solo_only -isnot [bool] -or
        $cap.host_checkpoint_extension -cne $hostExtension -or
        $cap.guest_equipment -cnotin @('None','V9','V10') -or $cap.industry -ne ($v15 -or $v17)){throw 'Invalid Compact Extended candidate capability descriptor.'}
    foreach($key in @('host_breath_v11','host_tools_v13','host_fleet_v6','industry')){
        if($cap[$key] -isnot [bool] -or $manifestCap[$key] -isnot [bool] -or $cap[$key] -ne $manifestCap[$key]){throw 'Candidate network capabilities differ.'}
    }
    if($manifestCap.host_checkpoint_extension -cne $cap.host_checkpoint_extension -or $manifestCap.guest_equipment -cne $cap.guest_equipment){
        throw 'Candidate network role/offer descriptor differs.'}
    $expectedCaps=@('host_checkpoint_extension','guest_equipment','host_breath_v11','host_tools_v13','host_fleet_v6','industry')
    if($v15){$expectedCaps+='industry_topology_v15'}
    if($v16){$expectedCaps+='hd_network_v16'}
    if($v17){$expectedCaps+=@('hd_combined_v17','host_slot_key','station','storage_power','jetpack_source','robot_track_recipe','topology_scope')}
    if($v19){$expectedCaps+='hd_generator_v19'}
    if($localSplit){$expectedCaps+='local_split'}
    $capRemote=$cap.ContainsKey('hd_remote_movement_supported')
    $manifestRemote=$manifestCap.ContainsKey('hd_remote_movement_supported')
    if($capRemote -or $manifestRemote){
        if(!$v16 -or !$capRemote -or !$manifestRemote -or $cap.hd_remote_movement_supported -isnot [bool] -or !$cap.hd_remote_movement_supported -or
            $manifestCap.hd_remote_movement_supported -isnot [bool] -or !$manifestCap.hd_remote_movement_supported){
            throw 'Independent HD movement support requires the exact matching sealed V16 capability.'}
        $expectedCaps+='hd_remote_movement_supported'
    }
    # Missing on an earlier otherwise exact V16 descriptor means near-only,
    # never evidence of independent support or an alternate world identity.
    foreach($row in @($cap,$manifestCap)){
        $actualCaps=@($row.Keys)
        if($actualCaps.Count -ne $expectedCaps.Count -or @($actualCaps|Where-Object {$_ -cnotin $expectedCaps}).Count){
            throw 'Unknown or missing sealed network capability key.'
        }
    }
    $capV15=$cap.ContainsKey('industry_topology_v15');$manifestV15=$manifestCap.ContainsKey('industry_topology_v15')
    if($v15){
        if(!$capV15 -or !$manifestV15 -or $cap.industry_topology_v15 -isnot [bool] -or !$cap.industry_topology_v15 -or
            $manifestCap.industry_topology_v15 -isnot [bool] -or !$manifestCap.industry_topology_v15){
            throw 'Mandatory V15 physical topology descriptor missing or different.'
        }
    }elseif($capV15 -or $manifestV15){throw 'V15 capability requires its exact selected network profile.'}
    if($v16 -and ($cap.hd_network_v16 -isnot [bool] -or !$cap.hd_network_v16 -or
        $manifestCap.hd_network_v16 -isnot [bool] -or !$manifestCap.hd_network_v16 -or
        $cap.guest_equipment -cne 'V10' -or $cap.host_fleet_v6 -or $cap.industry)){
        throw 'HD V16 requires same-bank on-foot configured V10 and no Fleet or Industry.'
    }
    if($v17){
        foreach($row in @($cap,$manifestCap)){
            foreach($key in @('hd_combined_v17','station','storage_power','jetpack_source')){
                if($row[$key] -isnot [bool] -or !$row[$key]){throw 'V17 exact immutable combined capability missing.'}
            }
            if($localSplit -and ($row.local_split -isnot [bool] -or !$row.local_split)){throw 'Exact local-only split capability missing.'}
                if($v19 -and ($row.hd_generator_v19 -isnot [bool] -or !$row.hd_generator_v19)){
                throw 'V19 exact generator network capability missing.'
            }
            $topology=if($v19){'mandatory-original-static-generator-two-link'}else{'mandatory-original-static'}
            if($row.host_slot_key -cne $v17SlotKey -or
                $row.robot_track_recipe -cne 'forest-original-tracked-robot-support-v1' -or
                $row.topology_scope -cne $topology -or $row.guest_equipment -cne 'V10' -or
                !$row.industry -or !$row.host_fleet_v6){throw 'V17 exact Host role/original source capability differs.'}
        }
    }
}elseif($d.ContainsKey('network') -or $m.ContainsKey('network')){throw 'Network descriptor requires its exact selected network profile.'}
if($jetpack){
    $slotKey=if($robotPower){$robotPowerSlotKey}elseif($generator){'FOREST_BOOK_COMPACT_JETPACK_TRACKS_GENERATOR_SOLO_SLOT'}elseif($tracks){'FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT'}elseif($compact){'FOREST_BOOK_COMPACT_JETPACK_SOLO_SLOT'}else{'FOREST_BOOK_JETPACK_SOLO_SLOT'}
    if(!$d.ContainsKey('jetpack') -or !$m.ContainsKey('jetpack') -or $null -eq $d.jetpack -or $null -eq $m.jetpack){throw 'Missing exact selected V7 Jetpack descriptor.'}
    foreach($v in @($d.jetpack,$m.jetpack)){
        if(($v.schema -isnot [int] -and $v.schema -isnot [long]) -or $v.schema -ne 7 -or $v.local_only -isnot [bool] -or !$v.local_only -or
            $v.slot_key -cne $slotKey){throw 'Explicit V7 Jetpack schema/private local slot differs.'}}
}elseif($d.ContainsKey('jetpack') -or $m.ContainsKey('jetpack')){throw 'V7 Jetpack descriptor requires its exact selected profile.'}
if($tracks){
    if(!$d.ContainsKey('robot_tracks') -or !$m.ContainsKey('robot_tracks') -or $null -eq $d.robot_tracks -or $null -eq $m.robot_tracks){throw 'Explicit original robot track capability missing.'}
    foreach($v in @($d.robot_tracks,$m.robot_tracks)){
        $keys=@($v.Keys)
        if($keys.Count -ne 3 -or @($keys|Where-Object {$_ -cnotin @('recipe','local_only','slot_key')}).Count -or
            $v.recipe -cne 'forest-original-tracked-robot-support-v1' -or $v.local_only -isnot [bool] -or !$v.local_only -or
            $v.slot_key -cne $slotKey){throw 'Selected original robot track recipe/private Solo slot differs.'}
    }
}elseif($d.ContainsKey('robot_tracks') -or $m.ContainsKey('robot_tracks')){throw 'Original robot track capability requires its exact selected profile.'}
if($generatorAssets){
    $generatorSlot=if($v19){$robotPowerSlotKey}else{$slotKey}
    if(!$d.ContainsKey('gas_generator') -or !$m.ContainsKey('gas_generator') -or $null -eq $d.gas_generator -or $null -eq $m.gas_generator){throw 'Explicit original generator capability missing.'}
    foreach($v in @($d.gas_generator,$m.gas_generator)){
        $keys=@($v.Keys)
        if($keys.Count -ne 3 -or @($keys|Where-Object {$_ -cnotin @('recipe','local_only','slot_key')}).Count -or
            $v.recipe -cne 'forest-stationary-gas-electric-v1' -or $v.local_only -isnot [bool] -or $v.local_only -ne (!$v19) -or
            $v.slot_key -cne $generatorSlot){throw 'Selected original generator recipe/private role slot differs.'}
    }
}elseif($d.ContainsKey('gas_generator') -or $m.ContainsKey('gas_generator')){throw 'Original generator capability requires its exact selected profile.'}
$a=Read-Json 'runtime-assets/forest/asset-manifest.json' (16MB)
$r=Read-Json 'asset-contract-report.json' (16MB)
$c=$r.explicit_release_asset_contract
$contract=if($generatorAssets){'normal-station-hd-tracks-gas-generator'}elseif($tracksAssets){'normal-station-hd-tracks'}elseif($v16){'hd-network-v16'}elseif($network){'fieldbook'}else{'normal-station-hd'}
$pinCount=if($v16){1}elseif($network -and !$v17){0}else{20}
if(!$ownerTrees){
    # No HD alias or marker can accompany this actual historical-tree
    # collision profile. The existing independent fieldbook source verifier
    # already checked exact ordinary Git/URI closure without owner-trees.
    if($a.ContainsKey('nature_profile') -or $a.ContainsKey('tree_source_commit') -or $r.owner_trees_candidate -ne $false -or
        $c.inventory.pinned_aliases_previously_verified -ne 0){throw 'Compact Extended must use non-HD original nature.'}
}else{if($a.nature_profile -cne 'owner-hd-candidate'){throw 'Selected original HD candidate requires exact HD nature selection.'}}
if(($v16 -or $tracksAssets) -and ($a.tree_source_commit -cne '0f0f728d541ad001b0a14cc68d0cc58eb628e73f' -or $r.owner_trees_candidate -ne $true -or
    $c.inventory.pinned_aliases_previously_verified -ne 54)){throw 'Selected explicit HD profile requires the exact original pinned tree bank.'}
if($a.source_commit -cne $commit -or $a.fieldbook_profile -cne 'forest-fieldbook-v1' -or
   $a.weather_profile -cne 'forest-weather-v1' -or $r.status -cne 'assets_verified_only' -or $r.verified.source_commit -cne $commit -or
   $r.manifest_sha256 -cne $m.asset_manifest_sha256 -or $r.release_approved -ne $false -or $r.native_gameplay_proof -ne $false -or
   $c.schema -cne 'forest-release-asset-contract/1' -or $c.selected_contract -cne $contract -or !$c.exact_asset_inventory_verified -or
   !$c.ordinary_glb_uri_closure_verified -or $c.inventory.source_commit -cne $commit -or $c.inventory.exact_payload_count -ne $a.files.Count -or
   @($c.immutable_original_station_fleet_pins).Count -ne $pinCount -or $c.release_approved -ne $false -or !$c.notices.packaged_asset_notices_verified){
    throw 'Missing exact selected staged asset/notice source verification report.'
}
$balanceSource=$a.files['assets/balancing.toml']
if(!$balanceSource -or $balanceSource.path -cne 'balancing.toml' -or
   $balanceSource.sha256 -cne $all['runtime-assets/balancing.toml'].sha256 -or
   $balanceSource.bytes -ne $all['runtime-assets/balancing.toml'].bytes){
    throw 'Actual fleet configuration differs from sealed source inventory.'
}
$runtime=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
foreach($entry in $a.files.GetEnumerator()){
    $file=$entry.Value;$relative='runtime-assets/'+[string]$file.path
    if(!$ownerTrees -and ([string]$file.path).StartsWith('forest/texturen/',[StringComparison]::OrdinalIgnoreCase)){
        throw 'HD tree texture alias forbidden in non-HD Compact Extended.'}
    if(!$runtime.Add($relative)){throw 'Duplicate actual runtime source destination.'}
    Require-File $relative
    if($all[$relative].sha256 -cne $file.sha256 -or $all[$relative].bytes -ne $file.bytes){throw "Runtime source-to-package row mismatch: $relative"}
}
# All explicit Fieldbook profiles use the eight exact approved original
# cabin loops. The original source verifier already checked the copied bytes;
# independently require the concrete immutable destinations and source rows.
$cabinPins=@{
    'audio/engines/air/cessna_idle_cabin.wav'='28e2e4e81ce43e084a8719e2cc6461585e42d130'
    'audio/engines/air/cessna_load_cabin.wav'='59453357a0e41c8e0bfbaff05a8b100a95654dcb'
    'audio/engines/air/hovercraft_idle_cabin.wav'='53476e85bf198f76063df668129766a1920bb6f9'
    'audio/engines/air/hovercraft_load_cabin.wav'='743119d0e5f6f3e594e48a8fefb6c7a71c3bf4bf'
    'audio/engines/road/g_klasse_idle_cabin.wav'='73363bbe87f08f630a42fdf76779dcab80f95088'
    'audio/engines/road/g_klasse_load_cabin.wav'='ddc2b20374fe3189b574c628979924597130f55f'
    'audio/engines/road/unimog_idle_cabin.wav'='500ced8e9071a798e239b8cebdbe13bab5cae355'
    'audio/engines/road/unimog_load_cabin.wav'='4ee0d429573f44827b7ff29e327684c746748216'
}
if($r.fleet_engine_cabin_cues -ne $cabinPins.Count -or @($r.fleet_engine_cabin_original_pins).Count -ne $cabinPins.Count){
    throw 'Original Firing Order cabin PCM source report differs.'}
foreach($path in $cabinPins.Keys){
    $source='assets/'+$path;$asset=$a.files[$source]
    $rows=@($r.fleet_engine_cabin_original_pins|Where-Object {$_.source_path -ceq $source})
    if(!$asset -or $asset.path -cne $path -or $asset.git_blob -cne $cabinPins[$path] -or $asset.bytes -ne 259244 -or $rows.Count -ne 1 -or
        $rows[0].runtime_path -cne $path -or $rows[0].git_blob -cne $cabinPins[$path] -or $rows[0].bytes -ne 259244){
        throw "Missing or altered exact original cabin runtime cue: $path"}
}
# Separate exact original supply loops, never fold them into the historic
# 19 industry model/trim/robot rows. Require real immutable runtime bytes.
foreach($pin in @(@{path='audio/world/charge.wav';blob='05fb0ba474eedabbe5a0ed4952e67a00f5c01551';bytes=144044},
                   @{path='audio/world/gas.wav';blob='cc6cdb2f9a7acda5a0ce37cdac5a329cc3c8368c';bytes=115244})){
    $source='assets/'+$pin.path;$relative='runtime-assets/'+$pin.path;$file=$a.files[$source]
    if(!$file -or $file.path -cne $pin.path -or $file.git_blob -cne $pin.blob -or $file.bytes -ne $pin.bytes){throw "Invalid original supply PCM: $source"}
    Require-File $relative
    if($all[$relative].sha256 -cne $file.sha256 -or $all[$relative].bytes -ne $pin.bytes){throw "Original supply PCM runtime differs: $relative"}
}
# The mixed profile uses the same verified fieldbook asset contract but its
# actual industry closure is not optional. Independently require the concrete
# runtime destinations and their immutable source rows, not just a count.
if($combined -or $network){
    $industryPaths=@(
        'models/supply/speicher.glb','models/supply/solarzelle.glb','models/supply/gasfeld.glb',
        'models/supply/gasanschluss.glb','models/supply/pipeline.glb','models/supply/pipe.glb',
        'models/supply/coupling.glb','models/supply/pipe_support.glb',
        'models/bots/kleiner_roboter.glb','models/bots/grosser_roboter.glb',
        'materials/trims/common/base_color.png','materials/trims/common/orm.png','materials/trims/common/normal.png',
        'materials/trims/tech/base_color.png','materials/trims/tech/orm.png','materials/trims/tech/normal.png',
        'materials/trims/tech/emissive.png','audio/world/robot_small.wav','audio/world/robot_large.wav')
    if($r.industry_original_payloads -ne $industryPaths.Count){throw 'Combined Station industry source report differs.'}
    foreach($path in $industryPaths){
        $source='assets/'+$path;$relative='runtime-assets/'+$path
        if(!$a.files.ContainsKey($source)){throw "Missing exact combined Station original: $source"}
        $file=$a.files[$source]
        if($file.path -cne $path -or $file.bytes -lt 1 -or $file.git_blob -cnotmatch '^(?:[a-f0-9]{40}|[a-f0-9]{64})$'){
            throw "Invalid combined Station original source row: $source"
        }
        Require-File $relative
        if($all[$relative].sha256 -cne $file.sha256 -or $all[$relative].bytes -ne $file.bytes){throw "Combined Station original runtime differs: $relative"}
    }
}
if($jetpackAssets){
    # Actual source/runtime pairs in the selected commit, not a visual or
    # playable proof and not an additional duplicate art archive.
    $packPaths=@('ui/catalog/jetpack.png','audio/world/jetpack_ignite.wav','audio/world/jetpack_thrust.wav','audio/world/jetpack_cool.wav',
        'forest/claude/infrastructure/equipment/jetpack_lod0.glb','forest/claude/infrastructure/equipment/jetpack_lod1.glb','forest/claude/infrastructure/equipment/jetpack_lod2.glb')
    if($r.jetpack_original_payloads -ne $packPaths.Count){throw 'Selected V7 original Jetpack source report differs.'}
    foreach($path in $packPaths){
        $source=if($path.StartsWith('forest/claude/')){'art/claude-cozy/'+$path.Substring('forest/claude/'.Length)}else{'assets/'+$path}
        $relative='runtime-assets/'+$path
        if(!$a.files.ContainsKey($source)){throw "Missing exact original V7 Jetpack source: $source"}
        $file=$a.files[$source]
        if($file.path -cne $path -or $file.bytes -lt 1 -or $file.git_blob -cnotmatch '^(?:[a-f0-9]{40}|[a-f0-9]{64})$'){throw "Invalid V7 Jetpack source row: $source"}
        Require-File $relative
        if($all[$relative].sha256 -cne $file.sha256 -or $all[$relative].bytes -ne $file.bytes){throw "Original V7 Jetpack runtime differs: $relative"}
    }
}
if($v17){
    foreach($pin in @(@{path='forest/claude/infrastructure/equipment/jetpack_lod0.glb';blob='4a8ff7f8e7066e921b25209c3c022befedbadeed';bytes=299648},
        @{path='forest/claude/infrastructure/equipment/jetpack_lod1.glb';blob='7c66579632a1d73793fc72e4c83d9e89e0fbe0cc';bytes=176172},
        @{path='forest/claude/infrastructure/equipment/jetpack_lod2.glb';blob='3eac614b7c305f68b224e50fdd6e89daeb03d52f';bytes=110240},
        @{path='ui/catalog/jetpack.png';blob='c9a09a2ad31a0c9ae1b9119b660f30b095592c51';bytes=18887},
        @{path='audio/world/jetpack_ignite.wav';blob='3d3cbd0387d836d4811d37f016660fb2542eae69';bytes=30764},
        @{path='audio/world/jetpack_thrust.wav';blob='3e33dc17281ded2d8042858568f608e93025dbd8';bytes=134444},
        @{path='audio/world/jetpack_cool.wav';blob='fb4f1ebc4cd0b9c3fed571b241766cd88a738056';bytes=16844})){
        $source=if($pin.path.StartsWith('forest/claude/')){'art/claude-cozy/'+$pin.path.Substring('forest/claude/'.Length)}else{'assets/'+$pin.path}
        $relative='runtime-assets/'+$pin.path;$file=$a.files[$source]
        if(!$file -or $file.path -cne $pin.path -or $file.git_blob -cne $pin.blob -or $file.bytes -ne $pin.bytes){
            throw "Selected V17 original Jetpack source pin differs: $source"
        }
        Require-File $relative
        if($all[$relative].sha256 -cne $file.sha256 -or $all[$relative].bytes -ne $pin.bytes){
            throw "Selected V17 original Jetpack runtime differs: $relative"
        }
    }
}
# Check the actual original pin inventory, independently require the exact
# model paths, and compare the stored source rows to their packaged bytes.
if($v16){
    $pin=@($c.immutable_original_station_fleet_pins)[0]
    $path='forest/claude/infrastructure/base/models/homebase_lod0.glb'
    $source='art/claude-cozy/infrastructure/base/models/homebase_lod0.glb'
    $file=$a.files[$source]
    if(!$file -or $pin.path -cne $path -or $pin.source_path -cne $source -or $file.path -cne $path -or
        $pin.git_blob -cnotmatch '^[a-f0-9]{40}$' -or $file.git_blob -cne $pin.git_blob -or
        $pin.bytes -lt 1 -or $file.bytes -ne $pin.bytes){throw 'Actual frozen original HD V16 Base pin differs.'}
    Require-File ('runtime-assets/'+$path)
}
if($v16 -or $tracksAssets){
    # The independent Git verifier validated exact source bytes and linked
    # textures. Offline, independently require every specific alias, not only
    # a count or marker, and forbid substituted old geometry at its key.
    $hdCommit='0f0f728d541ad001b0a14cc68d0cc58eb628e73f'
    $aliases=[Collections.Generic.Dictionary[string,string]]::new([StringComparer]::Ordinal)
    foreach($stem in @('conifers/creeping_mountain_pine','conifers/pine_a','conifers/pine_b','conifers/pine_sapling','conifers/pine_sparse',
        'trees/birch_a','trees/birch_b','trees/broadleaf_canopy','trees/dead_tree','trees/frost_willow_a','trees/frost_willow_b','trees/frost_willow_c','trees/mountain_birch')){
        foreach($lod in 0..2){
            $suffix="${stem}_lod$lod.glb";$key='art/claude-cozy/nature/'+$suffix
            $aliases.Add($key,'forest/nature/'+$suffix)
            if($a.files.ContainsKey('art/vegetation/'+$suffix)){throw 'Old tree geometry is forbidden for this selected HD profile.'}
        }
    }
    foreach($material in @('hirnholz','moos','rinde_birke','rinde_eiche','rinde_kiefer')){
        foreach($channel in @('basecolor','normal','orm')){
            $key="forest/texturen/${material}_${channel}.png";$aliases.Add($key,$key)
        }
    }
    foreach($key in $aliases.Keys){
        $runtimePath=$aliases[$key];$file=$a.files[$key]
        $src=if($key.StartsWith('forest/texturen/',[StringComparison]::Ordinal)){'art/claude-cozy/texturen/'+$key.Substring('forest/texturen/'.Length)}else{$key}
        if(!$file -or $file.path -cne $runtimePath -or $file.source_path -cne $src -or $file.source_commit -cne $hdCommit -or
            $file.git_blob -cnotmatch '^[a-f0-9]{40}$' -or $file.bytes -lt 1){throw "Original selected HD alias differs: $key"}
        Require-File ('runtime-assets/'+$runtimePath)
    }
    $actualPinned=@($a.files.GetEnumerator()|Where-Object {$_.Value.ContainsKey('source_commit')})
    if($actualPinned.Count -ne $aliases.Count -or @($actualPinned|Where-Object {!$aliases.ContainsKey($_.Key)}).Count){
        throw 'Unexpected additional selected original HD pinned alias.'
    }
}
if($network -and !$v17){
    foreach($stem in @('front/gelaendewagen','front/buschflugzeug','front/unimog','front/hovercraft','ufo/ufo')){
        foreach($lod in 0..2){
            $path="models/waldflotte/${stem}_lod$lod.glb";$source='assets/'+$path;$relative='runtime-assets/'+$path
            if(!$a.files.ContainsKey($source)){throw 'Missing exact original Compact Extended Fleet source.'}
            $file=$a.files[$source]
            if($file.path -cne $path -or $file.bytes -lt 1 -or $file.git_blob -cnotmatch '^(?:[a-f0-9]{40}|[a-f0-9]{64})$'){
                throw 'Invalid original Compact Extended Fleet source row.'}
            Require-File $relative
            if($all[$relative].sha256 -cne $file.sha256 -or $all[$relative].bytes -ne $file.bytes){throw 'Original Compact Extended Fleet runtime differs.'}
        }
    }
}else{
    $modelPaths=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach($p in @('forest/claude/infrastructure/base/models/homebase_lod0.glb',
        'forest/claude/infrastructure/workshop/workshop_left_lod0.glb','forest/claude/infrastructure/workshop/workshop_right_lod0.glb',
        'forest/claude/infrastructure/hangar/hangar_left.glb','forest/claude/infrastructure/hangar/hangar_right.glb')){[void]$modelPaths.Add($p)}
    foreach($stem in @('front/gelaendewagen','front/buschflugzeug','front/unimog','front/hovercraft','ufo/ufo')){
        foreach($lod in 0..2){[void]$modelPaths.Add("models/waldflotte/${stem}_lod$lod.glb")}
    }
    foreach($pin in $c.immutable_original_station_fleet_pins){
        if(!$modelPaths.Remove($pin.path) -or !$a.files.ContainsKey($pin.source_path)){throw 'Unexpected/missing actual original station/Fleet source pin.'}
        $file=$a.files[$pin.source_path]
        if($file.path -cne $pin.path -or $file.git_blob -cne $pin.git_blob -or $file.bytes -ne $pin.bytes){throw "Original model pin differs: $($pin.path)"}
    }
    if($modelPaths.Count){throw 'Original station/Fleet pin closure incomplete.'}
}
# Separate exact original tracked robot support source; historical V7 keeps
# its old inventory/report and cannot acquire this profile by renaming it.
if($tracksAssets){
    if(!$c.ContainsKey('immutable_original_robot_track_pins') -or @($c.immutable_original_robot_track_pins).Count -ne 2){
        throw 'Selected original tracked robot support source report incomplete.'}
    foreach($pin in @(@{path='models/bots/kleiner_roboter.glb';blob='2440b49d7d1b54fe91de3132a4932815370da08c';bytes=400220},
                       @{path='models/bots/grosser_roboter.glb';blob='92c2cc141dbf3ed9044ab0d28629a0344645f0f7';bytes=588820})){
        $source='assets/'+$pin.path;$relative='runtime-assets/'+$pin.path;$file=$a.files[$source]
        $rows=@($c.immutable_original_robot_track_pins|Where-Object {$_.path -ceq $pin.path})
        if(!$file -or $file.path -cne $pin.path -or $file.git_blob -cne $pin.blob -or $file.bytes -ne $pin.bytes -or
            $rows.Count -ne 1 -or $rows[0].source_path -cne $source -or $rows[0].git_blob -cne $pin.blob -or $rows[0].bytes -ne $pin.bytes){
            throw "Wrong actual original selected tracked robot model: $source"}
        Require-File $relative
        if($all[$relative].sha256 -cne $file.sha256 -or $all[$relative].bytes -ne $pin.bytes){throw "Original tracked robot runtime differs: $relative"}
    }
}elseif($c.ContainsKey('immutable_original_robot_track_pins')){throw 'Original robot track source report requires its exact selected profile.'}
# The explicit generator contract binds two runtime inputs and one editable
# source pin (provenance ONLY). Never inherit by filename or old Tracks ID.
if($generatorAssets){
    if($a.generator_profile -cne 'forest-stationary-gas-electric-v1' -or !$c.ContainsKey('immutable_original_generator_pins') -or
       @($c.immutable_original_generator_pins).Count -ne 3){throw 'Selected original generator source report missing.'}
    foreach($pin in @(@{source='assets/models/supply/gasgenerator.glb';origin='455837abcd774994a15808a9e39aec40dcbd86b2';blob='4d8b6525841088c7a97a086918f7ccc2dc4b0251';bytes=354184;sha='ef5b62d1c13d90c4ce001e5767ea97581f7961a598176823a42100c5432a0f98';runtime=$true},
                       @{source='assets/forest-gas-generator.toml';origin='769b7689d4661be2b1c1b5a39e8a35b022267da3';blob='316ff3a023bfbbf61d2a5cffebaca6fe404fcd14';bytes=505;sha='7b4a7b8ef4e0cd95b5117c236fa4edb176b81718226ab8ce5a3243ef3c0befff';runtime=$true},
                       @{source='art/claude-cozy/infrastructure/supply/gasgenerator.py';origin='455837abcd774994a15808a9e39aec40dcbd86b2';blob='abc05bbf7fadda68d1066b8445f7a556723a4cd9';bytes=8151;runtime=$false})){
        $rows=@($c.immutable_original_generator_pins|Where-Object {$_.source_path -ceq $pin.source})
        if($rows.Count -ne 1 -or $rows[0].approved_source_commit -cne $pin.origin -or $rows[0].git_blob -cne $pin.blob -or
            $rows[0].bytes -ne $pin.bytes -or $rows[0].runtime_payload -isnot [bool] -or $rows[0].runtime_payload -ne $pin.runtime){throw "Original generator provenance differs: $($pin.source)"}
        if($pin.runtime){
            $path=$pin.source.Substring(7);$relative='runtime-assets/'+$path;$file=$a.files[$pin.source]
            if(!$file -or $file.path -cne $path -or $file.git_blob -cne $pin.blob -or $file.bytes -ne $pin.bytes -or $file.sha256 -cne $pin.sha){throw "Original generator runtime source differs: $($pin.source)"}
            Require-File $relative
            if($all[$relative].sha256 -cne $pin.sha -or $all[$relative].bytes -ne $pin.bytes){throw "Original generator runtime bytes differ: $relative"}
        }elseif($a.files.ContainsKey($pin.source)){throw 'Editable generator recipe is not a runtime asset.'}
    }
}elseif($a.ContainsKey('generator_profile') -or $c.ContainsKey('immutable_original_generator_pins') -or
    $a.files.ContainsKey('assets/models/supply/gasgenerator.glb') -or $a.files.ContainsKey('assets/forest-gas-generator.toml') -or
    $a.files.ContainsKey('art/claude-cozy/infrastructure/supply/gasgenerator.py')){throw 'Generator source/asset report requires its exact selected profile.'}
# Exact original asset notice rows were re-derived against immutable Git by
# the builder. Offline verify their actual packaged file bytes and closure.
$noticeRows=@($c.notices.original_asset_notice_rows)
if($noticeRows.Count -lt 1 -or $noticeRows.Count -ne $c.notices.planned_original_asset_notice_files -or
   $c.notices.actual_dependency_license_closure_verified -ne $false -or $c.notices.commercial_license_approval -ne $false){throw 'Invalid original asset notice status.'}
$noticeNames=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
foreach($row in $noticeRows){
    if($row.source_commit -cnotmatch '^(?:[a-f0-9]{40}|[a-f0-9]{64})$' -or $row.git_blob -cnotmatch '^(?:[a-f0-9]{40}|[a-f0-9]{64})$' -or
       $row.notice_relative_path -cne ($row.source_commit+'/'+$row.source_path)){throw 'Invalid immutable asset notice source row.'}
    $relative='LICENSES/asset-sources/'+$row.notice_relative_path
    if(!$noticeNames.Add($relative)){throw 'Duplicate original asset notice destination.'}
    Require-File $relative
    if($all[$relative].sha256 -cne $row.sha256 -or $all[$relative].bytes -ne $row.bytes){throw "Packaged original asset notice bytes differ: $relative"}
}
if($jetpackAssets){
    foreach($notice in @('assets/ui/catalog/QUELLE.md','assets/models/jetpack/README.md','assets/audio/world/CREDITS.md','art/claude-cozy/infrastructure/README.md')){
        if(!$noticeNames.Contains('LICENSES/asset-sources/'+$commit+'/'+$notice)){throw "Missing original V7 Jetpack provenance: $notice"}}
}
if($generatorAssets){
    foreach($notice in @('455837abcd774994a15808a9e39aec40dcbd86b2/docs/abnahme/E268-gas-generator.md',
        '769b7689d4661be2b1c1b5a39e8a35b022267da3/docs/abnahme/E268-gas-generator-terms.md')){
        if(!$noticeNames.Contains('LICENSES/asset-sources/'+$notice)){throw "Missing original generator provenance: $notice"}}
}
# Reuse the E171 generated dependency index and verify every declared local
# original/fallback notice file. No claim of commercial license clearance.
$index=@(Read-Json 'LICENSES/INDEX.json' (16MB))
if(!$index.Count -or $index.Count -ne $m.dependency_notices){throw 'Locked dependency notice index count differs.'}
$deps=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
foreach($row in $index){
    if($row.name -cnotmatch '^[A-Za-z0-9_-]+$' -or $row.version -cnotmatch '^[A-Za-z0-9._+-]+$' -or !$row.source){throw 'Invalid dependency notice index row.'}
    $folder="LICENSES/$($row.name)-$($row.version)"
    if(!$deps.Add($folder)){throw 'Duplicate dependency notice folder.'}
    Require-File "$folder/NOTICE.json"
    $actualRow=Read-Json "$folder/NOTICE.json" (1MB)
    if(($actualRow|ConvertTo-Json -Depth 12 -Compress) -cne ($row|ConvertTo-Json -Depth 12 -Compress)){throw "Dependency NOTICE record differs from actual index: $folder"}
    $names=@($row.local_original_files)+@($row.standard_texts|ForEach-Object {$_.file})
    if(!$names.Count){throw "No local original/reference license notice: $folder"}
    $nonempty=$false
    foreach($name in $names){
        if($name -isnot [string] -or !$name -or $name -match '[\\/:\x00-\x1f<>|?*]|[. ]$'){throw "Invalid dependency notice filename: $folder"}
        Require-File "$folder/$name";if($all["$folder/$name"].bytes -gt 0){$nonempty=$true}
    }
    if(!$nonempty){throw "No nonempty original/reference license notice: $folder"}
    if($row.notice_excerpt){Require-File "$folder/UPSTREAM-NOTICE-EXCERPT.txt"}
}
if($expected.Count -ne $all.Count){$extra=@($all.Keys|Where-Object {!$expected.Contains($_)});throw "Unapproved extra file in local candidate inventory: $($extra|Select-Object -First 8)"}
Write-Host "OK: $($all.Count) exact local candidate files; actual asset/notice inventory and hashes match. NOT source authenticity, native proof or release approval."
