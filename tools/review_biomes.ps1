# Explicit native E104/E107 review runner. Does not launch anything unless
# deliberately invoked with the frozen native game executable and output dir.
param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [Parameter(Mandatory=$true)][string]$RunDir,
    [Parameter(Mandatory=$true)][string]$ExpectedSha,
    [string]$Commit='unlabelled',
    [ValidateRange(100,6000)][int]$Frames=900,
    [ValidateSet('1280x720','2560x1080')][string]$Size='1280x720',
    [ValidateSet('nadelwald','kuesteninseln','trockenland','hochgebirge','vulkanregion','pilzwald')][string[]]$Biomes=@('nadelwald','kuesteninseln','trockenland','hochgebirge','vulkanregion','pilzwald'),
    [switch]$Grove,
    [ValidateRange(20,300)][int]$TimeoutSeconds=120
)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $Exe).Path
$gameDir=[IO.Path]::GetDirectoryName($exe)
$assets=Join-Path $gameDir 'assets'
$manifestPath=Join-Path $assets 'nature\manifest.toml'
$balancePath=Join-Path $assets 'balancing.toml'
if(!(Test-Path -LiteralPath $manifestPath -PathType Leaf) -or !(Test-Path -LiteralPath $balancePath -PathType Leaf)){
    throw 'Frozen native candidate must carry the actual game asset catalog and balancing.'
}
$binarySha=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
if($binarySha -ne $ExpectedSha){throw 'Frozen exe SHA mismatch.'}
if(Test-Path -LiteralPath $RunDir){throw 'RunDir must be fresh. No earlier evidence or profile overwritten.'}
$root=(New-Item -ItemType Directory -Path $RunDir).FullName
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
$summary=[ordered]@{
    commit=$Commit; exe_sha256=$binarySha; manifest_sha256=(Get-FileHash -LiteralPath $manifestPath -Algorithm SHA256).Hash
    balancing_sha256=(Get-FileHash -LiteralPath $balancePath -Algorithm SHA256).Hash
    seed=42; frames=$Frames; size=$Size
    note='Native Solo review-only accelerated real heat; no model injection or assumed normal playtime. ECS release/model identity checked, visual appearance and co-op still require separate actual review.'
    runs=@(); paired_identity=@()
}
$keys=@('LOCALAPPDATA','APPDATA','XDG_DATA_HOME','EISPLANET_TEST_WORLD','BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG','EISPLANET_VOLUME','EISPLANET_DEMO','EISPLANET_START','EISPLANET_PERF','EISPLANET_E99_CHEAP','EISPLANET_E69_NOFX','EISPLANET_E69_NO_VIEW_FILL','EISPLANET_NATURE_REVIEW','EISPLANET_REVIEW_PNG','EISPLANET_REVIEW_SIZE','EISPLANET_REVIEW_CASE','EISPLANET_REVIEW_SEED','EISPLANET_REVIEW_FRAMES','EISPLANET_REVIEW_SEQUENCE')
$keys=@($keys+@(Get-ChildItem Env: | Where-Object {$_.Name -like 'EISPLANET_REVIEW_*' -or $_.Name -like 'LUNEX_*'} | ForEach-Object {$_.Name})|Sort-Object -Unique)
function Save-Summary {$summary|ConvertTo-Json -Depth 10|Set-Content -LiteralPath (Join-Path $root 'results.json') -Encoding utf8}
function Clean([string[]]$Lines) {
    @($Lines | ForEach-Object { $_ -replace [regex]::Escape($gameDir),'<frozen-game>' -replace [regex]::Escape($root),'<review-run>' -replace '(?i)[a-z]:\\users\\[^\\\s]+','<user-home>' })
}
function One-Review([string]$Name,[string]$Case,[bool]$Before) {
    # Never overlap the user's playing session. Do not stop or change an
    # existing game process, even if it is in a different install directory.
    $existing=@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue)
    if($existing.Count -gt 0){throw 'A game is already running. Review stopped without touching it.'}
    $dir=(New-Item -ItemType Directory -Path (Join-Path $root $Name)).FullName
    $local=(New-Item -ItemType Directory -Path (Join-Path $dir 'profile')).FullName
    $png=Join-Path $dir 'view.png'; $stdout=Join-Path $dir 'stdout.log'; $stderr=Join-Path $dir 'stderr.log'
    $old=@{}; foreach($k in $keys){$old[$k]=[Environment]::GetEnvironmentVariable($k,'Process')}
    $proc=$null; $timedOut=$false; $failure=$null
    try {
        foreach($k in $keys){[Environment]::SetEnvironmentVariable($k,$null,'Process')}
        $env:EISPLANET_TEST_WORLD=$root; $env:LOCALAPPDATA=$local; $env:APPDATA=$local; $env:XDG_DATA_HOME=$local; $env:BEVY_ASSET_ROOT=$gameDir; $env:RUST_LOG='info'; $env:EISPLANET_VOLUME='1'
        $env:EISPLANET_REVIEW_PNG=$png; $env:EISPLANET_REVIEW_CASE=$Case; $env:EISPLANET_REVIEW_SEED='42'
        $env:EISPLANET_REVIEW_FRAMES=[string]$Frames; $env:EISPLANET_REVIEW_SIZE=$Size
        $proc=Start-Process -FilePath $exe -WorkingDirectory $gameDir -ArgumentList @('--solo','--volume') -RedirectStandardOutput $stdout -RedirectStandardError $stderr -WindowStyle Hidden -PassThru
    }catch{$failure=$_.Exception.Message}finally{
        foreach($k in $keys){[Environment]::SetEnvironmentVariable($k,$old[$k],'Process')}
    }
    if($proc){
        $clock=[Diagnostics.Stopwatch]::StartNew()
        while(!$proc.HasExited -and $clock.Elapsed.TotalSeconds -lt $TimeoutSeconds){
            $foreign=@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue|Where-Object {$_.Id -ne $proc.Id})
            if($foreign.Count -gt 0){$failure='Another Eisplanet process appeared; ending only this harness-owned review.';break}
            if($proc.WaitForExit(250)){break}
        }
        if(!$proc.HasExited){
            $timedOut=($null -eq $failure)
            # Only the Process object we started; nothing else on this computer.
            try{$proc.Kill();$proc.WaitForExit(5000)|Out-Null}catch{$failure=$_.Exception.Message}
        }
        if($proc.HasExited){$proc.WaitForExit();Start-Sleep -Milliseconds 250}
    }
    $lines=if(Test-Path -LiteralPath $stderr){@(Get-Content -LiteralPath $stderr)}else{@()}
    $plan=Clean @($lines|Where-Object{$_ -match 'REVIEW VOLUME GROVE PLAN'}|Select-Object -Last 1)
    $actual=Clean @($lines|Where-Object{$_ -match 'REVIEW VOLUME GROVE frame='}|Select-Object -Last 1)
    $volume=Clean @($lines|Where-Object{$_ -match 'REVIEW VOLUME frame='}|Select-Object -Last 1)
    $perf=Clean @($lines|Where-Object{$_ -match 'REVIEW: case=volume:'}|Select-Object -Last 1)
    $errors=Clean @($lines|Where-Object{$_ -match '\bERROR\b|panicked at|Shader compilation|shader.*(failed|invalid)|REVIEW VOLUME .*failed|validation error|DeviceLost'}|Select-Object -First 30)
    $identity=if($actual){[regex]::Match(($actual -join ' '),'actual_id=CandidateId\s*\{[^}]+\}.*?ground=DVec3\([^)]*\)').Value}else{''}
    $releaseOk=if($Before){($actual -join ' ') -match 'no_actual_record' -and ($volume -join ' ') -match 'actual_removed_m3=0\.000000'}else{
        ($actual -join ' ') -match 'stage=Released' -and ($actual -join ' ') -match 'expected_match=true' -and ($actual -join ' ') -match 'mesh_parts=[1-9][0-9]*' -and ($actual -join ' ') -match 'inherited_visible=true'
    }
    $sha=$null;$dims=$null
    if(Test-Path -LiteralPath $png -PathType Leaf){
        $sha=(Get-FileHash -LiteralPath $png -Algorithm SHA256).Hash
        $bytes=[IO.File]::ReadAllBytes($png)
        if($bytes.Length -ge 24){
            $w=([int]$bytes[16]-shl 24)+([int]$bytes[17]-shl 16)+([int]$bytes[18]-shl 8)+[int]$bytes[19]
            $h=([int]$bytes[20]-shl 24)+([int]$bytes[21]-shl 16)+([int]$bytes[22]-shl 8)+[int]$bytes[23]
            $dims="${w}x${h}"
        }
    }
    $exit=if($proc -and $proc.HasExited){$proc.ExitCode}else{$null}
    $ok=(!$timedOut -and !$failure -and $exit -eq 0 -and $dims -eq $Size -and $plan.Count -gt 0 -and $perf.Count -gt 0 -and $errors.Count -eq 0 -and $releaseOk)
    $row=[ordered]@{name=$Name;case=$Case;before=$Before;exit_code=$exit;timeout=$timedOut;execution_failure=$failure;mechanical_capture_ok=$ok;png_size=$dims;png_sha256=$sha;plan=$plan;actual=$actual;identity=$identity;volume=$volume;perf=$perf;errors=$errors}
    $summary.runs+=@($row);Save-Summary
    Write-Host "$Name mechanical=$ok exit=$exit png=$dims"
    Write-Host ($actual -join ' ')
    if($errors){Write-Host ($errors -join "`n")}
    if(!$ok){throw "Mechanical/actual growth verification failed in $Name. Inspect logs; do not certify from a PNG alone."}
    return $row
}
Save-Summary
if($Grove){
    $before=One-Review 'grove-before' 'volume:grove:before' $true
    $ground=One-Review 'grove-ground' 'volume:grove' $false
    $flight=One-Review 'grove-flight' 'volume:grove:flight' $false
    $same=($ground.identity -eq $flight.identity -and $ground.identity.Length -gt 0)
    $summary.paired_identity+=@([ordered]@{biome='grove';same_actual_candidate_pose=$same});Save-Summary
    if(!$same){throw 'Grove ground vs flight identity differs.'}
}else{
    foreach($b in $Biomes){
        $ground=One-Review "$b-ground" "volume:biome:$b" $false
        $flight=One-Review "$b-flight" "volume:biome:${b}:flight" $false
        $same=($ground.identity -eq $flight.identity -and $ground.identity.Length -gt 0)
        $summary.paired_identity+=@([ordered]@{biome=$b;same_actual_candidate_pose=$same});Save-Summary
        if(!$same){throw "Actual seed candidate differs between $b ground and flight."}
    }
}
Write-Host 'Native mechanical/model identity checks complete. Inspect all real PNGs; not a visual or co-op sign-off.'
