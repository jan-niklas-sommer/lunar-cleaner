# Explicit E226 native A/B runner. No build, download, or normal save changes.
# Invoke only in the assigned exclusive GPU slot with a frozen game build.
param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [Parameter(Mandatory=$true)][string]$RunDir,
    [Parameter(Mandatory=$true)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha,
    [Parameter(Mandatory=$true)][string]$Commit,
    [ValidateSet('before','rim','close','base','hero','flight','motion')][string[]]$Shots=@('rim','hero','close','base','flight','before'),
    [ValidateSet('1280x720','2560x1080')][string]$Size='1280x720',
    [ValidateRange(500,6000)][int]$Frames=900,
    [ValidateRange(30,600)][int]$TimeoutSeconds=240,
    [UInt64]$Seed=42,
    [switch]$ABBA,
    [switch]$Sequence
)
$ErrorActionPreference='Stop'
if(!$IsWindows -or $PSVersionTable.PSVersion -lt [version]'7.4'){throw 'Windows / PowerShell 7.4+ required.'}
if($Sequence -and ($Shots.Count -ne 1 -or $Shots[0] -ne 'motion')){throw 'Capture sequence only in separate motion case, not performance A/B.'}
$exe=(Resolve-Path -LiteralPath $Exe).Path
$game=[IO.Path]::GetDirectoryName($exe)
$sha=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
if($sha -ne $ExpectedSha){throw 'Frozen EXE SHA mismatch.'}
$root=[IO.Path]::GetFullPath($RunDir)
if(![IO.Path]::IsPathFullyQualified($RunDir) -or $root -notmatch '^[A-Za-z]:\\' -or [IO.Path]::GetFileName($root) -notmatch '^e226-[A-Za-z0-9._-]+$' -or (Test-Path -LiteralPath $root) -or !(Test-Path -LiteralPath ([IO.Path]::GetDirectoryName($root)) -PathType Container)){throw 'Use a fresh absolute local e226-* review directory with an existing parent.'}
$parent=Get-Item -LiteralPath ([IO.Path]::GetDirectoryName($root))
while($null-ne $parent){if($parent.Attributes-band [IO.FileAttributes]::ReparsePoint){throw 'Review root parent is a reparse point.'};$parent=$parent.Parent}
$required=@('balancing.toml','nature\manifest.toml','shaders\ice_layers.wesl','shaders\coast_water.wesl','studio\e169\sky.wesl','studio\skybox-probe\painted.wesl','studio\skybox-probe\cloud-relief.png')
$assets=[ordered]@{}
foreach($rel in $required){
    $p=Join-Path (Join-Path $game 'assets') $rel
    if(!(Test-Path -LiteralPath $p -PathType Leaf)){throw "Frozen asset missing: $rel"}
    $assets[$rel]=(Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash
}
if(@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue).Count){throw 'Existing game detected; no review started.'}
[IO.Directory]::CreateDirectory($root)|Out-Null
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
# Hardware names from this same computer, not serial/account/network/device identifiers.
$cpu=@(Get-CimInstance -ClassName Win32_Processor -ErrorAction SilentlyContinue|Select-Object -ExpandProperty Name)
$gpu=@(Get-CimInstance -ClassName Win32_VideoController -ErrorAction SilentlyContinue|Select-Object Name,DriverVersion)
$summary=[ordered]@{commit=$Commit;exe_sha256=$sha;assets_sha256=$assets;seed=$Seed;size=$Size;frames=$Frames;cpu=$cpu;gpu=$gpu;sequence=[bool]$Sequence;abba=[bool]$ABBA;
    note='Identical isolated native executable, seed, camera and real checked preparation. Mechanical validity and measured timings only; inspect pixels and motion separately. CPU/GPU render graph sample absence remains unsupported, not zero. Memory samples are process-scoped.';runs=@();pairs=@()}
# Keep optional variables truly absent in the child. In PS 7.7/.NET 11,
# SetEnvironmentVariable(name, $null, 'Process') can leave a present-empty
# entry; E234 correctly refuses even an empty inherited REVIEW_SEQUENCE path.
# Only this runner process is changed during launch; restore both presence
# and original value, including present-empty, even if Start-Process throws.
function Invoke-ReviewEnvironment([hashtable]$values,[scriptblock]$launch) {
    $keys=@(@('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG') + @($values.Keys) +
        @(Get-ChildItem Env: | Where-Object {$_.Name -like 'EISPLANET_*' -or $_.Name -like 'LUNEX_*'} | ForEach-Object {$_.Name})) | Sort-Object -Unique
    $old=@{}
    foreach($k in $keys){
        $entry=Get-Item -LiteralPath "Env:$k" -ErrorAction SilentlyContinue
        if($null -ne $entry){$old[$k]=[string]$entry.Value}
    }
    # PS 7.4 cannot reliably set a present-empty environment value. Refuse
    # before mutation if that older runtime has one we would need to restore.
    if($PSVersionTable.PSVersion -lt [version]'7.5' -and @($old.Values | Where-Object {$_ -eq ''}).Count){throw 'PowerShell 7.5+ required to preserve a present-empty environment entry.'}
    try {
        foreach($k in $keys){if(Test-Path -LiteralPath "Env:$k"){Remove-Item -LiteralPath "Env:$k"}}
        foreach($k in $values.Keys){Set-Item -LiteralPath "Env:$k" -Value $values[$k]}
        & $launch
    } finally {
        foreach($k in $keys){
            if($old.ContainsKey($k)){Set-Item -LiteralPath "Env:$k" -Value $old[$k]}
            elseif(Test-Path -LiteralPath "Env:$k"){Remove-Item -LiteralPath "Env:$k"}
        }
    }
}
function SaveSummary {$summary|ConvertTo-Json -Depth 12|Set-Content -LiteralPath (Join-Path $root 'results.json') -Encoding utf8}
function Sanitized([string]$line){
    return $line -replace [regex]::Escape($game),'<frozen-game>' -replace [regex]::Escape($root),'<review-run>' -replace '(?i)[a-z]:\\users\\[^\\\s]+','<user-home>' -replace '\x1b\[[0-?]*[ -/]*[@-~]',''
}
function Field([string]$line,[string]$key,[string]$pattern){
    $m=[regex]::Match($line,'(?:^|\s)'+[regex]::Escape($key)+'=('+ $pattern +')')
    if(!$m.Success){return $null};return $m.Groups[1].Value
}
$num='[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?'
function Numeric([string]$line,[string]$key){
    $x=Field $line $key $num
    if($null -eq $x){return $null}
    return [double]::Parse($x,[Globalization.CultureInfo]::InvariantCulture)
}
function Vector([string]$line,[string]$key){
    $m=[regex]::Match($line,[regex]::Escape($key)+'=Some\(DVec3\(('+ $num +'),\s*('+ $num +'),\s*('+ $num +')\)\)')
    if(!$m.Success){return $null}
    return @(1..3|ForEach-Object{[double]::Parse($m.Groups[$_].Value,[Globalization.CultureInfo]::InvariantCulture)})
}
function Delta($a,$b){
    if($null -eq $a -or $null -eq $b -or $a.Count -ne 3 -or $b.Count -ne 3){return $null}
    return [Math]::Sqrt([Math]::Pow($a[0]-$b[0],2)+[Math]::Pow($a[1]-$b[1],2)+[Math]::Pow($a[2]-$b[2],2))
}
# The E235 adapter emits this line only for B, over the retained native
# cubemap. An obsolete E169 log is not proof of the current native path.
function Native-SkyReceipt([string[]]$lines) {
    $lines|Where-Object{$_ -match 'REVIEW E226 existing Studio E235 clear reference over original Skybox:'}|Select-Object -Last 1
}
function Native-StyleOk([string]$actual,[bool]$candidate,[string]$nativeSky) {
    $expectedStyle=if($candidate){'true'}else{'false'}
    return [bool]($actual -and $actual -match "(?:^|\s)candidate=$expectedStyle\b" -and ($candidate -eq [bool]$nativeSky))
}
function One([string]$shot,[bool]$candidate,[int]$serial){
    if(@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue).Count){throw 'Another Eisplanet process exists. No launch.'}
    $label=if($candidate){'B'}else{'A'}
    $name="$shot-$label-$serial"
    $dir=(New-Item -ItemType Directory -Path (Join-Path $root $name)).FullName
    $profile=(New-Item -ItemType Directory -Path (Join-Path $dir 'profile')).FullName
    $png=Join-Path $dir 'view.png'
    $stdout=Join-Path $dir 'stdout.log';$stderr=Join-Path $dir 'stderr.log'
    $proc=$null;$errorText=$null;$timeout=$false
    try {
        $child=@{'EISPLANET_TEST_WORLD'=$root;'APPDATA'=$profile;'LOCALAPPDATA'=$profile;'XDG_DATA_HOME'=$profile;'BEVY_ASSET_ROOT'=$game;
            'RUST_LOG'='info';'EISPLANET_VOLUME'='1';'EISPLANET_REVIEW_CASE'="art:$shot";'EISPLANET_REVIEW_PNG'=$png;
            'EISPLANET_REVIEW_SIZE'=$Size;'EISPLANET_REVIEW_SEED'=[string]$Seed;'EISPLANET_REVIEW_FRAMES'=[string]$Frames;
            'EISPLANET_E226_ART'=$(if($candidate){'1'}else{'0'});'EISPLANET_STUDIO_GPU'='1'}
        if($Sequence){$child['EISPLANET_REVIEW_SEQUENCE']=(New-Item -ItemType Directory -Path (Join-Path $dir 'sequence')).FullName}
        $proc=Invoke-ReviewEnvironment $child {Start-Process -FilePath $exe -WorkingDirectory $game -ArgumentList @('--solo','--volume') -WindowStyle Hidden -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru}
    }catch{$errorText=$_.Exception.Message}
    $memory=@();$dedicated=@();$shared=@();$counterUnsupported=$false;$cpuSeconds=$null
    if($proc){
        $clock=[Diagnostics.Stopwatch]::StartNew();$lastMemory=-2.0
        while(!$proc.HasExited -and $clock.Elapsed.TotalSeconds -lt $TimeoutSeconds){
            if(@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue|Where-Object Id -ne $proc.Id).Count){
                $errorText='Foreign game detected; ending only runner-owned process.'
                break
            }
            if($clock.Elapsed.TotalSeconds-$lastMemory -ge 1.0){
                $lastMemory=$clock.Elapsed.TotalSeconds
                try{
                    $proc.Refresh()
                    if(!$proc.HasExited){
                        $memory+=@([ordered]@{elapsed_s=$lastMemory;working=$proc.WorkingSet64;private=$proc.PrivateMemorySize64;os_peak_working=$proc.PeakWorkingSet64})
                        $cpuSeconds=$proc.TotalProcessorTime.TotalSeconds
                    }
                }catch{}
                if(!$counterUnsupported){
                    try{
                        # Only this game's process adapter instances. Missing
                        # Windows Perf class is unsupported, not a fake zero.
                        $rows=@(Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter ("Name LIKE 'pid_"+$proc.Id+"_%'") -OperationTimeoutSec 2 -ErrorAction Stop)
                        if($rows.Count){
                            $gd=($rows|Measure-Object -Property DedicatedUsage -Sum).Sum
                            $gs=($rows|Measure-Object -Property SharedUsage -Sum).Sum
                            if($null -ne $gd){$dedicated+=@([double]$gd)}
                            if($null -ne $gs){$shared+=@([double]$gs)}
                        }
                    }catch{$counterUnsupported=$true}
                }
            }
            if($proc.WaitForExit(200)){break}
        }
        if(!$proc.HasExited){
            $timeout=($null -eq $errorText)
            # Never enumerate/stop other programs. Exact Process started here.
            try{$proc.Kill();$proc.WaitForExit(5000)|Out-Null}catch{$errorText=$_.Exception.Message}
        }
        if($proc.HasExited){$proc.WaitForExit()}
    }
    $lines=@(
        foreach($log in @($stdout,$stderr)){
            if(Test-Path -LiteralPath $log){Get-Content -LiteralPath $log|ForEach-Object{Sanitized $_}}
        }
    )|Select-Object -Unique
    $plan=($lines|Where-Object{$_ -match 'REVIEW E226 PLAN'}|Select-Object -Last 1)
    $prep=@($lines|Where-Object{$_ -match 'REVIEW E226 prep='})
    $actual=($lines|Where-Object{$_ -match 'REVIEW E226 frame='}|Select-Object -Last 1)
    $perf=($lines|Where-Object{$_ -match 'REVIEW E226 PERF'}|Select-Object -Last 1)
    $nativeSky=Native-SkyReceipt $lines
    $errors=@($lines|Where-Object{$_ -match '\bERROR\b|panicked at|Shader compilation|shader.*(failed|invalid)|REVIEW E226 failed:|validation error|DeviceLost'}|Select-Object -First 30)
    $identity=if($actual){Field $actual 'candidate_id' 'CandidateId\s*\{[^}]+\}'}else{$null}
    $model=if($actual){Field $actual 'model_expected' '\S+'}else{$null}
    $removed=if($actual){Numeric $actual 'removed_m3'}else{$null}
    $water=if($actual){Numeric $actual 'water_depth_m'}else{$null}
    $tree=if($actual){Numeric $actual 'tree_remaining_m'}else{$null}
    $gap=if($actual){Numeric $actual 'rim_support_gap_m'}else{$null}
    $stage=if($actual){Field $actual 'stage' '\S+'}else{$null}
    $meshes=if($actual){Numeric $actual 'mesh_parts'}else{$null}
    $cameraEye=if($actual){Vector $actual 'eye'}else{$null}
    $cameraLook=if($actual){Vector $actual 'look'}else{$null}
    $styleOk=Native-StyleOk $actual $candidate $nativeSky
    $stateOk=if($shot -eq 'before'){
        $null -ne $removed -and $removed -eq 0 -and $water -eq 0 -and $tree -gt 0.75 -and $prep.Count -eq 0
    }else{
        $null -ne $removed -and $removed -gt 0 -and $water -gt 0.20 -and $tree -eq 0 -and $prep.Count -eq 3 -and
        ($shot -eq 'base' -or ($stage -eq 'Some(Released)' -and $meshes -gt 0 -and (Field $actual 'model_actual' '\S+') -eq $model))
    }
    $dims=$null;$pngSha=$null
    if(Test-Path -LiteralPath $png -PathType Leaf){
        $bytes=[IO.File]::ReadAllBytes($png)
        if($bytes.Length -ge 24 -and $bytes[0] -eq 137 -and $bytes[1] -eq 80){
            $w=([int]$bytes[16]-shl 24)+([int]$bytes[17]-shl 16)+([int]$bytes[18]-shl 8)+[int]$bytes[19]
            $h=([int]$bytes[20]-shl 24)+([int]$bytes[21]-shl 16)+([int]$bytes[22]-shl 8)+[int]$bytes[23]
            $dims="$($w)x$h";$pngSha=(Get-FileHash -LiteralPath $png -Algorithm SHA256).Hash
        }
    }
    $exit=if($proc -and $proc.HasExited){$proc.ExitCode}else{$null}
    $ok=(!$errorText -and !$timeout -and $exit -eq 0 -and $dims -eq $Size -and $plan -and $identity -and
        $styleOk -and $stateOk -and $null -ne $gap -and [Math]::Abs($gap) -lt 1e-5 -and $cameraEye -and $cameraLook -and $perf -and !$errors.Count)
    $row=[ordered]@{
        name=$name;shot=$shot;candidate=$candidate;exit_code=$exit;timeout=$timeout;error=$errorText;
        mechanical_ok=[bool]$ok;size=$dims;png_sha256=$pngSha;plan=$plan;prep=$prep;actual=$actual;perf=$perf;sky=$nativeSky;errors=$errors;
        identity=$identity;model=$model;removed_m3=$removed;water_depth_m=$water;tree_remaining_m=$tree;rim_gap_m=$gap;eye=$cameraEye;look=$cameraLook;
        memory_samples=$memory;cpu_seconds=$cpuSeconds;gpu_process_memory_supported=(!$counterUnsupported -and ($dedicated.Count+$shared.Count -gt 0));
        dedicated_gpu_samples=$dedicated;shared_gpu_samples=$shared
    }
    $summary.runs+=@($row);SaveSummary
    Write-Host "$name mechanical=$ok exit=$exit png=$dims"
    Write-Host $actual
    Write-Host $perf
    if(!$ok){throw "E226 native mechanical audit failed $name. Inspect actual logs; no acceptance."}
    return $row
}
SaveSummary
foreach($shot in $Shots){
    $order=if($ABBA){@($false,$true,$true,$false)}else{@($false,$true)}
    $rows=@();$n=0
    foreach($candidate in $order){$n++;$rows+=@(One $shot $candidate $n)}
    $a=$rows[0]
    foreach($b in ($rows|Select-Object -Skip 1)){
        $eye=Delta $a.eye $b.eye;$look=Delta $a.look $b.look
        $same=$a.identity -eq $b.identity -and $a.model -eq $b.model -and
            [Math]::Abs($a.removed_m3-$b.removed_m3) -lt 1e-5 -and
            [Math]::Abs($a.water_depth_m-$b.water_depth_m) -lt 1e-5 -and
            $null -ne $eye -and $eye -lt 0.02 -and $null -ne $look -and $look -lt 0.002
        $summary.pairs+=@([ordered]@{a=$a.name;b=$b.name;semantic_and_camera_equal=[bool]$same;eye_delta_m=$eye;look_delta=$look})
        SaveSummary
        if(!$same){throw "E226 A/B scene or camera diverged $($a.name) vs $($b.name)."}
    }
}
# Separate before/after evidence shares the exact snow-rim camera. Also
# verify that different viewpoints did not select another seed/tree/pond.
$reference=($summary.runs|Where-Object {$_.shot -ne 'before'}|Select-Object -First 1)
if($reference){
    foreach($row in $summary.runs){
        $sameId=$row.identity -eq $reference.identity -and $row.model -eq $reference.model
        $sameStage=$row.shot -eq 'before' -or
            ([Math]::Abs($row.removed_m3-$reference.removed_m3) -lt 1e-5 -and
             [Math]::Abs($row.water_depth_m-$reference.water_depth_m) -lt 1e-5)
        if(!$sameId -or !$sameStage){SaveSummary;throw "E226 different scene/stage in $($row.name)."}
    }
}
foreach($candidate in @($false,$true)){
    $before=($summary.runs|Where-Object {$_.shot -eq 'before' -and $_.candidate -eq $candidate}|Select-Object -First 1)
    $rim=($summary.runs|Where-Object {$_.shot -eq 'rim' -and $_.candidate -eq $candidate}|Select-Object -First 1)
    if($before -and $rim){
        $eye=Delta $before.eye $rim.eye;$look=Delta $before.look $rim.look
        $same=$before.identity -eq $rim.identity -and $null -ne $eye -and $eye -lt 0.02 -and $null -ne $look -and $look -lt 0.002
        $summary.pairs+=@([ordered]@{a=$before.name;b=$rim.name;before_after_camera_equal=[bool]$same;eye_delta_m=$eye;look_delta=$look})
        SaveSummary
        if(!$same){throw 'E226 genuine before/after camera mismatch.'}
    }
}
SaveSummary
Write-Host 'Native mechanical A/B complete. Images/motion and actual timings still require review.'
