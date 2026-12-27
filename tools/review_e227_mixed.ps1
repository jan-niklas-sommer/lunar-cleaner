# Real E227 comparison. Exactly three isolated Solo captures, one frozen
# executable + shader + asset set. Never touches a personal profile.
param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [Parameter(Mandatory=$true)][string]$ExpectedSha,
    [Parameter(Mandatory=$true)][string]$RunDir,
    [Parameter(Mandatory=$true)][string]$Commit,
    [ValidateSet('1280x720','2560x1080')][string]$Size='1280x720',
    [ValidatePattern('^\d+x\d+$')][string]$ExpectedPhysicalSize,
    [ValidateRange(360,1200)][int]$Frames=420,
    [ValidateRange(60,300)][int]$TimeoutSeconds=180,
    [switch]$LegacyRim,
    [switch]$Smooth
)
$ErrorActionPreference='Stop'
if(!$ExpectedPhysicalSize){$ExpectedPhysicalSize=$Size}
$exe=(Resolve-Path -LiteralPath $Exe).Path
$game=[IO.Path]::GetDirectoryName($exe)
if([IO.Path]::GetFileNameWithoutExtension($exe) -ne 'eisplanet'){throw 'Expected the frozen eisplanet executable'}
$protected=@($exe,(Join-Path $game 'assets\balancing.toml'),(Join-Path $game 'assets\nature\manifest.toml'),(Join-Path $game 'assets\shaders\ice_layers.wesl'))
function HashFiles { @($protected|ForEach-Object{(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash}) }
$hash=HashFiles
if($hash[0] -ne $ExpectedSha){throw 'Frozen EXE hash mismatch'}
if(Test-Path -LiteralPath $RunDir){throw 'RunDir must be fresh'}
$root=(New-Item -ItemType Directory -Path $RunDir).FullName
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
$summary=[ordered]@{
    commit=$Commit; exe_sha256=$hash[0]; balancing_sha256=$hash[1]
    nature_sha256=$hash[2]; ice_material_sha256=$hash[3]
    seed=42;logical_size=$Size;physical_size=$ExpectedPhysicalSize;frames=$Frames;runs=@();same_plan_and_camera=$null;frozen_unchanged=$null
    route=$(if($LegacyRim){'legacy_rim_30cm_total'}else{'basin_real_thin_cap'}); smooth_contour=[bool]$Smooth;visual_acceptance='pending real image inspection'
}
function WriteManifest {$summary|ConvertTo-Json -Depth 10|Set-Content -LiteralPath (Join-Path $root 'results.json') -Encoding utf8}
function Anonymize([string[]]$lines){@($lines|ForEach-Object{$_ -replace [regex]::Escape($game),'<frozen-game>' -replace [regex]::Escape($root),'<review-root>' -replace '(?i)[a-z]:\\users\\[^\\\s]+','<user-home>'})}
function Num([string]$s){[double]::Parse($s,[Globalization.CultureInfo]::InvariantCulture)}
function LineMatch([string[]]$lines,[string]$pattern){@($lines|Where-Object{$_ -match $pattern}|Select-Object -Last 1)}
function PngSize([string]$path){
    if(!(Test-Path -LiteralPath $path)){return $null}
    $b=[IO.File]::ReadAllBytes($path)
    if($b.Length -lt 24 -or [BitConverter]::ToString([byte[]]$b[0..7]) -ne '89-50-4E-47-0D-0A-1A-0A'){return $null}
    $w=([int]$b[16]-shl 24)+([int]$b[17]-shl 16)+([int]$b[18]-shl 8)+[int]$b[19]
    $h=([int]$b[20]-shl 24)+([int]$b[21]-shl 16)+([int]$b[22]-shl 8)+[int]$b[23]
    return "${w}x${h}"
}
function Capture([string]$name){
    if(@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue).Count){throw 'Game already running; do not interrupt it'}
    if(($hash -join ',') -ne ((HashFiles) -join ',')){throw 'Frozen inputs changed before capture'}
    $dir=(New-Item -ItemType Directory -Path (Join-Path $root $name)).FullName
    $profile=(New-Item -ItemType Directory -Path (Join-Path $dir 'profile')).FullName
    $png=Join-Path $dir 'view.png';$err=Join-Path $dir 'stderr.log';$out=Join-Path $dir 'stdout.log'
    $case=if($LegacyRim){"volume:mixed:e227-$name"}else{"volume:mixed:e227-basin-$name"}
    $keys=@('LOCALAPPDATA','APPDATA','XDG_DATA_HOME','BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG',
      'EISPLANET_TEST_WORLD','EISPLANET_VOLUME','EISPLANET_REVIEW_CASE','EISPLANET_REVIEW_PNG','EISPLANET_REVIEW_SIZE','EISPLANET_REVIEW_SEED','EISPLANET_REVIEW_FRAMES')
    $keys=@($keys+@(Get-ChildItem Env: |Where-Object{$_.Name -like 'EISPLANET_*' -or $_.Name -like 'LUNEX_*'}|ForEach-Object{$_.Name})|Sort-Object -Unique)
    $saved=@{};foreach($k in $keys){$saved[$k]=[Environment]::GetEnvironmentVariable($k,'Process')}
    $proc=$null;$failure=$null;$timedOut=$false
    try {
        foreach($k in $keys){[Environment]::SetEnvironmentVariable($k,$null,'Process')}
        $env:EISPLANET_TEST_WORLD=$root;$env:LOCALAPPDATA=$profile;$env:APPDATA=$profile;$env:XDG_DATA_HOME=$profile
        $env:BEVY_ASSET_ROOT=$game;$env:RUST_LOG='info';$env:EISPLANET_VOLUME='1'
        $env:EISPLANET_REVIEW_PNG=$png;$env:EISPLANET_REVIEW_SIZE=$Size;$env:EISPLANET_REVIEW_SEED='42'
        $env:EISPLANET_REVIEW_CASE=$case;$env:EISPLANET_REVIEW_FRAMES=[string]$Frames
        if($Smooth){$env:EISPLANET_E227_SMOOTH='1'}
        $proc=Start-Process -FilePath $exe -WorkingDirectory $game -ArgumentList @('--solo','--volume') -WindowStyle Hidden -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
    }catch{$failure=$_.Exception.Message}finally{
        foreach($k in $keys){[Environment]::SetEnvironmentVariable($k,$saved[$k],'Process')}
    }
    if($proc){
        $clock=[Diagnostics.Stopwatch]::StartNew()
        while(!$proc.HasExited -and $clock.Elapsed.TotalSeconds -lt $TimeoutSeconds){
            if(@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue|Where-Object{$_.Id -ne $proc.Id}).Count){
                $failure='Another Eisplanet process appeared; releasing only this harness-owned process';break
            }
            if($proc.WaitForExit(250)){break}
        }
        if(!$proc.HasExited){
            $timedOut=($null -eq $failure);try{$proc.Kill();$proc.WaitForExit(5000)|Out-Null}catch{$failure=$_.Exception.Message}
        }
        if($proc.HasExited){$proc.WaitForExit()}
    }
    $lines=@();foreach($path in $err,$out){if(Test-Path -LiteralPath $path){$lines+=@(Get-Content -LiteralPath $path)}}
    $plans=@(Anonymize @($lines|Where-Object{$_ -match 'REVIEW MIX PLAN i='}|Select-Object -Last 2))
    $cameraPlan=(LineMatch $lines 'REVIEW E227 PAIR CAMERA eye=') -join ''
    $cameraPlan=$cameraPlan -replace '^.*?REVIEW E227 PAIR CAMERA ',''
    $camera=(LineMatch $lines 'REVIEW E227 CAMERA frame=') -join ''
    $actual=@();$cover=@()
    foreach($i in 0,1){
        $actual+=@(LineMatch $lines "REVIEW MIX ACTUAL frame=\d+ i=$i ")
        $cover+=@(LineMatch $lines "REVIEW E227 COVER frame=\d+ i=$i ")
    }
    # Windows may report one missing third-party Vulkan overlay before the actual adapter initializes. Only classify the exact paired loader diagnostic as benign, keeping the complete raw logs.
    $benign=@();$fatalLines=@();$beforeAdapter=$true
    for($i=0;$i -lt $lines.Count;$i++){
        if($lines[$i] -match 'AdapterInfo \{.*backend: Vulkan'){$beforeAdapter=$false}
        if($beforeAdapter -and $i+2 -lt $lines.Count -and $lines[$i] -match 'ERROR wgpu_hal::vulkan::instance: GENERAL \[Loader Message \(0x0\)\]' -and $lines[$i+1] -match 'loader_get_json: Failed to open JSON file .*EOSOverlayVkLayer-Win64\.json$' -and $lines[$i+2] -match 'ERROR wgpu_hal::vulkan::instance:\s+objects: \(type: INSTANCE' -and @($lines|Where-Object{$_ -match 'AdapterInfo \{.*backend: Vulkan'}).Count){
            $benign+=@($lines[$i],$lines[$i+1],$lines[$i+2]);$i+=2;continue
        }
        $fatalLines+=@($lines[$i])
    }
    $errors=@(Anonymize @($fatalLines|Where-Object{$_ -match '\bERROR\b|panicked at|Shader compilation|shader.*(failed|invalid)|REVIEW MIX FAILED|validation error|DeviceLost'}|Select-Object -First 30))
    $thin=@(Anonymize @($lines|Where-Object{$_ -match 'REVIEW E227 THIN id='}))
    $basin=@(Anonymize @($lines|Where-Object{$_ -match 'REVIEW E227 BASIN pass='}))
    $sight=@(Anonymize @($lines|Where-Object{$_ -match 'REVIEW E227 SIGHT id='}))

    $last=(LineMatch $lines 'REVIEW MIX FRAME') -join ''
    $perf=(LineMatch $lines "REVIEW: case=$case ") -join ''
    $dims=PngSize $png
    $sha=if(Test-Path -LiteralPath $png){(Get-FileHash -LiteralPath $png -Algorithm SHA256).Hash}else{$null}
    $ids=@('face: 2, x: 1030, y: 822','face: 2, x: 1032, y: 824')
    $models=@('birch_a','stone_cluster');$hexes=@(899,881)
    $stageOk=$actual.Count -eq 2 -and $cover.Count -eq 2 -and $plans.Count -eq 2
    if($stageOk){
        for($i=0;$i -lt 2;$i++){
            $idPattern=[regex]::Escape($ids[$i])
            $stageOk=$stageOk -and $plans[$i] -match "$idPattern.+hex=$($hexes[$i])\b.+model=$($models[$i])\b" -and $actual[$i] -match $idPattern -and $cover[$i] -match $idPattern
            $m=[regex]::Match($cover[$i],'remaining_m=([\d.]+) removed_m=([\d.]+)')
            if(!$m.Success){$stageOk=$false;continue}
            $rest=Num $m.Groups[1].Value;$removed=Num $m.Groups[2].Value
            $h=[regex]::Match($cover[$i],'height_m=([\d.]+)')
            if(!$LegacyRim -and !$h.Success){$stageOk=$false;continue}
            $height=if($h.Success){Num $h.Groups[1].Value}else{0}
            $shellLimit=[Math]::Min($height * 0.30,0.8)
            $above=$rest-$height

            if($name -eq 'before'){
                $thick=if($LegacyRim){$rest -gt 0.24}else{$rest -gt ($height+$shellLimit)}
                $stageOk=$stageOk -and $thick -and $removed -eq 0 -and $actual[$i] -match 'no_actual_record' -and $cover[$i] -match 'marker_present=false'
            }elseif($name -eq 'thin'){
                $capOk=if($LegacyRim){$rest -ge 0.18 -and $rest -le 0.5}else{$above -ge 0.179 -and $above -le 0.501 -and $above -lt $shellLimit}
                $stageOk=$stageOk -and $capOk -and $removed -gt 0 -and $actual[$i] -match 'stage=Tint.+match=true.+ground_delta_m=0\.000000000.+mesh_parts=0 visible=false' -and $cover[$i] -match 'marker_present=true marker_match=true'
            }else{
                $stageOk=$stageOk -and $rest -eq 0 -and $removed -gt 0 -and $actual[$i] -match 'stage=Released.+match=true.+ground_delta_m=0\.000000000.+mesh_parts=[1-9][0-9]* visible=true' -and $cover[$i] -match 'marker_present=true marker_match=true'
            }
        }
    }
    $volume=[regex]::Match($last,'removed_m3=([\d.]+) earned=([\d.]+)')
    $ledgerOk=$volume.Success -and $(if($name -eq 'before'){(Num $volume.Groups[1].Value) -eq 0 -and (Num $volume.Groups[2].Value) -eq 0}else{(Num $volume.Groups[1].Value) -gt 0 -and (Num $volume.Groups[2].Value) -gt 0})
    $camDelta=[regex]::Match($camera,'exact_delta_m=([\d.]+)')
    $camOk=$cameraPlan -and $camDelta.Success -and (Num $camDelta.Groups[1].Value) -lt 0.01 -and $camera -match 'profile=Some\(Quality\)'
    $sightOk=$true
    if(!$LegacyRim -and $name -ne 'before'){
        $sightOk=$sight.Count -eq 2 -and $basin.Count -ge 2 -and $thin.Count -eq 2
        foreach($i in 0,1){
            if($sight.Count -ne 2){break}
            $idPattern=[regex]::Escape($ids[$i])
            $m=[regex]::Match($sight[$i],'root_clear=true ring_visible=(\d+) minimum_clearance_m=([\d.]+) actual_surface_distance_m=([\d.]+)')
            $sightOk=$sightOk -and $sight[$i] -match $idPattern -and $m.Success
            if($m.Success){$sightOk=$sightOk -and (Num $m.Groups[1].Value) -ge 5 -and (Num $m.Groups[2].Value) -ge 0.02 -and (Num $m.Groups[3].Value) -lt 23.0}
        }
    }
    $exit=if($proc -and $proc.HasExited){$proc.ExitCode}else{$null}
    $ok=(!$failure -and !$timedOut -and $exit -eq 0 -and $dims -eq $ExpectedPhysicalSize -and $stageOk -and $camOk -and $sightOk -and $ledgerOk -and $perf -and !$errors.Count -and ($name -ne 'thin' -or $thin.Count -eq 2))
    $row=[ordered]@{name=$name;case=$case;exit=$exit;timeout=$timedOut;failure=$failure;mechanical_ok=$ok;png_size=$dims;png_sha256=$sha;plan=@($plans|ForEach-Object{$_ -replace '^.*?REVIEW MIX PLAN ',' '});camera_plan=$cameraPlan;camera=$camera;actual=@(Anonymize $actual);cover=@(Anonymize $cover);thermal_disc=$thin;basin_pulses=$basin;actual_sight=$sight;sight_ok=$sightOk;last=$last;perf=$perf;errors=$errors;benign_vulkan_loader=@(Anonymize $benign)}
    $summary.runs+=@($row);WriteManifest
    Write-Host "$name mechanical=$ok dims=$dims";Write-Host ($row.cover -join "`n")
    if(!$ok){throw "E227 mechanical comparison failed: $name (see results.json)"}
}
WriteManifest
try {
    foreach($name in 'before','thin','released'){Capture $name}
    $r=$summary.runs
    $ref=$r[0]
    $summary.same_plan_and_camera=@($r|Where-Object{($_.plan -join "`n") -ceq ($ref.plan -join "`n") -and $_.camera_plan -ceq $ref.camera_plan}).Count -eq 3
    if(!$summary.same_plan_and_camera){throw 'Selected identity or fixed camera changed'}
} finally {
    $summary.frozen_unchanged=(($hash -join ',') -eq ((HashFiles) -join ','))
    WriteManifest
}
if(!$summary.frozen_unchanged){throw 'Frozen input files changed during capture'}
Write-Host 'Mechanical E227 candidate/thickness/camera checks passed. Inspect all three native PNGs for actual visible contents. This is not a GPU performance benchmark, two-PC acceptance or true transparency claim.'
