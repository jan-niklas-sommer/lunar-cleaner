# Windows PowerShell 5.1+; local explicitly selected candidate launcher only.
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
try {
    $root=[IO.Path]::GetFullPath($PSScriptRoot)
    No-Reparse $root
    $profilePath=Join-Path $root 'candidate-profile.json'
    $descriptor=Read-SmallJson $profilePath 65536
    $manifest=Read-SmallJson (Join-Path $root 'manifest.json') (64MB)
    $commit=[string]$descriptor.source_commit
    $id=[string]$descriptor.package_id
    $selected=[string]$descriptor.profile
    if($descriptor.schema -cne 'eisplanet.forest-candidate-profile/v1' -or $manifest.schema -cne 'eisplanet.forest-candidate/v1' -or
       $commit -cnotmatch '^(?:[a-f0-9]{40}|[a-f0-9]{64})$' -or $manifest.commit -cne $commit -or
       $selected -cnotin @('NormalStationHd','CompactStationHd','CombinedStationHd','CompactCombinedStationHd') -or $manifest.candidate_profile -cne $selected -or
       $id -cnotmatch '^ForestCandidate-[a-f0-9]{12}-(NormalStationHd|CompactStationHd|CombinedStationHd|CompactCombinedStationHd)-[a-f0-9]{12}$' -or
       !$id.StartsWith(('ForestCandidate-'+$commit.Substring(0,12)+'-'+$selected+'-'),[StringComparison]::Ordinal) -or
       $manifest.package_id -cne $id -or $descriptor.release_approved -ne $false -or $manifest.release_approved -ne $false -or
       $descriptor.solo_only -ne $true -or $descriptor.entrypoint -cne 'eisplanet.exe' -or $descriptor.asset_root -cne 'runtime-assets'){
        throw 'Invalid or non-local Forest candidate profile.'
    }
    $compact=$selected -cin @('CompactStationHd','CompactCombinedStationHd')
    $combined=$selected -cin @('CombinedStationHd','CompactCombinedStationHd')
    $extension=if($compact){'forest-globe-compact-extended-checkpoint'}else{'forest-globe-checkpoint'}
    # The combined owner has a separate exact schema/profile and slot binding.
    # Do not resolve an earlier V5 key even when the file extension is shared.
    $slotKey=if($combined){
        if($compact){'FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT'}else{'FOREST_BOOK_COMBINED_STATION_SOLO_SLOT'}
    }elseif($compact){'FOREST_BOOK_COMPACT_STATION_SOLO_SLOT'}else{'FOREST_BOOK_NORMAL_STATION_SOLO_SLOT'}
    if($descriptor.checkpoint_extension -cne $extension){throw 'Candidate save extension/profile mismatch.'}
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
    $slot=Join-Path $saveDir ('world.'+$extension)
    No-Reparse $slot
    if((Test-Path -LiteralPath $slot) -and !(Test-Path -LiteralPath $slot -PathType Leaf)){throw 'Candidate private slot is nonregular.'}
    # Separate local language preference from the save itself. The native
    # fieldbook alone validates/creates this exact private marker, and only
    # after an accepted language action; launcher never writes its contents.
    $languageFile=Join-Path $saveDir 'language.forest-language'
    No-Reparse $languageFile
    if((Test-Path -LiteralPath $languageFile) -and !(Test-Path -LiteralPath $languageFile -PathType Leaf)){throw 'Candidate private language preference is nonregular.'}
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
    $flags[$slotKey]=$slot
    $flags['FOREST_BOOK_LANGUAGE_FILE']=$languageFile
    foreach($key in $flags.Keys){$psi.EnvironmentVariables[$key]=[string]$flags[$key]}
    $proc=[Diagnostics.Process]::Start($psi)
    if($null -eq $proc){throw 'Actual candidate process could not start.'}
    try {$proc.WaitForExit();$code=$proc.ExitCode}finally{$proc.Dispose()}
    exit $code
} catch { [Console]::Error.WriteLine($_.Exception.Message); exit 2 }
