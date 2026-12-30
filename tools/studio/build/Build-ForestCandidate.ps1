#requires -Version 7.0
<# E271 explicit LOCAL candidate build. No old E171 default/LATEST, no upload,
   install, launch, save migration or claim of native acceptance. Run only on
   the designated build/QA machine and use its existing target cache. #>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][Alias('Profile')][ValidateSet('NormalStationHd','CompactStationHd','CombinedStationHd','CompactCombinedStationHd','CompactExtendedNetwork','CompactExtendedIndustryV15','CompactExtendedHdNetworkV16','CompactExtendedHdCombinedV17','CompactExtendedHdCombinedGeneratorV19','CompactExtendedHdCombinedLocalSplit','CombinedStationJetpackHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')][string]$CandidateProfile,
    [Parameter(Mandatory)][ValidatePattern('^(?:[a-f0-9]{40}|[a-f0-9]{64})$')][string]$SourceCommit,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][string]$TargetDirectory,
    [ValidateRange(1,8)][int]$Jobs=2,
    [switch]$AllowDependencyFetch,
    [switch]$Archive,
    [ValidateSet('None','V9','V10')][string]$GuestEquipment='V10',
    [switch]$NoHostBreathV11,
    [switch]$NoHostToolsV13,
    [switch]$NoHostFleet
)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
$PSNativeCommandUseErrorActionPreference=$false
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
if(!$IsWindows){throw 'E271 builds a native Windows x64 local candidate only.'}
# Match the exact ordinal profile identifiers used in the launcher and verifier.
if($CandidateProfile -cnotin @('NormalStationHd','CompactStationHd','CombinedStationHd','CompactCombinedStationHd','CompactExtendedNetwork','CompactExtendedIndustryV15','CompactExtendedHdNetworkV16','CompactExtendedHdCombinedV17','CompactExtendedHdCombinedGeneratorV19','CompactExtendedHdCombinedLocalSplit','CombinedStationJetpackHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')){throw 'Use an exact Forest candidate profile name.'}
$generator=$CandidateProfile -ceq 'CompactCombinedStationJetpackTracksGeneratorHd'
$tracks=$generator -or $CandidateProfile -ceq 'CompactCombinedStationJetpackTracksHd'
$v15=$CandidateProfile -ceq 'CompactExtendedIndustryV15'
$v16=$CandidateProfile -ceq 'CompactExtendedHdNetworkV16'
$localSplit=$CandidateProfile -ceq 'CompactExtendedHdCombinedLocalSplit'
$v19=$localSplit -or $CandidateProfile -ceq 'CompactExtendedHdCombinedGeneratorV19'
# V19 extends the existing actual combined HD lane, never the older Solo lane.
$v17=$v19 -or $CandidateProfile -ceq 'CompactExtendedHdCombinedV17'
$generatorAssets=$generator -or $v19
$network=$v15 -or $v16 -or $v17 -or $CandidateProfile -ceq 'CompactExtendedNetwork'
$ownerTrees=!$network -or $v16 -or $v17
$tracksAssets=$tracks -or $v17
if(!$network){foreach($option in @('GuestEquipment','NoHostBreathV11','NoHostToolsV13','NoHostFleet')){
    if($PSBoundParameters.ContainsKey($option)){throw 'Network capability options require an explicit Compact Extended network profile.'}
}}
if($network -and $GuestEquipment -cnotin @('None','V9','V10')){throw 'Use an exact network equipment profile name.'}
if($v16 -and $GuestEquipment -cne 'V10'){throw 'HD V16 requires actual configured Guest equipment V10.'}
if($v17 -and ($GuestEquipment -cne 'V10' -or $NoHostFleet)){
    throw 'HD Combined V17 requires the actual configured V10 and Host Fleet V6 profile.'
}
if($v16 -and $PSBoundParameters.ContainsKey('NoHostFleet') -and !$NoHostFleet){throw 'HD V16 is on foot only; Host Fleet cannot be enabled.'}
# Frozen optional network presentation/action terms in this one candidate.
# Fleet V6 is the existing real Host rig / confirmed Guest presentation,
# not a second driving authority. V15 selects its own non-HD industry;
# V16 remains original HD on-foot only. V17 selects the independent full
# HD combined source and mandatory actual static topology proof.
$hostExtension=if($localSplit){'forest-globe-compact-extended-host-hd-combined-local-split-checkpoint'}elseif($v19){'forest-globe-compact-extended-host-hd-combined-generator-v19-checkpoint'}elseif($v17){'forest-globe-compact-extended-host-hd-combined-v17-checkpoint'}elseif($v16){'forest-globe-compact-extended-host-hd-v16-checkpoint'}elseif($v15){'forest-globe-compact-extended-host-v15-checkpoint'}else{'forest-globe-compact-extended-host-checkpoint'}
$networkProfile=if($network){[ordered]@{host_checkpoint_extension=$hostExtension;
    guest_equipment=$GuestEquipment;host_breath_v11=!$NoHostBreathV11;host_tools_v13=!$NoHostToolsV13;host_fleet_v6=(!$v16 -and !$NoHostFleet);industry=($v15 -or $v17)}}else{$null}
if($v15){$networkProfile['industry_topology_v15']=$true}
if($v17){
    $networkProfile['hd_combined_v17']=$true
    $networkProfile['host_slot_key']='FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT'
    $networkProfile['station']=$true
    $networkProfile['storage_power']=$true
    $networkProfile['jetpack_source']=$true
    $networkProfile['robot_track_recipe']='forest-original-tracked-robot-support-v1'
    $networkProfile['topology_scope']=if($v19){'mandatory-original-static-generator-two-link'}else{'mandatory-original-static'}
    if($v19){$networkProfile['hd_generator_v19']=$true}
    if($localSplit){$networkProfile['local_split']=$true}
}
if($v16){
    $networkProfile['hd_network_v16']=$true
    # This proves source support, not an already selected launch option.
    # The sealed launcher defaults to ordinary near-only V16.
    $networkProfile['hd_remote_movement_supported']=$true
}
[string[]]$ownerTreeArgs=@(if($ownerTrees){'--owner-trees'})
[string[]]$generatorArgs=@(if($generatorAssets){'--gas-generator'})
$assetContract=if($generatorAssets){'normal-station-hd-tracks-gas-generator'}elseif($tracksAssets){'normal-station-hd-tracks'}elseif($v16){'hd-network-v16'}elseif($network){'fieldbook'}else{'normal-station-hd'}
$repo=[IO.Path]::GetFullPath((Get-Git $PSScriptRoot @('rev-parse','--show-toplevel')))
$sourceRoot=[IO.Path]::TrimEndingDirectorySeparator($repo)+[IO.Path]::DirectorySeparatorChar
$out=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($OutputDirectory))
$target=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($TargetDirectory))
foreach($path in @($out,$target)){
    if([IO.Path]::GetPathRoot($path) -eq $path -or $path -eq $repo -or $path.StartsWith($sourceRoot,[StringComparison]::OrdinalIgnoreCase)){
        throw "Candidate output/cache must be explicit, outside repository and non-root: $path"
    }
    Assert-NoReparse $path
}
if($out -eq $target -or $out.StartsWith($target+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase) -or
   $target.StartsWith($out+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){
    throw 'Candidate output and existing build cache must not overlap.'
}
if(!(Test-Path -LiteralPath $target -PathType Container)){throw 'Use the explicitly existing local target cache; this script does not create another build cache.'}
if((Test-Path -LiteralPath (Join-Path $out 'LATEST.json')) -or (Test-Path -LiteralPath (Join-Path $out '.e171-build.lock'))){
    throw 'Choose a separate Forest candidate output root, not the historical E171 release directory.'
}
$commit=Get-Git $repo @('rev-parse','--verify',"$SourceCommit^{commit}")
if($commit -cne $SourceCommit){throw 'Full immutable source commit required.'}
Assert-Source $repo $commit
# This rule belongs to the actual packed commit, not to an inherited env
# variable or an operator silently switching a charged archive's slot.
$sourceBalance=((Get-Git $repo @('show',"$($commit):assets/balancing.toml")) -join [Environment]::NewLine)
$robotPower=Read-RobotPower $sourceBalance
if($v19){
    if(!$robotPower){throw 'V19 requires the actual E288 robot-only power source.'}
    Assert-SelectedSizeTable $sourceBalance
}
$robotPowerSlotKey=if($localSplit){'FOREST_BOOK_COMPACT_LOCAL_SPLIT_SLOT'}elseif($v19){'FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT'}elseif($v17){'FOREST_BOOK_COMPACT_ROBOT_POWER_V17_HOST_SLOT'}else{'FOREST_BOOK_COMPACT_ROBOT_POWER_SOLO_SLOT'}
if($robotPower -and !$generator -and !$v17){throw 'This E288 source requires CompactCombinedStationJetpackTracksGeneratorHd (Solo) or CompactExtendedHdCombinedV17 or CompactExtendedHdCombinedGeneratorV19 (Host/Guest). Older save profiles require their archived source.'}
if($robotPower -and $v17){$networkProfile['host_slot_key']=$robotPowerSlotKey}
$robotPowerProfile=if($robotPower){[ordered]@{energy_free_players=$true;slot_key=$robotPowerSlotKey}}else{$null}
$entry=[IO.File]::ReadAllText((Join-Path $repo 'examples/forest_planet_global_play.rs'))
$book=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_fieldbook_session.rs'))
if($robotPower){
    if(!$entry.Contains('FOREST_FIELDBOOK_ROBOT_POWER') -or !$book.Contains($robotPowerSlotKey)){
        throw 'Selected E288 source is missing the actual robot-only power activation/private role slot.'
    }
}
$compact=$CandidateProfile -cin @('CompactStationHd','CompactCombinedStationHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')
$jetpack=$CandidateProfile -cin @('CombinedStationJetpackHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')
$jetpackAssets=$jetpack -or $v17
$combined=$CandidateProfile -cin @('CombinedStationHd','CompactCombinedStationHd','CombinedStationJetpackHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')
if($network){
    # Presence guards from the exact clean pinned source, not historical
    # direct Compact V12, and not a different selected network owner.
    $compactOwner=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_extended_owner.rs'))
    $compactCheckpoint=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_compact_extended_checkpoint.rs'))
    $bridge=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_session_bridge.rs'))
    if($v17){
        $combinedStart=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_hd_combined_start.rs'))
        $combinedActivation=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_hd_combined_activation.rs'))
        $combinedProduct=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_product.rs'))
        $combinedIndustry=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_hd_combined_industry.rs'))
        $combinedStation=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_hd_combined_station.rs'))
        $combinedCoop=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_coop_adapter.rs'))
        $combinedControls=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_session_controls.rs'))
        $combinedPack=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_jetpack.rs'))
        foreach($term in @('FOREST_FIELDBOOK_HD_COMBINED_V17','native_hd_combined_start','native_hd_combined_activation')){
            if(!$entry.Contains($term)){throw "Selected V17 native entry missing: $term"}
        }
        foreach($term in @('FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT','COMPACT_EXTENDED_HOST_HD_COMBINED_V17_CHECKPOINT_EXTENSION',
            'native_hd_combined_start::PendingStart::prepare','native_hd_combined_activation::advance_pending',
            'native_hd_combined_activation::LiveCheckpointWitness::new','hd_combined_network_terms',
            'VerifiedRobotTrackSource::verify')){
            if(!$book.Contains($term)){throw "Selected V17 native role/activation/slot missing: $term"}
        }
        foreach($term in @('fresh_compact_hd_combined_host_scoped','resume_selected_compact_hd_combined_host_scoped',
            'join_compact_hd_combined_guest','finish_hd_combined_quarantined')){
            if(!$combinedStart.Contains($term) -or !$compactOwner.Contains("fn $term(")){throw "Selected V17 actual typed role missing: $term"}
        }
        foreach($term in @('advance_pending','maintain','current_static_ready','CombinedStaticRead','LiveCheckpointWitness',
            'HdCombinedNativeSceneWitness','release_hd_combined_host_activation','grant_hd_combined_topology',
            'acknowledge','release_hd_combined_guest_activation','revoke')){
            if(!$combinedActivation.Contains($term)){throw "Selected V17 actual native composite/activation missing: $term"}
        }
        if(!$compactCheckpoint.Contains('"FRGLBC17"') -or !$compactCheckpoint.Contains($hostExtension) -or
            !$combinedCoop.Contains('fn with_hd_combined_network_v17(') -or !$bridge.Contains('fn release_hd_combined_activation(') -or
            !$bridge.Contains('fn ack_guest_hd_combined_topology(') -or !$bridge.Contains('fn revoke_host_hd_combined_topology(') -or
            !$combinedControls.Contains('fn bind_hd_combined_peer_support(') -or !$combinedControls.Contains('fn release_hd_combined_activation(') -or
            !$combinedProduct.Contains('native_jetpack::install_combined') -or !$combinedProduct.Contains('native_industry_runtime::install_with_robot_tracks') -or
            !$combinedIndustry.Contains('fn current_host_live(') -or !$combinedIndustry.Contains('fn current_guest(') -or
            !$combinedStation.Contains('fn sync_host_live(') -or !$combinedStation.Contains('fn sync_guest(') -or
            !$combinedPack.Contains('fn combined_host_source_current(') -or !$combinedPack.Contains('fn combined_guest_source_current(')){
            throw 'Selected combined HD immutable original owner, source or mandatory scene activation/revocation missing.'
        }
        if($v19){
            if(!$compactCheckpoint.Contains('"FRGLBC19"')){throw 'Selected V19 exact independent checkpoint magic missing.'}
            if($localSplit -and (!$compactCheckpoint.Contains('"FRGLBCSL"') -or !$entry.Contains('FOREST_FIELDBOOK_LOCAL_SPLIT') -or !$book.Contains('FOREST_BOOK_COMPACT_LOCAL_SPLIT_SLOT') -or !$compactOwner.Contains('local_split_selected'))){throw 'Selected actual local split owner, entry or separate checkpoint missing.'}
            $combinedWire=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_hd_combined_topology_wire.rs'))
            $combinedTerms=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_extended_checkpoint.rs'))
            foreach($term in @('FOREST_FIELDBOOK_HD_COMBINED_GENERATOR','native_industry_scene::install_generator_source')){
                if(!$entry.Contains($term)){throw "Selected V19 actual native generator source missing: $term"}
            }
            foreach($term in @('FOREST_FIELDBOOK_HD_COMBINED_GENERATOR',$robotPowerSlotKey,'COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION',
                'load_verified_generator_terms','PendingStart::prepare_with_generator')){
                if(!$book.Contains($term)){throw "Selected V19 actual private generator role missing: $term"}
            }
            foreach($term in @('fresh_compact_hd_combined_generator_host_scoped','resume_selected_compact_hd_combined_generator_host_scoped',
                'join_compact_hd_combined_generator_guest')){
                if(!$combinedStart.Contains($term) -or !$compactOwner.Contains("fn $term(")){throw "Selected V19 actual typed role missing: $term"}
            }
            if(!$combinedStart.Contains('with_combined_generator_selected') -or !$combinedStart.Contains('generator_sources_ready') -or
                !$compactOwner.Contains('fn with_combined_generator_selected(') -or !$combinedWire.Contains('generator_selected') -or
                !$combinedTerms.Contains('load_verified_generator_terms') -or !$compactCheckpoint.Contains($hostExtension)){
                throw 'Selected V19 actual immutable generator owner/geometry/topology lane missing.'
            }
        }
    }elseif($v16){
        foreach($term in @('FOREST_FIELDBOOK_HD_NETWORK_V16','open_hd_network','fresh_compact_hd_network_host_scoped',
            'resume_selected_compact_hd_network_host_scoped','join_compact_hd_network_guest','finish_hd_network_quarantined','hd_network_scene_selection',
            'tick_scene_with_verified_peer_support')){
            if(!$entry.Contains($term)){throw "Selected HD V16 native route missing: $term"}
        }
        foreach($term in @('FOREST_BOOK_COMPACT_HD_V16_HOST_SLOT','COMPACT_EXTENDED_HOST_HD_V16_CHECKPOINT_EXTENSION',
            'advance_hd_network_wait','native_hd_network_activation::current','native_hd_network_activation::release','hd_network_quarantined')){
            if(!$book.Contains($term)){throw "Selected HD V16 native slot/activation missing: $term"}
        }
        foreach($term in @('fn fresh_compact_hd_network_host_scoped(','fn resume_selected_compact_hd_network_host_scoped(',
            'fn join_compact_hd_network_guest(','fn finish_hd_network_quarantined(')){
            if(!$compactOwner.Contains($term)){throw "Selected HD V16 actual typed owner missing: $term"}
        }
        if(!$compactCheckpoint.Contains('"FRGLBCHD"') -or !$compactCheckpoint.Contains($hostExtension) -or
            !$bridge.Contains('fn poll_hd_network_guest_bootstrap(') -or !$bridge.Contains('fn release_hd_network_activation(')){
            throw 'Selected HD V16 actual quarantine or distinct Host checkpoint missing.'}
        $hdActivation=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_hd_network_activation.rs'))
        $hdControls=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_session_controls.rs'))
        $hdPeer=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_peer_support.rs'))
        $hdIdentity=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_coop_adapter.rs'))
        if(!$hdActivation.Contains('NativeHdNetworkActivationRead') -or !$hdActivation.Contains('bind_hd_peer_support') -or
            !$hdActivation.Contains('current_local_foot') -or !$hdControls.Contains('fn poll_hd_network_guest_bootstrap(') -or
            !$hdControls.Contains('fn tick_scene_with_verified_peer_support(') -or !$hdPeer.Contains('install_normal_homebase') -or
            !$hdIdentity.Contains('fn with_hd_network_scene_v16(')){
            throw 'Selected HD V16 actual original scene/peer support/profile identity source missing.'}
        # The optional launcher request is sealed as supported only when
        # the pinned actual independent movement and connection-local spawn
        # denial sources exist. No claim of far optical/heat/paid permission.
        foreach($term in @('FOREST_FIELDBOOK_HD_REMOTE_MOVEMENT','native_hd_network_activation::prepare_remote_motion',
            'native_hd_network_activation::remote_motion_read','tick_scene_with_verified_remote_peer_support','notice_guest_remote_motion')){
            if(!$entry.Contains($term)){throw "Selected HD V16 independent movement native route missing: $term"}
        }
        $hdTrees=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_owner_trees.rs'))
        $hdWire=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/preview_coop.rs'))
        if(!$book.Contains('hd_remote_movement_enabled') -or !$hdActivation.Contains('prepare_authenticated_peer') -or
            !$hdActivation.Contains('fn remote_motion_read(') -or !$hdTrees.Contains('fn prepare_authenticated_peer(') -or
            !$hdTrees.Contains('AuthenticatedOwnerTreeRead') -or !$hdControls.Contains('fn hd_remote_motion_frontier(') -or
            !$hdControls.Contains('fn tick_scene_with_verified_remote_peer_support(') -or !$hdControls.Contains('remote_motion_ready') -or
            !$hdControls.Contains('near_optics') -or !$hdPeer.Contains('fn simulate_verified_frame(') -or
            !$hdControls.Contains('PeerLifecycleAdmission::SpawnDenied') -or !$hdIdentity.Contains('dispatch_movement_lifecycle_admitted') -or
            !$bridge.Contains('fn reject_hd_unadmitted_spawn(') -or !$hdWire.Contains('fn reject_unadmitted_spawn(')){
            throw 'Selected HD V16 actual independent movement, near optics or exact spawn-denial core source missing.'}
    }else{
        foreach($term in @('FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK','fresh_compact_host_scoped','resume_selected_compact_host_scoped',
            'join_compact_guest_with_fleet_profile','fresh_compact_solo','resume_selected_compact_solo','compact_extended_network_selected')){
            if(!$entry.Contains($term)){throw "Selected Compact Extended native route missing: $term"}
        }
        foreach($term in @('FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT','FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT','selected_compact_extended_network_slot','matching_compact_selection')){
            if(!$book.Contains($term)){throw "Selected Compact Extended native role slot missing: $term"}
        }
        if(!$compactOwner.Contains('fn resume_selected_compact_host_scoped(') -or !$compactOwner.Contains('fn join_compact_guest_with_fleet_profile(') -or
            !$compactCheckpoint.Contains('forest-globe-compact-extended-host-checkpoint') -or !$compactCheckpoint.Contains('validated_compact_extended_network_identity') -or
            !$bridge.Contains('fn compact_extended_network_selected(')){throw 'Actual typed Compact Extended Host/Guest owner/checkpoint missing.'}
    }
    if($v15){
        # Explicit mandatory physical topology profile, NOT merely optional V14
        # presentation. Refuse to build this candidate before the actual sealed
        # source includes the selected role, profile, slot, current proof and
        # fail-closed dispatch wiring. Still source presence, not native proof.
        foreach($term in @('FOREST_FIELDBOOK_INDUSTRY_TOPOLOGY_V15','fresh_compact_host_v15_scoped',
            'resume_selected_compact_host_v15_scoped','join_compact_guest_with_industry_topology','industry_topology_selected')){
            if(!$entry.Contains($term)){throw "Selected V15 native owner missing: $term"}
        }
        foreach($term in @('FOREST_FIELDBOOK_INDUSTRY_TOPOLOGY_V15','FOREST_BOOK_COMPACT_INDUSTRY_V15_HOST_SLOT',
            'COMPACT_EXTENDED_HOST_V15_CHECKPOINT_EXTENSION','guest_industry_topology_control_ready')){
            if(!$book.Contains($term)){throw "Selected V15 native role/control gate missing: $term"}
        }
        foreach($term in @('fn fresh_compact_host_v15_scoped(','fn resume_selected_compact_host_v15_scoped(','fn join_compact_guest_with_industry_topology(')){
            if(!$compactOwner.Contains($term)){throw "Selected V15 immutable owner factory missing: $term"}
        }
        if(!$compactCheckpoint.Contains('"FRGLBCTP"') -or !$compactCheckpoint.Contains($hostExtension) -or
            !$bridge.Contains('fn guest_industry_topology_acknowledged(') -or !$bridge.Contains('fn industry_topology_selected(')){
            throw 'Selected V15 distinct Host checkpoint or current ACK proof missing.'
        }
        $v15Coop=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_coop_adapter.rs'))
        $v15Runtime=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_industry_runtime.rs'))
        $v15Scene=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_industry_topology.rs'))
        if(!$v15Coop.Contains('fn with_industry_topology_v15(') -or !$v15Runtime.Contains('NetworkIndustryScene::recheck_before_dispatch') -or
            !$v15Runtime.Contains('NetworkIndustryScene::prove_pending') -or !$v15Scene.Contains('guest_industry_topology_acknowledged()')){
            throw 'Selected V15 immutable profile or actual physical scene/ACK proof missing.'
        }
    }
    if(($GuestEquipment -ceq 'V10' -and !$entry.Contains('enable_guest_equipment_v10')) -or
        ($GuestEquipment -ceq 'V9' -and !$entry.Contains('enable_guest_equipment_v9')) -or
        ($networkProfile.host_breath_v11 -and !$entry.Contains('enable_remote_host_breath_v11')) -or
        ($networkProfile.host_tools_v13 -and !$entry.Contains('enable_remote_host_tools_v13'))){throw 'Selected real native tool capability missing.'}
    if($networkProfile.host_tools_v13){
        $toolFx=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_remote_tool_fx.rs'))
        $visuals=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_visuals.rs'))
        if(!$toolFx.Contains('original_remote_host_tool_outlets') -or !$visuals.Contains('remote_tool_fx::record')){
            throw 'Selected V13 actual original remote presentation source missing.'}
    }
    if($networkProfile.host_fleet_v6){
        $fleet=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_fleet.rs'))
        $coop=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_coop_adapter.rs'))
        if(!$book.Contains('FOREST_FIELDBOOK_HOST_FLEET') -or !$entry.Contains('join_compact_guest_with_fleet_profile') -or
            !$coop.Contains('compact_network_storage=true;self.fleet_limits=rebound') -or !$fleet.Contains('host_fleet_peer_ready') -or
            !$fleet.Contains('fleet_pose_capability')){throw 'Selected actual compact-network V6 Fleet support missing.'}
    }
}else{
    $integration=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_station_activation.rs'))
    # Do not choose a legacy/example fallback if this exact selected source lacks
    # the actual original native station path. These are source presence guards,
    # not proof that the compiled or native game passes.
    foreach($term in @('FOREST_FIELDBOOK_NORMAL_WORLD','FOREST_FIELDBOOK_NORMAL_STATION','native_station_activation')){if(!$entry.Contains($term)){throw "Selected Forest station entry unavailable: $term"}}
    foreach($term in @('FOREST_FIELDBOOK_NORMAL_STATION','FOREST_BOOK_NORMAL_STATION_SOLO_SLOT','StationStartWait')){if(!$book.Contains($term)){throw "Selected Forest station session unavailable: $term"}}
    if(!$integration.Contains('current_activation_read') -or !$integration.Contains('finish_station')){throw 'Actual quarantined station activation missing.'}
    if($compact -and (!$book.Contains('FOREST_FIELDBOOK_NORMAL_STATION_COMPACT') -or !$book.Contains('FOREST_BOOK_COMPACT_STATION_SOLO_SLOT') -or
        !$integration.Contains('fresh_compact_station_solo_prepared'))){throw 'Explicit Compact Station candidate is not present at selected source.'}
    if($combined){
        # The source itself must contain the actual selected mixed profile,
        # its distinct private slot, strict native witness and canonical owner.
        # Clean exact HEAD is already required above; these are presence guards,
        # not a substitute for the real compiler or later native acceptance.
        $combinedSlotKey=if($compact){'FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT'}else{'FOREST_BOOK_COMBINED_STATION_SOLO_SLOT'}
        foreach($term in @('FOREST_FIELDBOOK_NORMAL_STATION_INDUSTRY','FOREST_FIELDBOOK_INDUSTRY','FOREST_FIELDBOOK_STORAGE_POWER',$combinedSlotKey)){
            if(!$book.Contains($term)){throw "Selected combined Station fieldbook unavailable: $term"}
        }
        foreach($term in @('prepare_combined_station_profile','CombinedDetachedStationCheckpointWitness','CombinedLiveStationCheckpointWitness','from_actual_native_combined_read','bind_combined_home')){
            if(!$integration.Contains($term)){throw "Selected combined Station native activation unavailable: $term"}
        }
        if($compact -and !$integration.Contains('resume_selected_compact_station_solo_prepared')){throw 'Selected compact combined Station resume unavailable.'}
        if(!$compact -and (!$integration.Contains('fresh_station_solo_prepared') -or !$integration.Contains('resume_selected_station_solo_prepared'))){
            throw 'Selected combined Station fresh/resume unavailable.'
        }
        $mixedOwner=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_extended_owner.rs'))
        $mixedCheckpoint=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/global_extended_checkpoint.rs'))
        if(!$mixedOwner.Contains('fn prepare_combined_station_profile(') -or !$mixedOwner.Contains('fn from_actual_native_combined_read(') -or
            !$mixedCheckpoint.Contains('COMBINED_STATION_EXTENDED_SCHEMA:u16=6')){throw 'Actual mixed Station schema-6 owner missing at selected source.'}
    }
    if($jetpack){
        # Explicit local-only schema-7 combined owner; old V5/V6 routes and
        # old shared-extension slots are not interchangeable. These are
        # pinned source presence checks, not a native/compile pass.
        $jpSlot=if($robotPower){$robotPowerSlotKey}elseif($generator){'FOREST_BOOK_COMPACT_JETPACK_TRACKS_GENERATOR_SOLO_SLOT'}elseif($tracks){'FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT'}elseif($compact){'FOREST_BOOK_COMPACT_JETPACK_SOLO_SLOT'}else{'FOREST_BOOK_JETPACK_SOLO_SLOT'}
        foreach($term in @('FOREST_FIELDBOOK_JETPACK','tick_scene_with_sweep_jetpack','native_jetpack::install')){
            if(!$entry.Contains($term)){throw "Selected V7 Jetpack native route missing: $term"}}
        foreach($term in @($jpSlot,'selected_jetpack_slot','matching_extended_selection','native_jetpack::clear','purchase_local_jetpack')){
            if(!$book.Contains($term)){throw "Selected V7 Jetpack workbench/private slot missing: $term"}}
        $jpPresentation=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_jetpack.rs'))
        foreach($term in @('validate_selected_root','ready_for_purchase','forest/claude/infrastructure/equipment/jetpack_lod0.glb',
            'audio/world/jetpack_ignite.wav','audio/world/jetpack_thrust.wav','audio/world/jetpack_cool.wav','actual_outlets','confirmed_frame')){
            if(!$jpPresentation.Contains($term)){throw "Selected original Jetpack presentation missing: $term"}}
        if(!$mixedOwner.Contains('with_jetpack_selected') -or !$mixedOwner.Contains('purchase_local_jetpack') -or
            !$integration.Contains('with_jetpack_selected') -or !$mixedCheckpoint.Contains('JETPACK_EXTENDED_SCHEMA:u16=7')){
            throw 'Actual selected V7 Jetpack combined checkpoint owner missing.'}
    }
    if($tracks){
        # Distinct profile, original physical shoes, bound immutable source,
        # and own private V7 slot. Presence is not a native fit/receipt proof.
        foreach($term in @('FOREST_FIELDBOOK_ROBOT_TRACKS','FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT','native_industry_runtime::install_with_robot_tracks')){
            if(!$entry.Contains($term)){throw "Selected original tracked robot native route missing: $term"}
        }
        foreach($term in @('FOREST_FIELDBOOK_ROBOT_TRACKS',$jpSlot,'VerifiedRobotTrackSource::verify','prepare_selected_profile_with_robot_tracks','matches_support_profile','robot_track_profile')){
            if(!$book.Contains($term)){throw "Selected original track private slot/owner binding missing: $term"}
        }
        if(!$integration.Contains('prepare_selected_profile_with_robot_tracks') -or !$integration.Contains('with_robot_tracks_selected') -or
            !$integration.Contains('matches_support_profile') -or !$mixedOwner.Contains('fn with_robot_tracks_selected(') -or
            !$mixedCheckpoint.Contains('fn with_robot_tracks(')){throw 'Actual selected immutable original track profile missing.'}
        $trackCore=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/robot_contact_plane.rs'))
        $trackRuntime=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_industry_runtime.rs'))
        $trackScene=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_industry_scene.rs'))
        $trackModels=[IO.File]::ReadAllText((Join-Path $repo 'examples/support/forest_session_robots.rs'))
        if(!$trackCore.Contains('forest-original-tracked-robot-support-v1') -or !$trackCore.Contains('VerifiedRobotTrackSource') -or
            !$trackRuntime.Contains('fn install_with_robot_tracks(') -or !$trackScene.Contains('spawn_available_with_frost') -or
            !$trackScene.Contains('traverse_with_frost') -or !$trackModels.Contains('matches_support_profile')){
            throw 'Actual original tracked robot loaded source and selected Frost support callbacks missing.'}
    }
    if($generator){
        # Distinct actual Compact Solo profile and original dual-link source,
        # not a loader flag alone. Presence guards are NO native proof.
        foreach($term in @('FOREST_FIELDBOOK_GAS_GENERATOR',$jpSlot,'native_industry_scene::install_generator_source')){
            if(!$entry.Contains($term)){throw "Selected original generator native route missing: $term"}}
        foreach($term in @('FOREST_FIELDBOOK_GAS_GENERATOR',$jpSlot,'load_verified_generator_terms','prepare_selected_profile_with_generator','selected_station_slot')){
            if(!$book.Contains($term)){throw "Selected original generator private/owner route missing: $term"}}
        if(!$mixedOwner.Contains('fn with_generator_selected(') -or !$mixedCheckpoint.Contains('fn load_verified_generator_terms(') -or
            !$integration.Contains('with_generator_selected') -or !$integration.Contains('generator_sources_ready') -or
            !$trackRuntime.Contains('Command::QuoteGasGenerator') -or !$trackRuntime.Contains('IndustryScene::current_generator') -or
            !$trackRuntime.Contains('sync_selected_generator') -or !$trackScene.Contains('fn verified_build_links(') -or !$trackScene.Contains('fn sync_selected_generator(')){
            throw 'Actual selected original generator owner/geometry/paid fieldbook route missing.'}
    }
}
$extension=if($v15 -or $v16 -or $v17){$hostExtension}elseif($compact -or $network){'forest-globe-compact-extended-checkpoint'}else{'forest-globe-checkpoint'}
$jetpackProfile=if($jetpack){[ordered]@{schema=7;local_only=$true;slot_key=$jpSlot}}else{$null}
$tracksProfile=if($tracks){[ordered]@{recipe='forest-original-tracked-robot-support-v1';local_only=$true;slot_key=$jpSlot}}else{$null}
$generatorProfile=if($v19){[ordered]@{recipe='forest-stationary-gas-electric-v1';local_only=$false;slot_key=$robotPowerSlotKey}}
elseif($generator){[ordered]@{recipe='forest-stationary-gas-electric-v1';local_only=$true;slot_key=$jpSlot}}else{$null}
$lockHash=Get-Sha (Join-Path $repo 'Cargo.lock')
$triple='x86_64-pc-windows-msvc'
$offlineArgs=if($AllowDependencyFetch){@()}else{@('--offline')}
$clangVars=@('RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','RUSTC','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','CARGO_BUILD_TARGET','CARGO_BUILD_RUSTFLAGS',
    'CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER','CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS','CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER')
$overrides=@($clangVars|Where-Object {[Environment]::GetEnvironmentVariable($_,'Process')})+
    @(Get-ChildItem Env:|Where-Object {$_.Name -match '^CARGO_PROFILE_RELEASE_' -and $_.Value}|ForEach-Object {$_.Name})
if($overrides.Count){throw "Nonstandard compiler/profile overrides refused: $($overrides -join ', ')"}
[IO.Directory]::CreateDirectory($out)|Out-Null
$nonce=[guid]::NewGuid().ToString('N')
$id="ForestCandidate-$($commit.Substring(0,12))-$CandidateProfile-$($nonce.Substring(0,12))"
$stage=Join-Path $out ".e271-candidate-$nonce"
$archiveTmp=Join-Path $out ".e271-candidate-$nonce.zip"
$final=Join-Path $out $id
$archiveFinal=Join-Path $out "$id.zip"
$lockPath=Join-Path $out '.e271-candidate-build.lock'
$lock=$null
$started=(Get-Date).ToUniversalTime()
function Invoke-SourceJson([string[]]$ToolArguments){
    $text=@(& python -X utf8 -B @ToolArguments)
    if($LASTEXITCODE -ne 0){throw "Forest source verifier failed: $($text -join ' ')"}
    ($text -join "`n")|ConvertFrom-Json -AsHashtable
}
function Copy-OriginalNoticeBlob([hashtable]$Row,[string]$NoticeRoot){
    $oid=[string]$Row.git_blob;$source=[string]$Row.source_commit;$relative=[string]$Row.notice_relative_path
    if($oid -cnotmatch '^(?:[a-f0-9]{40}|[a-f0-9]{64})$' -or $source -cnotmatch '^(?:[a-f0-9]{40}|[a-f0-9]{64})$' -or
       $relative -cne ($source+'/'+[string]$Row.source_path) -or $Row.bytes -lt 1 -or $Row.bytes -gt 8MB -or
       $relative -match '^[\/]|\/$|//|[\\:\x00-\x1f<>|?*]|[. ](/|$)') {throw 'Invalid original notice proof row.'}
    $dest=Get-SafePath $NoticeRoot $relative
    Assert-NoReparse $dest
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))|Out-Null
    Assert-NoReparse $dest
    $psi=[Diagnostics.ProcessStartInfo]::new();$psi.FileName='git';$psi.UseShellExecute=$false;$psi.CreateNoWindow=$true;$psi.RedirectStandardOutput=$true
    foreach($arg in @('-C',$repo,'cat-file','blob',$oid)){$psi.ArgumentList.Add($arg)}
    $proc=[Diagnostics.Process]::Start($psi)
    if($null -eq $proc){throw "Original Git notice subprocess could not start."}
    try {
        $writer=[IO.File]::Open($dest,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
        try {
            $buffer=[byte[]]::new(65536);$total=0L
            while(($n=$proc.StandardOutput.BaseStream.Read($buffer,0,$buffer.Length)) -gt 0){
                $total+=$n;if($total -gt $Row.bytes){throw 'Original notice exceeds immutable source length.'}
                $writer.Write($buffer,0,$n)
            }
            $writer.Flush($true)
        }finally{$writer.Dispose()}
        $proc.WaitForExit()
        if($proc.ExitCode -ne 0 -or $total -ne $Row.bytes -or (Get-Sha $dest) -cne $Row.sha256){throw "Original notice payload mismatch: $relative"}
    }finally{if(!$proc.HasExited){$proc.Kill();$proc.WaitForExit()};$proc.Dispose()}
}
Push-Location -LiteralPath $repo
try {
    if(Test-Path -LiteralPath $lockPath){Assert-NoReparse $lockPath}
    $lock=[IO.File]::Open($lockPath,[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    foreach($p in @($stage,$final,$archiveTmp,$archiveFinal)){if(Test-Path -LiteralPath $p){throw "No-clobber candidate destination exists: $p"}}
    [IO.Directory]::CreateDirectory($stage)|Out-Null
    $assets=Join-Path $stage 'runtime-assets'
    & python -X utf8 -B (Join-Path $repo 'tools/forest_fleet_assets.py') --rev $commit --out $assets --fieldbook --weather @ownerTreeArgs @generatorArgs
    if($LASTEXITCODE -ne 0){throw 'Actual selected original Forest asset staging failed.'}
    $packedBalance=Join-Path $assets 'balancing.toml'
    Assert-NoReparse $packedBalance
    $packedBalanceText=[IO.File]::ReadAllText($packedBalance,[Text.Encoding]::UTF8)
    if((Read-RobotPower $packedBalanceText) -ne $robotPower){
        throw 'Selected E288 world rule differs in actual staged balancing.'
    }
    if($v19){Assert-SelectedSizeTable $packedBalanceText}
    $assetManifest=Join-Path $assets 'forest/asset-manifest.json'
    $assetReport=Invoke-SourceJson (@((Join-Path $repo 'tools/forest_candidate_assets.py'),'--repo',$repo,'--source-commit',$commit,'--manifest',$assetManifest,'--release-contract',$assetContract)+$ownerTreeArgs)
    if($assetReport.status -cne 'assets_verified_only' -or $assetReport.release_approved -ne $false -or
       $assetReport.verified.source_commit -cne $commit -or !$assetReport.explicit_release_asset_contract.exact_asset_inventory_verified -or
       !$assetReport.explicit_release_asset_contract.ordinary_glb_uri_closure_verified -or
       $assetReport.explicit_release_asset_contract.selected_contract -cne $assetContract -or
       @($assetReport.explicit_release_asset_contract.immutable_original_station_fleet_pins).Count -ne $(if($v16){1}elseif($network -and !$v17){0}else{20})){
        throw 'Exact explicit selected original asset/GLB closure failed.'}
    if(!$ownerTrees -and ($assetReport.owner_trees_candidate -ne $false -or $assetReport.explicit_release_asset_contract.inventory.pinned_aliases_previously_verified -ne 0)){
        throw 'Non-HD Compact Extended must use the exact ordinary original nature inventory.'}
    if(($v16 -or $v17) -and ($assetReport.owner_trees_candidate -ne $true -or $assetReport.explicit_release_asset_contract.inventory.pinned_aliases_previously_verified -ne 54)){
        throw 'Selected HD network requires exactly the approved 39 tree GLBs and 15 texture aliases.'}

    # All selected profiles use the existing complete fieldbook + weather
    # closure (HD for Station, V16 and V17). Mixed and mandatory network additionally
    # use the ten original industry models,
    # seven original trim maps and two original robot audio cues. The source
    # contract verifies their immutable bytes and actual GLB dependencies.
    if(($combined -or $network) -and $assetReport.industry_original_payloads -ne 19){throw 'Exact selected fieldbook industry asset closure failed.'}
    # Separate original supply PCM rows; keep the historic 19-payload
    # industry model/trim/robot contract unchanged. The verified manifest
    # already proves the exact source Git tree, runtime hashes and notices.
    $supplyManifest=Get-Content -LiteralPath $assetManifest -Raw|ConvertFrom-Json -AsHashtable
    foreach($pin in @(@{path='audio/world/charge.wav';blob='05fb0ba474eedabbe5a0ed4952e67a00f5c01551';bytes=144044},
                       @{path='audio/world/gas.wav';blob='cc6cdb2f9a7acda5a0ce37cdac5a329cc3c8368c';bytes=115244})){
        $row=$supplyManifest.files['assets/'+$pin.path]
        if(!$row -or $row.path -cne $pin.path -or $row.git_blob -cne $pin.blob -or $row.bytes -ne $pin.bytes){throw "Required original supply PCM differs: $($pin.path)"}
    }
    if($generatorAssets){
        if($supplyManifest.generator_profile -cne 'forest-stationary-gas-electric-v1' -or
           @($assetReport.explicit_release_asset_contract.immutable_original_generator_pins).Count -ne 3){throw 'Exact original generator asset/source closure failed.'}
        foreach($pin in @(@{path='models/supply/gasgenerator.glb';blob='4d8b6525841088c7a97a086918f7ccc2dc4b0251';bytes=354184;sha='ef5b62d1c13d90c4ce001e5767ea97581f7961a598176823a42100c5432a0f98'},
                           @{path='forest-gas-generator.toml';blob='316ff3a023bfbbf61d2a5cffebaca6fe404fcd14';bytes=505;sha='7b4a7b8ef4e0cd95b5117c236fa4edb176b81718226ab8ce5a3243ef3c0befff'})){
            $row=$supplyManifest.files['assets/'+$pin.path]
            if(!$row -or $row.path -cne $pin.path -or $row.git_blob -cne $pin.blob -or $row.bytes -ne $pin.bytes -or $row.sha256 -cne $pin.sha){throw "Original generator runtime pin differs: $($pin.path)"}
        }
    }
    if($jetpackAssets -and $assetReport.jetpack_original_payloads -ne 7){throw 'Exact original Jetpack model/catalog/PCM closure failed.'}
    if($v17){
        foreach($pin in @(@{path='forest/claude/infrastructure/equipment/jetpack_lod0.glb';blob='4a8ff7f8e7066e921b25209c3c022befedbadeed';bytes=299648},
        @{path='forest/claude/infrastructure/equipment/jetpack_lod1.glb';blob='7c66579632a1d73793fc72e4c83d9e89e0fbe0cc';bytes=176172},
        @{path='forest/claude/infrastructure/equipment/jetpack_lod2.glb';blob='3eac614b7c305f68b224e50fdd6e89daeb03d52f';bytes=110240},
        @{path='ui/catalog/jetpack.png';blob='c9a09a2ad31a0c9ae1b9119b660f30b095592c51';bytes=18887},
        @{path='audio/world/jetpack_ignite.wav';blob='3d3cbd0387d836d4811d37f016660fb2542eae69';bytes=30764},
        @{path='audio/world/jetpack_thrust.wav';blob='3e33dc17281ded2d8042858568f608e93025dbd8';bytes=134444},
        @{path='audio/world/jetpack_cool.wav';blob='fb4f1ebc4cd0b9c3fed571b241766cd88a738056';bytes=16844})){
            $source=if($pin.path.StartsWith('forest/claude/')){'art/claude-cozy/'+$pin.path.Substring('forest/claude/'.Length)}else{'assets/'+$pin.path}
            $row=$supplyManifest.files[$source]
            if(!$row -or $row.path -cne $pin.path -or $row.git_blob -cne $pin.blob -or $row.bytes -ne $pin.bytes){
                throw "Selected V17 original Jetpack runtime pin differs: $($pin.path)"
            }
        }
        if(!$v19 -and ($supplyManifest.ContainsKey('generator_profile') -or $supplyManifest.files.ContainsKey('assets/models/supply/gasgenerator.glb') -or
            $supplyManifest.files.ContainsKey('assets/forest-gas-generator.toml'))){throw 'The V17 solar-only network profile has no selected generator asset or terms.'}
    }
    if($tracksAssets -and (@($assetReport.explicit_release_asset_contract.immutable_original_robot_track_pins).Count -ne 2 -or
        $assetReport.explicit_release_asset_contract.inventory.pinned_aliases_previously_verified -ne 54 -or $assetReport.owner_trees_candidate -ne $true)){
        throw 'Exact selected original tracked robot support source/HD bank closure failed.'}
    if($assetReport.fleet_engine_cabin_cues -ne 8 -or @($assetReport.fleet_engine_cabin_original_pins).Count -ne 8){
        throw 'Exact eight original Firing Order cabin PCM source rows missing.'}
    Assert-Source $repo $commit
    $cargoVersion=(& cargo -V);if($LASTEXITCODE -ne 0){throw 'Cargo version unavailable.'}
    $rustVersion=(& rustc -Vv);if($LASTEXITCODE -ne 0){throw 'Rust version unavailable.'}
    $metadataRaw=(& cargo metadata --format-version 1 --locked @offlineArgs --filter-platform $triple)
    if($LASTEXITCODE -ne 0){throw 'Locked Cargo metadata failed.'}
    $metadata=($metadataRaw -join "`n")|ConvertFrom-Json -AsHashtable
    $project=@($metadata.packages|Where-Object {$_.name -ceq 'eisplanet' -and !$_.source})
    if($project.Count -ne 1 -or $project[0].version -notmatch '^[A-Za-z0-9._+-]+$'){throw 'Invalid actual project metadata.'}
    $version=[string]$project[0].version
    $example=@($project[0].targets|Where-Object {$_.name -ceq 'forest_planet_global_play' -and $_.kind -ccontains 'example'})
    if($example.Count -ne 1 -or [IO.Path]::GetFullPath($example[0].src_path) -ne (Join-Path $repo 'examples\forest_planet_global_play.rs')){throw 'Actual intended native Forest example target missing.'}
    # The compiler artifact path is taken from THIS successful Cargo build,
    # never from an old preexisting file guessed from its target directory.
    $buildLines=@(& cargo build --locked @offlineArgs --release --example forest_planet_global_play --target $triple --target-dir $target --jobs $Jobs --message-format=json-render-diagnostics)
    $buildExit=$LASTEXITCODE
    if($buildExit -ne 0){throw "Native Forest candidate build failed (exit $buildExit); no package published."}
    $artifacts=@(foreach($line in $buildLines){
        $row=$line|ConvertFrom-Json -AsHashtable
        if($row.reason -ceq 'compiler-artifact' -and $row.target.name -ceq 'forest_planet_global_play' -and
           $row.target.kind -ccontains 'example' -and $row.executable){$row}
    })
    if($artifacts.Count -ne 1){throw 'Actual successful native Forest executable artifact missing/ambiguous.'}
    $exe=[IO.Path]::GetFullPath([string]$artifacts[0].executable)
    $expectedRoot=[IO.Path]::GetFullPath((Join-Path $target "$triple/release/examples"))+[IO.Path]::DirectorySeparatorChar
    if(!$exe.StartsWith($expectedRoot,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetExtension($exe) -ine '.exe'){throw 'Unexpected compiler-artifact executable path.'}
    Assert-NoReparse $exe
    Assert-Source $repo $commit
    if((Get-Sha (Join-Path $repo 'Cargo.lock')) -cne $lockHash){throw 'Cargo.lock changed.'}
    $exeHash=Get-Sha $exe
    Copy-Safe $exe (Join-Path $stage 'eisplanet.exe')
    if((Get-Sha (Join-Path $stage 'eisplanet.exe')) -cne $exeHash){throw 'Candidate binary copy differs.'}
    $imports=@(Get-PeImports (Join-Path $stage 'eisplanet.exe'))
    foreach($name in $imports){
        if($name -match '^(api-ms-win-|ext-ms-win-)'){continue}
        if(!(Test-Path -LiteralPath (Join-Path $env:WINDIR "System32/$name") -PathType Leaf)){throw "Non-system DLL import requires explicit packaging review: $name"}
    }
    $licenseCount=Write-Licenses $metadata $repo $stage
    $noticeRoot=Join-Path $stage 'LICENSES/asset-sources'
    [IO.Directory]::CreateDirectory($noticeRoot)|Out-Null
    foreach($row in $assetReport.explicit_release_asset_contract.notices.original_asset_notice_rows){Copy-OriginalNoticeBlob $row $noticeRoot}
    # Rederive and check exact original source notices independently, without
    # rerunning the whole runtime asset hashing pipeline a second time.
    $noticeProof=Invoke-SourceJson (@((Join-Path $repo 'tools/forest_release_asset_contract.py'),'--repo',$repo,'--source-commit',$commit,'--runtime-root',$assets,'--notice-root',$noticeRoot)+$ownerTreeArgs+$generatorArgs)
    if($noticeProof.schema -cne 'forest-candidate-asset-notices/1' -or $noticeProof.source_commit -cne $commit -or
       $noticeProof.owner_trees_candidate -ne $ownerTrees -or !$noticeProof.notices.packaged_asset_notices_verified -or $noticeProof.release_approved -ne $false){throw 'Actual original asset notice directory verification failed.'}
    $assetReport.explicit_release_asset_contract.notices=$noticeProof.notices
    # Do not publish machine-specific absolute paths from local verification.
    [void]$assetReport.Remove('root');[void]$assetReport.explicit_release_asset_contract.notices.Remove('packaged_notice_root')
    Write-Utf8 (Join-Path $stage 'asset-contract-report.json') ($assetReport|ConvertTo-Json -Depth 30)
    Write-Utf8 (Join-Path $stage 'LICENSES/FOREST-ASSET-SOURCES.txt') @"
The actual selected Forest asset-source notices are located at LICENSES/asset-sources/<source-commit>/<repo-relative-path>.
Their exact original Git blob, SHA-256, source commit and byte counts appear in asset-contract-report.json.
LICENSES/INDEX.json retains the existing E171 locked Cargo dependency original/fallback notice closure.
These are provenance and available original documents, not a commercial redistribution or legal approval.
"@
    foreach($file in @('Start-ForestCandidate.ps1','Start-ForestCandidate.cmd','Verify-ForestCandidate.ps1')){Copy-Safe (Join-Path $PSScriptRoot $file) (Join-Path $stage $file)}
    $descriptor=[ordered]@{schema='eisplanet.forest-candidate-profile/v1';package_id=$id;source_commit=$commit;profile=$CandidateProfile;
        checkpoint_extension=$extension;entrypoint='eisplanet.exe';asset_root='runtime-assets';solo_only=!$network;release_approved=$false}
    if($network){$descriptor['network']=$networkProfile}
    if($jetpack){$descriptor['jetpack']=$jetpackProfile}
    if($tracks){$descriptor['robot_tracks']=$tracksProfile}
    if($generatorAssets){$descriptor['gas_generator']=$generatorProfile}
    if($robotPower){$descriptor['robot_only_power']=$robotPowerProfile}
    Write-Utf8 (Join-Path $stage 'candidate-profile.json') ($descriptor|ConvertTo-Json)
    $profileRole=if($generator){'original Compact Normal+HD+Station+Industry+Storage+Jetpack+tracked robot support+gas generator Solo schema-7'}elseif($tracks){'original Compact Normal+HD+Station+Industry+Storage+Jetpack+tracked robot support Solo schema-7'}elseif($jetpack){'original Normal+HD+Station+Industry+Storage+Jetpack Solo schema-7'}elseif($combined){'original Normal+HD+Station+Industry+Storage Solo schema-6'}else{'original Normal+HD+Station Solo schema-5'}
    if($network){
        $roleIntro=if($localSplit){
            'Explicit local-only same-world split-screen candidate, two local input assignments, no listener, no invitation, no separate Guest save. Native proof and bounded coverage remain required.'
        }elseif($v19){
            'Explicit same-bank HD Combined Generator V19 Host/Guest only; original Station, Industry, Storage, Host Fleet, Jetpack, tracked robots and exact gas generator terms. Host owns paid generator, gas pipe and power cable; Guest is read-only and requires current authenticated matching two-link topology proof. No Solo, old profile or far movement.'
        }elseif($v17){
            'Mandatory original same-bank HD Combined V17 Host/Guest only; real selected Station, Industry, Storage, Host Fleet, Jetpack source and tracked originals. Static topology needs current original proof/ACK/Grant. No Solo, old profile or far movement, no generator, no claim of unproven dynamic peer jobs/gear.'
        }elseif($v16){
            'Mandatory same-bank HD V16 Compact Extended Host/Guest only; real original Normal Base, HD tree geometry and on-foot configured tools. Both current scene reads must pass native quarantine. No Solo, Fleet, Industry, Storage Power, paid Station, Jetpack or Sandbox.'
        }elseif($v15){
            'Mandatory V15 Compact Extended Host/Guest only; real original non-HD industry topology. No Solo fallback, HD Station, Storage Power or Jetpack. A guest remains gated until actual current physical scene/ACK/Grant proof.'
        }else{'Genuine Compact Extended Host/Guest and separate Solo routes, original non-HD nature, no HD Station or Industry/Storage capability.'}
        $roleSlotRead=if($v15 -or $v16 -or $v17){
            "Only Host has a private .$hostExtension role file. Continue Host with the intended scope (and actual HostIPv4 for Trusted-LAN hosting); -ContinueRole solo is not valid. Guest has no local save owner."
        }else{
            'Solo and Host use distinct private role files, .forest-globe-compact-extended-checkpoint and .forest-globe-compact-extended-host-checkpoint. When both actually exist, omit -ContinueRole to choose the role in the native Continue menu, or explicitly use -ContinueRole solo or host with the intended scope (and actual HostIPv4 for Trusted-LAN hosting).'
        }
        Write-Utf8 (Join-Path $stage 'START-HERE.txt') @"
EISPLANET | ForestSurfaceV1 local/Trusted-LAN candidate | Windows x64 | $version
Selected profile: $CandidateProfile | $commit
Guest equipment: $GuestEquipment | V11 Host breath: $($networkProfile.host_breath_v11) | V13 Host tools: $($networkProfile.host_tools_v13) | V6 Host Fleet: $($networkProfile.host_fleet_v6)

Start-ForestCandidate.cmd starts the exact LocalOnly network scope by default. $roleIntro
For explicit Trusted-LAN testing on two computers with the same package:
$(if(!$localSplit){'Trusted LAN: run Start-ForestCandidate.ps1 with -NetworkScope trusted-lan and the actual private HostIPv4 on the Host; Guest uses the same scope.'}else{'Local split only: do not supply a network scope, HostIPv4, port or invitation. Select local split in the game and assign the second controller.'})
$(if($v16){'Optional -HdRemoteMovement on the explicit HD V16 launcher defaults OFF. Add it on the Host and matching Guest for the independent verified on-foot movement candidate. Host remains the sole authority: far movement is not far heat, paid shop or far spawn/rejoin. Same private Host slot and world profile.'})
$(if(!$localSplit){'Choose Host/Join in the fieldbook. Host creates its actual private invitation only after the real session starts; launcher displays the path, NEVER the token. Transfer privately; no public port or interface discovery.'}else{'One private local split save, no external invitation or network listener.'})
$(if($robotPower){'E288: player vehicles require no battery/tank; only robots consume power. This candidate uses a distinct private Host slot, never a charged-world slot. Guests have no local save owner.'})
$(if($v19){'E289: -PlanetSize small, medium or large selects the actual immutable new-world recipe before owner construction. Host chooses its size; Join selection follows the authenticated matching Host invitation. Each size/role has a separate private slot. No import or migration.'})
$roleSlotRead Reuse this exact verified package and package ID for cold Continue; repacking the same source intentionally creates a different private candidate directory.
Do not launch eisplanet.exe directly or use a legacy slot. No package upload, install or release; optional offline inventory/hash verification: pwsh -File Verify-ForestCandidate.ps1 -Directory .
Real first start/save/Continue/Guest/Rejoin, accepted tool receipts, $(if(!$v16){'selected Fleet receipts, '})$(if($v16){'same-bank HD Base/tree contact and delayed/revoked physical activation, V16 profile and save isolation, '})$(if($v15){'original industry topology, delayed/revoked current proof, V15 profile and save isolation, '})$(if($v17){'same original combined HD Station/Industry/Fleet/Tracks/Jetpack source, real current static topology ACK/Grant and revocation, actual selected Host-only ownership and checkpoint isolation, '})$(if($v19){'V19 real paid dual-link generator and gas stock/production, authenticated Host/Gast topology and per-size Continue/Rejoin, '})visual/audio/input and two-PC/performance checks remain separate and have NOT run.
"@
    }else{
    Write-Utf8 (Join-Path $stage 'START-HERE.txt') @"
EISPLANET | ForestSurfaceV1 local candidate | Windows x64 | $version
Selected profile: $CandidateProfile | $commit

Use Start-ForestCandidate.cmd (local Windows PowerShell, no execution-policy changes).
This deliberately selects the $profileRole route with locked original assets and a dedicated private $extension slot under your current user home. Different candidate profiles and packages never share their slot.
$(if($jetpack){'V7 Jetpack is bought in the actual workbench after the first real tool. Hold jump after takeoff; the actual reserve meter reports paid remaining seconds. No network mode or previous save migration.'})
$(if($tracks){'This distinct tracked robot profile additionally selects the exact original ten-shoe support source and its own private slot. No prior V7 or flat-support fallback.'})
$(if($robotPower){'E288: player vehicles have no charge/tank requirements; only autonomous robots consume power. The robot-only-power Solo slot is new and cannot open or migrate a charged-world slot.'})
$(if($generator){'This distinct generator candidate selects the exact original gas-to-storage model and frozen terms. Its private slot follows the sealed world rule; no old Tracks save migration. Actual paid dual-link placement and positive consumption/production remain separate native acceptance.'})
Do not launch eisplanet.exe directly: this internal candidate executable also contains developer routes. No developer-mode options are offered by the packaged launcher.
No existing player data, legacy mode migration, LAN/Guest feature claim, upload, update or public release.
Optional offline inventory/hash verification: pwsh -File Verify-ForestCandidate.ps1 -Directory .
Real first start/Continue/checkpoint, vehicle/tool/industry progress, audio, GPU, input and two-machine acceptance remain separate; this package has NOT run any of those checks.
"@
    }
    Assert-Source $repo $commit
    $files=@(foreach($f in (Get-ChildItem -LiteralPath $stage -File -Recurse -Force|Sort-Object FullName -CaseSensitive)){
        Assert-NoReparse $f.FullName
        [ordered]@{path=[IO.Path]::GetRelativePath($stage,$f.FullName).Replace('\','/');bytes=$f.Length;sha256=(Get-Sha $f.FullName)}
    })
    $manifest=[ordered]@{schema='eisplanet.forest-candidate/v1';project='Eisplanet';version=$version;commit=$commit;package_id=$id;
        candidate_profile=$CandidateProfile;world_family='ForestSurfaceV1';target=$triple;profile='release';cargo_target_kind='example';
        cargo_target='forest_planet_global_play';source_lock_sha256=$lockHash;source_clean_verified=$true;locked=$true;offline=!$AllowDependencyFetch;
        default_features=$true;job_count=$Jobs;built_utc=$started.ToString('o');cargo=($cargoVersion -join "`n");rustc=($rustVersion -join "`n");
        executable_sha256=$exeHash;native_imports=$imports;dependency_notices=$licenseCount;asset_manifest_sha256=(Get-Sha $assetManifest);
        native_gameplay_proof=$false;visual_audio_performance_proof=$false;release_approved=$false;files=$files}
    if($network){$manifest['network']=$networkProfile}
    if($jetpack){$manifest['jetpack']=$jetpackProfile}
    if($tracks){$manifest['robot_tracks']=$tracksProfile}
    if($generatorAssets){$manifest['gas_generator']=$generatorProfile}
    if($robotPower){$manifest['robot_only_power']=$robotPowerProfile}
    Write-Utf8 (Join-Path $stage 'manifest.json') ($manifest|ConvertTo-Json -Depth 10)
    & (Join-Path $stage 'Verify-ForestCandidate.ps1') -Directory $stage
    Assert-Source $repo $commit
    if($Archive){
        [IO.Compression.ZipFile]::CreateFromDirectory($stage,$archiveTmp,[IO.Compression.CompressionLevel]::Optimal,$false)
        Assert-Archive $archiveTmp (Join-Path $stage 'manifest.json')
    }
    # Unique immutable local publication only. No overwrite, latest pointer,
    # installation, old package removal, runtime launch or upload.
    [IO.Directory]::Move($stage,$final)
    if($Archive){[IO.File]::Move($archiveTmp,$archiveFinal);Write-Host "Verified candidate ZIP: $archiveFinal SHA256=$(Get-Sha $archiveFinal)"}
    Write-Host "Verified local Forest candidate (NOT gameplay/release approved): $final"
}finally{
    try {
    if(Test-Path -LiteralPath $stage){
        $resolved=[IO.Path]::GetFullPath($stage);$expected=[IO.Path]::GetFullPath((Join-Path $out ".e271-candidate-$nonce"))
        if($resolved -eq $expected -and [IO.Path]::GetDirectoryName($resolved) -eq $out){
            Assert-NoReparse $resolved
            foreach($item in (Get-ChildItem -LiteralPath $resolved -Force -Recurse)){if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Unsafe redirected temporary candidate retained; not recursively removed.'}}
            [IO.Directory]::Delete($resolved,$true)
        }
    }
    if(Test-Path -LiteralPath $archiveTmp -PathType Leaf){Assert-NoReparse $archiveTmp;[IO.File]::Delete($archiveTmp)}
    }finally{if($lock){$lock.Dispose()};Pop-Location}
}
