# Windows PowerShell 5.1+; explicit candidate launcher only, local by default.
[CmdletBinding()]param(
    [ValidateSet('local','trusted-lan')][string]$NetworkScope='local',
    [string]$HostIPv4,
    [ValidateSet('solo','host')][string]$ContinueRole,
    [switch]$VisualEffectsCandidate,
    [switch]$HdRemoteMovement,
    [ValidateSet('small','medium','large')][string]$PlanetSize='medium'
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
function No-Reparse([string]$Path) {
    $p=[IO.Path]::GetFullPath($Path)
    while($p){
        if(Test-Path -LiteralPath $p){
            $item=Get-Item -LiteralPath $p -Force
            if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Redirected candidate path refused: $p"}
        }
        $p=[IO.Path]::GetDirectoryName($p)
    }
}
function Read-SmallJson([string]$Path,[long]$Limit) {
    No-Reparse $Path
    $item=Get-Item -LiteralPath $Path
    if($item.PSIsContainer -or $item.Length -lt 1 -or $item.Length -gt $Limit){throw "Invalid candidate metadata: $Path"}
    [IO.File]::ReadAllText($Path,[Text.Encoding]::UTF8)|ConvertFrom-Json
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
try {
    $root=[IO.Path]::GetFullPath($PSScriptRoot)
    No-Reparse $root
    $profilePath=Join-Path $root 'candidate-profile.json'
    $descriptor=Read-SmallJson $profilePath 65536
    $manifest=Read-SmallJson (Join-Path $root 'manifest.json') (64MB)
    $commit=[string]$descriptor.source_commit
    $id=[string]$descriptor.package_id
    $selected=[string]$descriptor.profile
    $generator=$selected -ceq 'CompactCombinedStationJetpackTracksGeneratorHd'
    $tracks=$generator -or $selected -ceq 'CompactCombinedStationJetpackTracksHd'
    $v15=$selected -ceq 'CompactExtendedIndustryV15'
    $v16=$selected -ceq 'CompactExtendedHdNetworkV16'
    $localSplit=$selected -ceq 'CompactExtendedHdCombinedLocalSplit'
$v19=$localSplit -or $selected -ceq 'CompactExtendedHdCombinedGeneratorV19'
    $v17=$v19 -or $selected -ceq 'CompactExtendedHdCombinedV17'
    if($localSplit -and ($NetworkScope -cne 'local' -or $PSBoundParameters.ContainsKey('HostIPv4') -or $ContinueRole -ceq 'solo')){throw 'Local split has no remote listener/invitation or Solo role.'}
    $generatorAssets=$generator -or $v19
    if($PSBoundParameters.ContainsKey('HdRemoteMovement') -and !$v16){throw 'Independent HD movement requires the selected HD V16 network candidate.'}
    $network=$v15 -or $v16 -or $v17 -or $selected -ceq 'CompactExtendedNetwork'
    $hostExtension=if($localSplit){'forest-globe-compact-extended-host-hd-combined-local-split-checkpoint'}elseif($v19){'forest-globe-compact-extended-host-hd-combined-generator-v19-checkpoint'}elseif($v17){'forest-globe-compact-extended-host-hd-combined-v17-checkpoint'}elseif($v16){'forest-globe-compact-extended-host-hd-v16-checkpoint'}elseif($v15){'forest-globe-compact-extended-host-v15-checkpoint'}else{'forest-globe-compact-extended-host-checkpoint'}
    if($descriptor.schema -cne 'eisplanet.forest-candidate-profile/v1' -or $manifest.schema -cne 'eisplanet.forest-candidate/v1' -or
       $commit -cnotmatch '^(?:[a-f0-9]{40}|[a-f0-9]{64})$' -or $manifest.commit -cne $commit -or
       $selected -cnotin @('NormalStationHd','CompactStationHd','CombinedStationHd','CompactCombinedStationHd','CompactExtendedNetwork','CompactExtendedIndustryV15','CompactExtendedHdNetworkV16','CompactExtendedHdCombinedV17','CompactExtendedHdCombinedGeneratorV19','CompactExtendedHdCombinedLocalSplit','CombinedStationJetpackHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd') -or $manifest.candidate_profile -cne $selected -or
       $id -cnotmatch '^ForestCandidate-[a-f0-9]{12}-(NormalStationHd|CompactStationHd|CombinedStationHd|CompactCombinedStationHd|CompactExtendedNetwork|CompactExtendedIndustryV15|CompactExtendedHdNetworkV16|CompactExtendedHdCombinedV17|CompactExtendedHdCombinedGeneratorV19|CompactExtendedHdCombinedLocalSplit|CombinedStationJetpackHd|CompactCombinedStationJetpackHd|CompactCombinedStationJetpackTracksHd|CompactCombinedStationJetpackTracksGeneratorHd)-[a-f0-9]{12}$' -or
       !$id.StartsWith(('ForestCandidate-'+$commit.Substring(0,12)+'-'+$selected+'-'),[StringComparison]::Ordinal) -or
       $manifest.package_id -cne $id -or $descriptor.release_approved -ne $false -or $manifest.release_approved -ne $false -or
       $descriptor.solo_only -ne (!$network) -or $descriptor.entrypoint -cne 'eisplanet.exe' -or $descriptor.asset_root -cne 'runtime-assets'){
        throw 'Invalid or non-local Forest candidate profile.'
    }
    # Bind the actual package inventory and exact balancing flag before
    # looking up any private save, including Continue.
    $balancePath=Join-Path $root 'runtime-assets/balancing.toml'
    No-Reparse $balancePath
    $balanceFile=Get-Item -LiteralPath $balancePath -Force
    if($balanceFile.PSIsContainer -or $balanceFile.Length -lt 1 -or $balanceFile.Length -gt 2MB){throw 'Invalid sealed fleet configuration file.'}
    $balanceSha=(Get-FileHash -LiteralPath $balancePath -Algorithm SHA256).Hash.ToLowerInvariant()
    $balanceRows=@($manifest.files|Where-Object {$_.path -ceq 'runtime-assets/balancing.toml'})
    $balanceSourceManifest=Join-Path $root 'runtime-assets/forest/asset-manifest.json'
    $balanceMeta=Read-SmallJson $balanceSourceManifest (16MB)
    $balanceSource=$balanceMeta.files.PSObject.Properties['assets/balancing.toml']
    if($balanceRows.Count -ne 1 -or $balanceRows[0].bytes -ne $balanceFile.Length -or $balanceRows[0].sha256 -cne $balanceSha -or
       (Get-FileHash -LiteralPath $balanceSourceManifest -Algorithm SHA256).Hash.ToLowerInvariant() -cne $manifest.asset_manifest_sha256 -or
       $balanceMeta.source_commit -cne $commit -or $null -eq $balanceSource -or $balanceSource.Value.path -cne 'balancing.toml' -or
       $balanceSource.Value.sha256 -cne $balanceSha -or $balanceSource.Value.bytes -ne $balanceFile.Length){throw 'Actual fleet configuration differs from sealed package/source inventory.'}
    $balanceText=[IO.File]::ReadAllText($balancePath,[Text.Encoding]::UTF8)
    $robotPower=Read-RobotPower $balanceText
    if($v19){
        if(!$robotPower){throw 'V19 requires the actual E288 robot-only power source.'}
        Assert-SelectedSizeTable $balanceText
    }
    # The source/runtime digest above already seals this new optional world
    # recipe, including all three typed sizes. Historical packages without
    # the explicit table keep their previous exact slot and environment.
    $sizeHeaders=@([regex]::Matches($balanceText,'(?m)^\s*\[waldplanet_sizes(?:\.(small|medium|large))?\]\s*(?:#.*)?$'))
    $sizeEnabled=$sizeHeaders.Count -gt 0
    if($sizeEnabled){
        if(!$robotPower -or $sizeHeaders.Count -ne 4 -or
           @($sizeHeaders|ForEach-Object {$_.Groups[1].Value}|Sort-Object -Unique).Count -ne 4){
            throw 'Invalid sealed E289 planet-size profile table.'
        }
    }elseif($PSBoundParameters.ContainsKey('PlanetSize')){throw 'This archived candidate predates selectable planet sizes.'}
    if($PlanetSize -cnotin @('small','medium','large')){throw 'Use the exact planet size name.'}

    $robotPowerSlotKey=if($localSplit){'FOREST_BOOK_COMPACT_LOCAL_SPLIT_SLOT'}elseif($v19){'FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT'}elseif($v17){'FOREST_BOOK_COMPACT_ROBOT_POWER_V17_HOST_SLOT'}else{'FOREST_BOOK_COMPACT_ROBOT_POWER_SOLO_SLOT'}
    $dRobot=@($descriptor.PSObject.Properties.Name) -ccontains 'robot_only_power'
    $mRobot=@($manifest.PSObject.Properties.Name) -ccontains 'robot_only_power'
    if($robotPower){
        if((!$generator -and !$v17) -or !$dRobot -or !$mRobot){throw 'E288 fleet configuration needs its matching sealed Generator Solo or combined HD V17/V19 capability.'}
        foreach($row in @($descriptor.robot_only_power,$manifest.robot_only_power)){
            if($null -eq $row){throw 'Missing sealed E288 role selection.'}
            $keys=@($row.PSObject.Properties.Name)
            if($keys.Count -ne 2 -or @($keys|Where-Object {$_ -cnotin @('energy_free_players','slot_key')}).Count -or
               $row.energy_free_players -isnot [bool] -or !$row.energy_free_players -or $row.slot_key -cne $robotPowerSlotKey){
                throw 'E288 sealed fleet rule/private role slot differs.'
            }
        }
    }elseif($dRobot -or $mRobot){throw 'Archived charged profile cannot claim E288 role selection.'}
    $v17SlotKey=if($robotPower){$robotPowerSlotKey}else{'FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT'}
    # Optional capabilities originate only in the sealed descriptor, never
    # inherited environment. Actual local/LAN scope, own bind address and
    # an explicit supported HD V16 movement request can be chosen at launch;
    # none changes its immutable owner/world terms.
    if($network){
        $cap=$descriptor.network;$manifestCap=$manifest.network
        if($null -eq $cap -or $null -eq $manifestCap -or $descriptor.solo_only -isnot [bool] -or
            $cap.host_checkpoint_extension -cne $hostExtension -or
            $cap.guest_equipment -cnotin @('None','V9','V10') -or $cap.industry -ne ($v15 -or $v17)){throw 'Invalid Compact Extended candidate capability descriptor.'}
        foreach($key in @('host_breath_v11','host_tools_v13','host_fleet_v6','industry')){
            if($cap.$key -isnot [bool] -or $manifestCap.$key -isnot [bool] -or $cap.$key -ne $manifestCap.$key){throw 'Candidate network capabilities differ.'}
        }
        if($manifestCap.host_checkpoint_extension -cne $cap.host_checkpoint_extension -or $manifestCap.guest_equipment -cne $cap.guest_equipment){
            throw 'Candidate network role/offer descriptor differs.'}
        $expectedCaps=@('host_checkpoint_extension','guest_equipment','host_breath_v11','host_tools_v13','host_fleet_v6','industry')
        if($v15){$expectedCaps+='industry_topology_v15'}
        if($v16){$expectedCaps+='hd_network_v16'}
        if($v17){$expectedCaps+=@('hd_combined_v17','host_slot_key','station','storage_power','jetpack_source','robot_track_recipe','topology_scope')}
        if($v19){$expectedCaps+='hd_generator_v19'}
        if($localSplit){$expectedCaps+='local_split'}
        $capRemote=@($cap.PSObject.Properties.Name) -ccontains 'hd_remote_movement_supported'
        $manifestRemote=@($manifestCap.PSObject.Properties.Name) -ccontains 'hd_remote_movement_supported'
        if($capRemote -or $manifestRemote){
            if(!$v16 -or !$capRemote -or !$manifestRemote -or $cap.hd_remote_movement_supported -isnot [bool] -or !$cap.hd_remote_movement_supported -or
                $manifestCap.hd_remote_movement_supported -isnot [bool] -or !$manifestCap.hd_remote_movement_supported){
                throw 'Independent HD movement support requires the exact matching sealed V16 capability.'
            }
            $expectedCaps+='hd_remote_movement_supported'
        }
        # Already shipped V16 descriptors without this marker remain near
        # only; they cannot acquire a supported option by an env override.
        if($HdRemoteMovement -and !$capRemote){throw 'This HD V16 package predates the sealed independent movement capability.'}
        foreach($row in @($cap,$manifestCap)){
            $actualCaps=@($row.PSObject.Properties.Name)
            if($actualCaps.Count -ne $expectedCaps.Count -or @($actualCaps|Where-Object {$_ -cnotin $expectedCaps}).Count){
                throw 'Unknown or missing sealed network capability key.'
            }
        }
        $capV15=@($cap.PSObject.Properties.Name) -ccontains 'industry_topology_v15'
        $manifestV15=@($manifestCap.PSObject.Properties.Name) -ccontains 'industry_topology_v15'
        if($v15){
            if(!$capV15 -or !$manifestV15 -or $cap.industry_topology_v15 -isnot [bool] -or !$cap.industry_topology_v15 -or
                $manifestCap.industry_topology_v15 -isnot [bool] -or !$manifestCap.industry_topology_v15){
                throw 'Mandatory V15 physical topology capability descriptor missing or different.'
            }
            if($ContinueRole -ceq 'solo'){throw 'Mandatory V15 has only an explicit Host Continue slot; no Solo fallback.'}
        }elseif($capV15 -or $manifestV15){throw 'V15 capability requires its exact selected network profile.'}
        if($v16){
            if($cap.hd_network_v16 -isnot [bool] -or !$cap.hd_network_v16 -or
                $manifestCap.hd_network_v16 -isnot [bool] -or !$manifestCap.hd_network_v16 -or
                $cap.guest_equipment -cne 'V10' -or $cap.host_fleet_v6 -or $cap.industry){
                throw 'HD V16 requires same-bank on-foot configured V10 and no Fleet or Industry.'
            }
            if($ContinueRole -ceq 'solo'){throw 'Selected HD V16 has only an explicit Host Continue slot; no Solo fallback.'}
        }
        if($v17){
            foreach($row in @($cap,$manifestCap)){
                foreach($key in @('hd_combined_v17','station','storage_power','jetpack_source')){
                    if($row.$key -isnot [bool] -or !$row.$key){throw 'V17 exact immutable combined capability missing.'}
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
            if($ContinueRole -ceq 'solo'){throw 'Selected HD Combined V17/V19 has only a private Host slot; no Solo fallback.'}
        }
        if($NetworkScope -cnotin @('local','trusted-lan') -or ($ContinueRole -and $ContinueRole -cnotin @('solo','host'))){throw 'Use exact candidate network scope/continue role.'}
        if($PSBoundParameters.ContainsKey('HostIPv4')){
            # Never enumerate interfaces or accept DNS, wildcard, public or
            # abbreviated address notation. Actual native bind checks remain.
            if($NetworkScope -cne 'trusted-lan' -or $HostIPv4 -cnotmatch '^(?:0|[1-9][0-9]{0,2})(?:\.(?:0|[1-9][0-9]{0,2})){3}$'){
                throw 'An explicit Host IPv4 is only valid for Trusted LAN (RFC1918).'}
            [Net.IPAddress]$ip=$null
            if(![Net.IPAddress]::TryParse($HostIPv4,[ref]$ip) -or $ip.AddressFamily -ne [Net.Sockets.AddressFamily]::InterNetwork -or $ip.ToString() -cne $HostIPv4){throw 'Invalid explicit private Host IPv4.'}
            $octets=$ip.GetAddressBytes()
            if(!($octets[0] -eq 10 -or ($octets[0] -eq 172 -and $octets[1] -ge 16 -and $octets[1] -le 31) -or ($octets[0] -eq 192 -and $octets[1] -eq 168))){throw 'Trusted LAN requires exact RFC1918 IPv4.'}
        }
    }else{
        if(@($descriptor.PSObject.Properties.Name) -ccontains 'network' -or @($manifest.PSObject.Properties.Name) -ccontains 'network'){
            throw 'Network capability descriptor requires an explicit network candidate.'
        }
        if($PSBoundParameters.ContainsKey('NetworkScope') -or $PSBoundParameters.ContainsKey('HostIPv4') -or $PSBoundParameters.ContainsKey('ContinueRole')){
            throw 'Network arguments require an explicit Compact Extended network candidate.'
        }
    }
    $compact=$selected -cin @('CompactStationHd','CompactCombinedStationHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')
    $jetpack=$selected -cin @('CombinedStationJetpackHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')
    $combined=$selected -cin @('CombinedStationHd','CompactCombinedStationHd','CombinedStationJetpackHd','CompactCombinedStationJetpackHd','CompactCombinedStationJetpackTracksHd','CompactCombinedStationJetpackTracksGeneratorHd')
    $jetpackAssets=$jetpack -or $v17
    $tracksAssets=$tracks -or $v17
    $extension=if($v15 -or $v16 -or $v17){$hostExtension}elseif($compact -or $network){'forest-globe-compact-extended-checkpoint'}else{'forest-globe-checkpoint'}
    # The combined owner has a separate exact schema/profile and slot binding.
    # Do not resolve an earlier V5 key even when the file extension is shared.
    $slotKey=if($robotPower){$robotPowerSlotKey}elseif($v17){'FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT'}elseif($v16){'FOREST_BOOK_COMPACT_HD_V16_HOST_SLOT'}elseif($v15){'FOREST_BOOK_COMPACT_INDUSTRY_V15_HOST_SLOT'}elseif($generator){'FOREST_BOOK_COMPACT_JETPACK_TRACKS_GENERATOR_SOLO_SLOT'}elseif($tracks){'FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT'}elseif($jetpack){if($compact){'FOREST_BOOK_COMPACT_JETPACK_SOLO_SLOT'}else{'FOREST_BOOK_JETPACK_SOLO_SLOT'}}elseif($network){'FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT'}elseif($combined){
        if($compact){'FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT'}else{'FOREST_BOOK_COMBINED_STATION_SOLO_SLOT'}
    }elseif($compact){'FOREST_BOOK_COMPACT_STATION_SOLO_SLOT'}else{'FOREST_BOOK_NORMAL_STATION_SOLO_SLOT'}
    if($descriptor.checkpoint_extension -cne $extension){throw 'Candidate save extension/profile mismatch.'}
    $dJetpack=@($descriptor.PSObject.Properties.Name) -ccontains 'jetpack'
    $mJetpack=@($manifest.PSObject.Properties.Name) -ccontains 'jetpack'
    if($jetpack){
        if(!$dJetpack -or !$mJetpack -or $null -eq $descriptor.jetpack -or $null -eq $manifest.jetpack){throw 'Explicit V7 Jetpack capability descriptor missing.'}
        foreach($v in @($descriptor.jetpack,$manifest.jetpack)){
            if(($v.schema -isnot [int] -and $v.schema -isnot [long]) -or $v.schema -ne 7 -or $v.local_only -isnot [bool] -or !$v.local_only -or
                $v.slot_key -cne $slotKey){throw 'Explicit V7 Jetpack schema/private local slot differs.'}}
    }elseif($dJetpack -or $mJetpack){throw 'V7 Jetpack capability requires its exact selected profile.'}
    $dTracks=@($descriptor.PSObject.Properties.Name) -ccontains 'robot_tracks'
    $mTracks=@($manifest.PSObject.Properties.Name) -ccontains 'robot_tracks'
    if($tracks){
        if(!$dTracks -or !$mTracks -or $null -eq $descriptor.robot_tracks -or $null -eq $manifest.robot_tracks){throw 'Explicit original robot track capability missing.'}
        foreach($v in @($descriptor.robot_tracks,$manifest.robot_tracks)){
            $keys=@($v.PSObject.Properties.Name)
            if($keys.Count -ne 3 -or @($keys|Where-Object {$_ -cnotin @('recipe','local_only','slot_key')}).Count -or
                $v.recipe -cne 'forest-original-tracked-robot-support-v1' -or $v.local_only -isnot [bool] -or !$v.local_only -or
                $v.slot_key -cne $slotKey){throw 'Selected original robot track recipe/private Solo slot differs.'}
        }
    }elseif($dTracks -or $mTracks){throw 'Original robot track capability requires its exact selected profile.'}
    $dGenerator=@($descriptor.PSObject.Properties.Name) -ccontains 'gas_generator'
    $mGenerator=@($manifest.PSObject.Properties.Name) -ccontains 'gas_generator'
    if($generatorAssets){
        $generatorSlot=if($v19){$robotPowerSlotKey}else{$slotKey}
        if(!$dGenerator -or !$mGenerator -or $null -eq $descriptor.gas_generator -or $null -eq $manifest.gas_generator){throw 'Explicit original generator capability missing.'}
        foreach($v in @($descriptor.gas_generator,$manifest.gas_generator)){
            $keys=@($v.PSObject.Properties.Name)
            if($keys.Count -ne 3 -or @($keys|Where-Object {$_ -cnotin @('recipe','local_only','slot_key')}).Count -or
                $v.recipe -cne 'forest-stationary-gas-electric-v1' -or $v.local_only -isnot [bool] -or $v.local_only -ne (!$v19) -or
                $v.slot_key -cne $generatorSlot){throw 'Selected original generator recipe/private role slot differs.'}
        }
    }elseif($dGenerator -or $mGenerator){throw 'Original generator capability requires its exact selected profile.'}
    $row=@($manifest.files|Where-Object {$_.path -ceq 'candidate-profile.json'})
    if($row.Count -ne 1 -or $row[0].bytes -ne (Get-Item -LiteralPath $profilePath).Length -or
       $row[0].sha256 -cne (Get-FileHash -LiteralPath $profilePath -Algorithm SHA256).Hash.ToLowerInvariant()){
        throw 'Candidate profile differs from package inventory.'
    }
    $exe=Join-Path $root 'eisplanet.exe';$assets=Join-Path $root 'runtime-assets'
    foreach($p in @($exe,(Join-Path $assets 'forest/asset-manifest.json'))){
        No-Reparse $p
        if(!(Test-Path -LiteralPath $p -PathType Leaf)){throw "Candidate file missing: $p"}
    }
    # All selected candidates have the separate two original supply PCM
    # inputs. No generated idle loop or asset fallback on launch.
    foreach($pin in @(@{path='audio/world/charge.wav';bytes=144044},@{path='audio/world/gas.wav';bytes=115244})){
        $p=Join-Path $assets $pin.path;No-Reparse $p
        if(!(Test-Path -LiteralPath $p -PathType Leaf) -or (Get-Item -LiteralPath $p).Length -ne $pin.bytes){throw "Required original supply PCM missing or invalid: $($pin.path)"}
    }
    if($v16 -or $v17){
        $assetMeta=Read-SmallJson (Join-Path $assets 'forest/asset-manifest.json') (16MB)
        $base=Join-Path $assets 'forest/claude/infrastructure/base/models/homebase_lod0.glb'
        No-Reparse $base
        if($assetMeta.nature_profile -cne 'owner-hd-candidate' -or $assetMeta.tree_source_commit -cne '0f0f728d541ad001b0a14cc68d0cc58eb628e73f' -or
            !(Test-Path -LiteralPath $base -PathType Leaf) -or (Get-Item -LiteralPath $base).Length -lt 1){
            throw 'Selected HD network requires the exact original HD bank and Base; no ordinary fallback.'
        }
    }
    if($v15 -or $v17){
        # Startup existence only; the separate offline verifier checks the
        # exact Git/source/runtime bytes and GLB/notice closure.
        foreach($relative in @('models/supply/speicher.glb','models/supply/solarzelle.glb','models/supply/gasfeld.glb',
            'models/supply/gasanschluss.glb','models/supply/pipeline.glb','models/supply/pipe.glb','models/supply/coupling.glb',
            'models/supply/pipe_support.glb','models/bots/kleiner_roboter.glb','models/bots/grosser_roboter.glb',
            'materials/trims/common/base_color.png','materials/trims/common/orm.png','materials/trims/common/normal.png',
            'materials/trims/tech/base_color.png','materials/trims/tech/orm.png','materials/trims/tech/normal.png',
            'materials/trims/tech/emissive.png','audio/world/robot_small.wav','audio/world/robot_large.wav')){
            $p=Join-Path $assets $relative;No-Reparse $p
            if(!(Test-Path -LiteralPath $p -PathType Leaf) -or (Get-Item -LiteralPath $p).Length -lt 1){
                throw "Required original network industry input missing: $relative"
            }
        }
    }
    if($jetpackAssets){
        foreach($relative in @('ui/catalog/jetpack.png','audio/world/jetpack_ignite.wav','audio/world/jetpack_thrust.wav','audio/world/jetpack_cool.wav',
            'forest/claude/infrastructure/equipment/jetpack_lod0.glb','forest/claude/infrastructure/equipment/jetpack_lod1.glb','forest/claude/infrastructure/equipment/jetpack_lod2.glb')){
            $p=Join-Path $assets $relative;No-Reparse $p
            if(!(Test-Path -LiteralPath $p -PathType Leaf) -or (Get-Item -LiteralPath $p).Length -lt 1){throw "Required original V7 Jetpack input missing: $relative"}
        }
    }
    if($tracksAssets){
        # The complete immutable source/GLB closure is checked offline; the
        # actual selected native source verifies the original bytes + shoes.
        foreach($pin in @(@{path='models/bots/kleiner_roboter.glb';bytes=400220},@{path='models/bots/grosser_roboter.glb';bytes=588820})){
            $p=Join-Path $assets $pin.path;No-Reparse $p
            if(!(Test-Path -LiteralPath $p -PathType Leaf) -or (Get-Item -LiteralPath $p).Length -ne $pin.bytes){throw "Required original tracked robot model missing or invalid: $($pin.path)"}
        }
    }
    if($v17){
        $assetMeta=Read-SmallJson (Join-Path $assets 'forest/asset-manifest.json') (16MB)
        if($assetMeta.source_commit -cne $commit -or $assetMeta.nature_profile -cne 'owner-hd-candidate' -or
            $assetMeta.tree_source_commit -cne '0f0f728d541ad001b0a14cc68d0cc58eb628e73f' -or
            (Get-FileHash -LiteralPath (Join-Path $assets 'forest/asset-manifest.json') -Algorithm SHA256).Hash.ToLowerInvariant() -cne $manifest.asset_manifest_sha256){
            throw 'V17/V19 selected original asset manifest/profile differs.'
        }
        if(!$v19 -and (@($assetMeta.PSObject.Properties.Name) -ccontains 'generator_profile' -or
            @($assetMeta.files.PSObject.Properties.Name) -ccontains 'assets/models/supply/gasgenerator.glb' -or
            @($assetMeta.files.PSObject.Properties.Name) -ccontains 'assets/forest-gas-generator.toml')){
            throw 'Archived solar-only V17 cannot select original generator assets.'
        }
        foreach($pin in @(@{path='forest/claude/infrastructure/equipment/jetpack_lod0.glb';blob='4a8ff7f8e7066e921b25209c3c022befedbadeed';bytes=299648},
        @{path='forest/claude/infrastructure/equipment/jetpack_lod1.glb';blob='7c66579632a1d73793fc72e4c83d9e89e0fbe0cc';bytes=176172},
        @{path='forest/claude/infrastructure/equipment/jetpack_lod2.glb';blob='3eac614b7c305f68b224e50fdd6e89daeb03d52f';bytes=110240},
        @{path='ui/catalog/jetpack.png';blob='c9a09a2ad31a0c9ae1b9119b660f30b095592c51';bytes=18887},
        @{path='audio/world/jetpack_ignite.wav';blob='3d3cbd0387d836d4811d37f016660fb2542eae69';bytes=30764},
        @{path='audio/world/jetpack_thrust.wav';blob='3e33dc17281ded2d8042858568f608e93025dbd8';bytes=134444},
        @{path='audio/world/jetpack_cool.wav';blob='fb4f1ebc4cd0b9c3fed571b241766cd88a738056';bytes=16844})){
            $source=if($pin.path.StartsWith('forest/claude/')){'art/claude-cozy/'+$pin.path.Substring('forest/claude/'.Length)}else{'assets/'+$pin.path}
            $prop=$assetMeta.files.PSObject.Properties[$source]
            if($null -eq $prop){throw "Missing selected V17 Jetpack original: $source"}
            $row=$prop.Value;$p=Join-Path $assets $pin.path;No-Reparse $p
            if($row.path -cne $pin.path -or $row.git_blob -cne $pin.blob -or $row.bytes -ne $pin.bytes -or
                !(Test-Path -LiteralPath $p -PathType Leaf) -or (Get-Item -LiteralPath $p).Length -ne $pin.bytes){
                throw "Selected V17 original Jetpack pin differs: $($pin.path)"
            }
        }
    }
    if($generatorAssets){
        # Only the two original selected inputs: the asset metadata and exact
        # runtime bytes cannot silently select another model or economy recipe.
        $assetMeta=Read-SmallJson (Join-Path $assets 'forest/asset-manifest.json') (16MB)
        if($assetMeta.source_commit -cne $commit -or $assetMeta.nature_profile -cne 'owner-hd-candidate' -or
            $assetMeta.tree_source_commit -cne '0f0f728d541ad001b0a14cc68d0cc58eb628e73f' -or
            $assetMeta.generator_profile -cne 'forest-stationary-gas-electric-v1' -or
            (Get-FileHash -LiteralPath (Join-Path $assets 'forest/asset-manifest.json') -Algorithm SHA256).Hash.ToLowerInvariant() -cne $manifest.asset_manifest_sha256){
            throw 'Selected original generator asset manifest/profile differs.'}
        foreach($pin in @(@{path='models/supply/gasgenerator.glb';blob='4d8b6525841088c7a97a086918f7ccc2dc4b0251';bytes=354184;sha='ef5b62d1c13d90c4ce001e5767ea97581f7961a598176823a42100c5432a0f98'},
                           @{path='forest-gas-generator.toml';blob='316ff3a023bfbbf61d2a5cffebaca6fe404fcd14';bytes=505;sha='7b4a7b8ef4e0cd95b5117c236fa4edb176b81718226ab8ce5a3243ef3c0befff'})){
            $prop=$assetMeta.files.PSObject.Properties['assets/'+$pin.path]
            if($null -eq $prop){throw "Selected original generator source missing: $($pin.path)"}
            $row=$prop.Value;$p=Join-Path $assets $pin.path;No-Reparse $p
            if($row.path -cne $pin.path -or $row.git_blob -cne $pin.blob -or $row.bytes -ne $pin.bytes -or $row.sha256 -cne $pin.sha -or
                !(Test-Path -LiteralPath $p -PathType Leaf) -or (Get-Item -LiteralPath $p).Length -ne $pin.bytes -or
                (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLowerInvariant() -cne $pin.sha){throw "Original generator runtime pin differs: $($pin.path)"}
        }
    }
    if($VisualEffectsCandidate){
        # These are the existing original E176/E235 + water/wet/shimmer
        # inputs required by the actual optional native registrations. The
        # full package hash/URI proof is the separate offline verifier; this
        # cheap startup check only refuses missing/redirected inputs.
        foreach($relative in @('studio/e169/sky.wesl','studio/skybox-probe/painted.wesl','studio/skybox-probe/cloud-relief.png',
            'studio/e176/precip.wesl','studio/e177/frost_edge.png','studio/ambience/ice_storm.wav','studio/ambience/hangar_air.wav',
            'audio/world/motion_reserve.wav','forest_preview/global_ground.wesl','forest_preview/global_water.wesl',
            'forest_preview/global_wet_mirror.wesl','forest_preview/global_heat_shimmer.wesl','shaders/e154_wear_surface.wesl')){
            $p=Join-Path $assets $relative;No-Reparse $p
            if(!(Test-Path -LiteralPath $p -PathType Leaf) -or (Get-Item -LiteralPath $p).Length -lt 1){
                throw "Selected visual candidate original input missing: $relative"}
        }
    }
    # The actual private slot path contract requires a real parent inside
    # USERPROFILE. Separate candidate ID and extension; never scan, migrate,
    # delete or reinterpret earlier personal saves or another package's slot.
    if(!$env:USERPROFILE -or ![IO.Path]::IsPathRooted($env:USERPROFILE)){throw 'Current user home is unavailable.'}
    $homeDir=[IO.Path]::GetFullPath($env:USERPROFILE)
    No-Reparse $homeDir
    if(!(Test-Path -LiteralPath $homeDir -PathType Container)){throw 'Current user home is unavailable.'}
    $saveDir=Join-Path (Join-Path $homeDir 'EisplanetForestCandidates') $id
    No-Reparse $saveDir
    [IO.Directory]::CreateDirectory($saveDir)|Out-Null
    No-Reparse $saveDir
    # One process has one immutable selected world geometry. A deliberate UI
    # size choice returns a bounded exit code; restart the exact same sealed
    # package and switch only the private role path. Never inspect other sizes'
    # files, migrate them or create a world from an old size.
    $pendingJoin=$null
    while($true){
    $roleDir=if($sizeEnabled){Join-Path $saveDir ('planet-'+$PlanetSize)}else{$saveDir}
    No-Reparse $roleDir
    [IO.Directory]::CreateDirectory($roleDir)|Out-Null
    No-Reparse $roleDir
    $joinHandoff=$null
    if($sizeEnabled -and $v17 -and !$localSplit){
        $joinHandoff=Join-Path $roleDir ('join-restart-'+[Guid]::NewGuid().ToString('N')+'.handoff')
        No-Reparse $joinHandoff
        if(Test-Path -LiteralPath $joinHandoff){throw 'Private Guest restart handoff already exists.'}
    }
    # V15, V16 and V17 never resolve or create a Solo slot, even if a historical
    # Compact Extended save happens to exist elsewhere in user-home.
    if(!$v15 -and !$v16 -and !$v17){
        $slot=Join-Path $roleDir ($(if($robotPower){'world-robot-power.'}elseif($generator){'world-tracks-generator.'}elseif($tracks){'world-tracks.'}elseif($network){'solo.'}else{'world.'})+$extension)
        No-Reparse $slot
        if((Test-Path -LiteralPath $slot) -and !(Test-Path -LiteralPath $slot -PathType Leaf)){throw 'Candidate private slot is nonregular.'}
    }
    if($network -and !$pendingJoin){
        $hostSlot=Join-Path $roleDir ($(if($robotPower){'host-robot-power.'}else{'host.'})+$cap.host_checkpoint_extension)
        No-Reparse $hostSlot
        if((Test-Path -LiteralPath $hostSlot) -and !(Test-Path -LiteralPath $hostSlot -PathType Leaf)){throw 'Candidate private Host slot is nonregular.'}
        # Exactly one fresh target per process lifetime, not a discovery or
        # token operation. Only the actual native Host writes with create_new.
        if(!$localSplit){
        $ticketPath=Join-Path $roleDir ('invite-'+[Guid]::NewGuid().ToString('N')+'.forest-join')
        No-Reparse $ticketPath
        if(Test-Path -LiteralPath $ticketPath){throw 'Candidate invitation target already exists; no overwrite.'}
        }
    }
    # Separate local language preference from the save itself. The native
    # fieldbook alone validates/creates this exact private marker, and only
    # after an accepted language action; launcher never writes its contents.
    $languageFile=Join-Path $saveDir 'language.forest-language'
    No-Reparse $languageFile
    if((Test-Path -LiteralPath $languageFile) -and !(Test-Path -LiteralPath $languageFile -PathType Leaf)){throw 'Candidate private language preference is nonregular.'}
    # Separate private real audio preference, never a save or invitation.
    # The actual selected native mixer alone reads/writes accepted settings.
    $audioFile=Join-Path $saveDir 'audio.forest-audio'
    No-Reparse $audioFile
    if((Test-Path -LiteralPath $audioFile) -and !(Test-Path -LiteralPath $audioFile -PathType Leaf)){throw 'Candidate private audio preference is nonregular.'}
    # E293/E294 preferences are package/user-local, shared by this package's
    # three world sizes, and wholly separate from any checkpoint/invitation.
    $displayFile=Join-Path $saveDir 'display.forest-display'
    $controlsFile=Join-Path $saveDir 'controls.forest-controls'
    foreach($pref in @($displayFile,$controlsFile)){
        No-Reparse $pref
        if((Test-Path -LiteralPath $pref) -and !(Test-Path -LiteralPath $pref -PathType Leaf)){throw 'Candidate private display/control preference is nonregular.'}
    }
    # Only mutate the child environment. Remove EVERY inherited FOREST_*
    # development/proof/network/save override, and supply one sealed route.
    $psi=[System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName=$exe;$psi.WorkingDirectory=$root;$psi.Arguments=''
    $psi.UseShellExecute=$false;$psi.CreateNoWindow=$true
    foreach($key in @($psi.EnvironmentVariables.Keys)){
        if($key.StartsWith('FOREST_',[StringComparison]::OrdinalIgnoreCase) -or @('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR') -contains $key){
            $psi.EnvironmentVariables.Remove($key)
        }
    }
    $flags=@{
        FOREST_ASSET_ROOT=$assets;FOREST_FIELDBOOK='1';FOREST_FIELDBOOK_EXTENDED='1';FOREST_FIELDBOOK_NORMAL_WORLD='1';
        FOREST_FIELDBOOK_NORMAL_STATION='1';FOREST_OWNER_TREE_BANK='1';FOREST_FIELDBOOK_CONFIGURED_HEAT='1';FOREST_WEATHER='1';
        FOREST_FIELDBOOK_NORMAL_STATION_COMPACT=$(if($compact){'1'}else{'0'});FOREST_FIELDBOOK_COMPACT_SOLO='0';
        FOREST_FIELDBOOK_NORMAL_STATION_INDUSTRY=$(if($combined){'1'}else{'0'});
        FOREST_FIELDBOOK_INDUSTRY=$(if($combined){'1'}else{'0'});FOREST_FIELDBOOK_STORAGE_POWER=$(if($combined){'1'}else{'0'});
        FOREST_FIELDBOOK_HOST_FLEET='0';
        FOREST_FIELDBOOK_GUEST_ACTION_V8='0';FOREST_FIELDBOOK_GUEST_EQUIPMENT_V9='0';FOREST_FIELDBOOK_GUEST_CONFIGURED_V10='0';
        FOREST_FIELDBOOK_HOST_BREATH_V11='0';FOREST_SESSION_NETWORK_SCOPE='local';FOREST_VISUAL_PROFILE='balanced'
    }
    if($jetpack){$flags['FOREST_FIELDBOOK_JETPACK']='1'}
    if($tracks){$flags['FOREST_FIELDBOOK_ROBOT_TRACKS']='1'}
    if($generator){$flags['FOREST_FIELDBOOK_GAS_GENERATOR']='1'}
    if($robotPower){$flags['FOREST_FIELDBOOK_ROBOT_POWER']='1'}
    if($sizeEnabled){
        $flags['FOREST_PLANET_SIZE']=$PlanetSize
        $flags['FOREST_PLANET_SIZE_RESTART']='1'
        if($joinHandoff){$flags['FOREST_PLANET_JOIN_HANDOFF']=$joinHandoff}
        if($pendingJoin){$flags['FOREST_PLANET_JOIN_FILE']=$pendingJoin}
    }
    if($network){
        $flags['FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK']='1'
        $flags['FOREST_FIELDBOOK_COMPACT_NETWORK']='0'
        $flags['FOREST_FIELDBOOK_NORMAL_WORLD']=$(if($v16 -or $v17){'1'}else{'0'})
        $flags['FOREST_FIELDBOOK_NORMAL_STATION']='0'
        $flags['FOREST_OWNER_TREE_BANK']=$(if($v16 -or $v17){'1'}else{'0'})
        $flags['FOREST_FIELDBOOK_NORMAL_STATION_COMPACT']='0'
        $flags['FOREST_FIELDBOOK_NORMAL_STATION_INDUSTRY']='0'
        $flags['FOREST_FIELDBOOK_INDUSTRY']=$(if($v15 -or $v17){'1'}else{'0'})
        if($v15){$flags['FOREST_FIELDBOOK_INDUSTRY_TOPOLOGY_V15']='1'}
        if($v17){$flags['FOREST_FIELDBOOK_HD_COMBINED_V17']='1'}
        if($v19){$flags['FOREST_FIELDBOOK_HD_COMBINED_GENERATOR']='1'}
        if($localSplit){$flags['FOREST_FIELDBOOK_LOCAL_SPLIT']='1'}
        if($v16){
            $flags['FOREST_FIELDBOOK_HD_NETWORK_V16']='1'
            if($HdRemoteMovement){
                $flags['FOREST_FIELDBOOK_HD_REMOTE_MOVEMENT']='1'
                Write-Host 'Explicit independent HD on-foot movement requested. Host authority, near-only paid heat/shop and near spawn/rejoin still apply. Same private Host slot.'
            }
        }
        $flags['FOREST_FIELDBOOK_STORAGE_POWER']='0'
        $flags['FOREST_FIELDBOOK_HOST_FLEET']=$(if($cap.host_fleet_v6){'1'}else{'0'})
        $flags['FOREST_FIELDBOOK_GUEST_EQUIPMENT_V9']=$(if($cap.guest_equipment -ceq 'V9'){'1'}else{'0'})
        $flags['FOREST_FIELDBOOK_GUEST_CONFIGURED_V10']=$(if($cap.guest_equipment -ceq 'V10'){'1'}else{'0'})
        $flags['FOREST_FIELDBOOK_HOST_BREATH_V11']=$(if($cap.host_breath_v11){'1'}else{'0'})
        $flags['FOREST_FIELDBOOK_HOST_TOOLS_V13']=$(if($cap.host_tools_v13){'1'}else{'0'})
        if(!$localSplit){
        $flags['FOREST_SESSION_NETWORK_SCOPE']=$NetworkScope
        if($HostIPv4){$flags['FOREST_BOOK_HOST_IP']=$HostIPv4}
        }
        if($ContinueRole -and !$pendingJoin){$flags['FOREST_BOOK_CONTINUE_ROLE']=$ContinueRole}
        if(!$pendingJoin){
            if($v15 -or $v16 -or $v17){$flags[$slotKey]=$hostSlot}else{$flags['FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT']=$hostSlot}
            if(!$localSplit){$flags['FOREST_BOOK_TICKET_OUT']=$ticketPath}
        }
        if($NetworkScope -ceq 'trusted-lan' -and !$HostIPv4){Write-Host 'Trusted LAN guest: to host, relaunch with your explicit private HostIPv4.'}
        if(!$localSplit -and !$pendingJoin){Write-Host "Private Host invitation target (not created until Host succeeds): $ticketPath"}
        if(!$localSplit){Write-Host 'Transfer only the current private invitation file to your intended guest privately. Never echo its contents.'}else{Write-Host 'Local split-screen: this process owns both local actors and one private save; no listener or invite.'}
    }
    if($VisualEffectsCandidate){
        # Fixed audited visual-only allowlist; never inherit arbitrary flags.
        # Water owns the shared HDR transmission for wetness/shimmer; terrain
        # fog requires actual volumetric weather. FOREST_WEATHER=1 and the
        # actual E235 originals are already required. The initial Balanced
        # profile is unchanged: the real in-game Settings selects High/Low.
        # Exact E154 shader/source is sealed in the new Fieldbook inventory.
        # The actual selected native dry-wear installer is now registered;
        # its explicit candidate flag still requires actual High/device/scene gates.
        foreach($key in @('FOREST_SSAO_CANDIDATE','FOREST_WATER_REFLECTION_CANDIDATE','FOREST_HEAT_SHIMMER_CANDIDATE',
            'FOREST_OUTDOOR_IBL_CANDIDATE','FOREST_COLOR_GRADING_CANDIDATE','FOREST_CABIN_FILL_CANDIDATE',
            'FOREST_VOLUMETRIC_FOG_CANDIDATE','FOREST_TERRAIN_FOG_CANDIDATE','FOREST_CLOUD_SHADE_CANDIDATE','FOREST_GRAPHICS_PROFILE_CANDIDATE',
            'FOREST_DRY_WEAR_CANDIDATE')){
            $flags[$key]='1'
        }
        Write-Host 'Explicit visual candidate installed; initial Balanced. Use the existing Fieldbook graphics setting for High/Low. Device and scene gates still apply.'
    }
    if(!$v15 -and !$v16 -and !$v17){$flags[$slotKey]=$slot}
    $flags['FOREST_BOOK_LANGUAGE_FILE']=$languageFile
    $flags['FOREST_BOOK_AUDIO_FILE']=$audioFile
    $flags['FOREST_BOOK_DISPLAY_FILE']=$displayFile
    $flags['FOREST_BOOK_CONTROLS_FILE']=$controlsFile
    foreach($key in $flags.Keys){$psi.EnvironmentVariables[$key]=[string]$flags[$key]}
    $launchedAutoJoin=$null -ne $pendingJoin
    $pendingJoin=$null
    $proc=[Diagnostics.Process]::Start($psi)
    if($null -eq $proc){throw 'Actual candidate process could not start.'}
    try {$proc.WaitForExit();$code=$proc.ExitCode}finally{$proc.Dispose()}
    if(!$sizeEnabled){exit $code}
    $restartSize=switch($code){41{'small'}42{'medium'}43{'large'}default{$null}}
    if($restartSize){
        if($restartSize -ceq $PlanetSize){throw 'Native size restart requested the already active size.'}
        $PlanetSize=$restartSize
        continue
    }
    if($code -eq 44){
        # Guest chooses a private invite in the actual fieldbook. The exited
        # child may request one matching-size relaunch, never another program,
        # external command, guessed role, token output or an endless retry.
        if($localSplit -or !$v17 -or !$joinHandoff -or $launchedAutoJoin){throw 'Unexpected or repeated Guest size restart.'}
        No-Reparse $joinHandoff
        $handoffFile=Get-Item -LiteralPath $joinHandoff -Force
        if($handoffFile.PSIsContainer -or $handoffFile.Length -lt 1 -or $handoffFile.Length -gt 4096){
            throw 'Invalid private Guest size restart handoff.'
        }
        try {
            $lines=@(([IO.File]::ReadAllText($joinHandoff,[Text.UTF8Encoding]::new($false,$true))) -split '\r?\n')
            if($lines.Count -eq 4 -and $lines[3] -ceq ''){$lines=@($lines[0],$lines[1],$lines[2])}
            if($lines.Count -ne 3 -or $lines[0] -cne 'FOREST_PLANET_JOIN_RESTART_V1' -or
               $lines[1] -cnotin @('small','medium','large')){
                throw 'Private Guest size restart metadata differs.'
            }
            $invite=$lines[2]
            # std::fs::canonicalize on Windows may use the verbatim local drive
            # prefix; normalise only that prefix, never UNC or device paths.
            if($invite -cmatch '^\\\\\?\\[A-Za-z]:[\\/]'){$invite=$invite.Substring(4)}
            if($invite -cnotmatch '^[A-Za-z]:[\\/]' -or $invite.Substring(2) -match '[:\x00-\x1f]'){
                throw 'Private invitation must be an absolute local file.'
            }
            $invite=[IO.Path]::GetFullPath($invite)
            $homePrefix=$homeDir.TrimEnd([char[]]@('\','/'))+[IO.Path]::DirectorySeparatorChar
            if(!$invite.StartsWith($homePrefix,[StringComparison]::OrdinalIgnoreCase)){throw 'Private invitation must remain in user home.'}
            No-Reparse $invite
            if(!(Test-Path -LiteralPath $invite -PathType Leaf)){throw 'Private invitation file unavailable.'}
        }catch{throw 'Private Guest size restart handoff was rejected.'}
        # Delete only the one launcher-specific consumed handoff. Never touch
        # the user's invitation or any previous save, regardless of size.
        [IO.File]::Delete($joinHandoff)
        $PlanetSize=$lines[1]
        $pendingJoin=$invite
        continue
    }
    exit $code
    }
} catch { [Console]::Error.WriteLine($_.Exception.Message); exit 2 }
