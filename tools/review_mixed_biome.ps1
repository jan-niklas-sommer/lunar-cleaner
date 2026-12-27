# Explicit native E107 mixed-biome review. Separate real Solo processes; no
# synthetic nature placement, profile edits, networking, or concurrent game.
param(
 [Parameter(Mandatory=$true)][string]$Exe,
 [Parameter(Mandatory=$true)][string]$ExpectedSha,
 [Parameter(Mandatory=$true)][string]$RunDir,
 [string]$Commit='unlabelled',[ValidateSet('1280x720','2560x1080')][string]$Size='1280x720',
 [ValidateRange(350,1500)][int]$Frames=720,[ValidateRange(30,180)][int]$TimeoutSeconds=120,
 [switch]$SkipBefore,[switch]$GroundOnly
)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $Exe).Path;$game=[IO.Path]::GetDirectoryName($exe)
$assets=@($exe,(Join-Path $game 'assets\balancing.toml'),(Join-Path $game 'assets\nature\manifest.toml'))
$hash=@($assets|ForEach-Object{(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash})
if($hash[0] -ne $ExpectedSha){throw 'Frozen EXE hash mismatch'}
if(Test-Path -LiteralPath $RunDir){throw 'RunDir must be fresh'}
$root=(New-Item -ItemType Directory -Path $RunDir).FullName
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
$summary=[ordered]@{commit=$Commit;exe_sha256=$hash[0];balancing_sha256=$hash[1];nature_sha256=$hash[2];seed=42;size=$Size;frames=$Frames;runs=@();same_pair=$null;frozen_unchanged=$null}
function SaveManifest {$summary|ConvertTo-Json -Depth 10|Set-Content -LiteralPath "$root\results.json" -Encoding utf8}
function Clean([string[]]$lines) {@($lines|ForEach-Object{$_ -replace [regex]::Escape($game),'<frozen-game>' -replace [regex]::Escape($root),'<review-root>' -replace '(?i)[a-z]:\\users\\[^\\\s]+','<user-home>'})}
function Num([string]$n){[double]::Parse($n,[Globalization.CultureInfo]::InvariantCulture)}
function Capture([string]$name,[string]$case,[bool]$before){
 if(@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue).Count){throw 'Another game is already running; do not touch it'}
 $dir=(New-Item -ItemType Directory -Path (Join-Path $root $name)).FullName
 $profile=(New-Item -ItemType Directory -Path (Join-Path $dir 'profile')).FullName
 $png=Join-Path $dir 'view.png';$err=Join-Path $dir 'stderr.log';$out=Join-Path $dir 'stdout.log'
 $envKeys=@('LOCALAPPDATA','APPDATA','XDG_DATA_HOME','EISPLANET_TEST_WORLD','BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG','EISPLANET_VOLUME','EISPLANET_REVIEW_CASE','EISPLANET_REVIEW_PNG','EISPLANET_REVIEW_SIZE','EISPLANET_REVIEW_SEED','EISPLANET_REVIEW_FRAMES')
 $envKeys=@($envKeys+@(Get-ChildItem Env: |Where-Object {$_.Name -like 'EISPLANET_*' -or $_.Name -like 'LUNEX_*'}|ForEach-Object {$_.Name})|Sort-Object -Unique)
 $old=@{};foreach($k in $envKeys){$old[$k]=[Environment]::GetEnvironmentVariable($k,'Process')}
 $proc=$null;$failure=$null;$timedOut=$false
 try{
  foreach($k in $envKeys){[Environment]::SetEnvironmentVariable($k,$null,'Process')}
  $env:EISPLANET_TEST_WORLD=$root;$env:LOCALAPPDATA=$profile;$env:APPDATA=$profile;$env:XDG_DATA_HOME=$profile;$env:BEVY_ASSET_ROOT=$game;$env:RUST_LOG='info';$env:EISPLANET_VOLUME='1'
  $env:EISPLANET_REVIEW_PNG=$png;$env:EISPLANET_REVIEW_CASE=$case;$env:EISPLANET_REVIEW_SIZE=$Size;$env:EISPLANET_REVIEW_SEED='42';$env:EISPLANET_REVIEW_FRAMES=[string]$Frames
  $proc=Start-Process -FilePath $exe -WorkingDirectory $game -ArgumentList @('--solo','--volume') -WindowStyle Hidden -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
 }catch{$failure=$_.Exception.Message}finally{foreach($k in $envKeys){[Environment]::SetEnvironmentVariable($k,$old[$k],'Process')}}
 if($proc){
  $clock=[Diagnostics.Stopwatch]::StartNew()
  while(!$proc.HasExited -and $clock.Elapsed.TotalSeconds -lt $TimeoutSeconds){
   if(@(Get-Process -Name eisplanet -ErrorAction SilentlyContinue|Where-Object{$_.Id -ne $proc.Id}).Count){$failure='Another Eisplanet process appeared; releasing GPU by stopping only this harness-owned process';break}
   if($proc.WaitForExit(250)){break}
  }
  if(!$proc.HasExited){$timedOut=($null -eq $failure);try{$proc.Kill();$proc.WaitForExit(5000)|Out-Null}catch{$failure=$_.Exception.Message}}
  if($proc.HasExited){$proc.WaitForExit();Start-Sleep -Milliseconds 250}
 }
 $lines=if(Test-Path -LiteralPath $err){@(Get-Content -LiteralPath $err)}else{@()}
 $plan=@(Clean @($lines|Where-Object {$_ -match 'REVIEW MIX PLAN i='}|Select-Object -Last 2))
 $edge=Clean @($lines|Where-Object {$_ -match 'REVIEW MIX EDGE'}|Select-Object -Last 1)
 $actual=@();foreach($i in 0,1){$actual+=@(Clean @($lines|Where-Object{$_ -match "REVIEW MIX ACTUAL frame=\d+ i=$i "}|Select-Object -Last 1))}
 $last=Clean @($lines|Where-Object{$_ -match 'REVIEW MIX FRAME'}|Select-Object -Last 1)
 $perf=Clean @($lines|Where-Object{$_ -match 'REVIEW: case=volume:mixed'}|Select-Object -Last 1)
 $errors=@(Clean @($lines|Where-Object{$_ -match '\bERROR\b|panicked at|Shader compilation|shader.*(failed|invalid)|REVIEW MIX FAILED|validation error|DeviceLost'}|Select-Object -First 30))
 $width=[regex]::Match(($edge -join ' '),'boundary_width_m=([0-9.]+)').Groups[1].Value
 $boundary=[regex]::Match(($edge -join ' '),'boundary_l1=([0-9.]+)').Groups[1].Value
 $step=[regex]::Match(($edge -join ' '),'max_sample_l1=([0-9.]+)').Groups[1].Value
 $hex=[regex]::Match(($edge -join ' '),'a=(\d+) b=(\d+)')
 $edgeOk=$hex.Success -and $hex.Groups[1].Value -ne $hex.Groups[2].Value -and $width -and $boundary -and $step -and (Num $width) -gt 0 -and (Num $width) -lt 0.001 -and (Num $boundary) -lt 0.005 -and (Num $step) -lt 0.20
 $identity=@();$releaseOk=$actual.Count -eq 2
 foreach($a in $actual){
   if($before){$releaseOk=$releaseOk -and $a -match 'no_actual_record'}else{
    $releaseOk=$releaseOk -and $a -match 'stage=Released' -and $a -match 'match=true' -and $a -match 'ground_delta_m=0\.000000000' -and $a -match 'mesh_parts=[1-9][0-9]*' -and $a -match 'visible=true'
    $m=[regex]::Match($a,'id=CandidateId \{[^}]+\}.*?ground=DVec3\([^)]*\).*?scale=[\d.]+');if(!$m.Success){$releaseOk=$false}else{$identity+=@($m.Value)}
   }
 }
 $volume=[regex]::Match(($last -join ' '),'removed_m3=([0-9.]+) earned=([0-9.]+)')
 $ledgerOk=$volume.Success -and $(if($before){(Num $volume.Groups[1].Value) -eq 0 -and (Num $volume.Groups[2].Value) -eq 0}else{(Num $volume.Groups[1].Value) -gt 0 -and (Num $volume.Groups[2].Value) -gt 0})
 $sha=$null;$dims=$null;if(Test-Path -LiteralPath $png){$sha=(Get-FileHash -LiteralPath $png).Hash;$bytes=[IO.File]::ReadAllBytes($png);if($bytes.Length -ge 24){$w=([int]$bytes[16]-shl 24)+([int]$bytes[17]-shl 16)+([int]$bytes[18]-shl 8)+[int]$bytes[19];$h=([int]$bytes[20]-shl 24)+([int]$bytes[21]-shl 16)+([int]$bytes[22]-shl 8)+[int]$bytes[23];$dims="${w}x${h}"}}
 $exit=if($proc -and $proc.HasExited){$proc.ExitCode}else{$null}
 $ok=(!$failure -and !$timedOut -and $exit -eq 0 -and $dims -eq $Size -and $plan.Count -eq 2 -and $edgeOk -and $ledgerOk -and $releaseOk -and $perf -and !$errors.Count)
 $row=[ordered]@{name=$name;case=$case;before=$before;exit=$exit;timeout=$timedOut;failure=$failure;mechanical_ok=$ok;png_size=$dims;png_sha256=$sha;plan=$plan;edge=$edge;actual=$actual;identity=$identity;last=$last;perf=$perf;errors=$errors}
 $summary.runs+=@($row);SaveManifest
 Write-Host "$name exit=$exit mechanical=$ok dims=$dims";Write-Host ($edge -join ' ');Write-Host ($actual -join "`n")
 if(!$ok){throw "Mechanical mixed-zone verification failed: $name"}
 return $row
}
# GroundOnly is a narrow repeat of the old *ground* scene, not a new
# visual/flight identity proof. Validate against the preserved real manifest.
$referenceGround=$null
if($GroundOnly){
 $referencePath=Join-Path $PSScriptRoot '../docs/review/e107/16009ac/results.json'
 $reference=Get-Content -LiteralPath $referencePath -Raw -Encoding utf8|ConvertFrom-Json
 $groundRows=@($reference.runs|Where-Object {$_.name -eq 'ground' -and $_.case -eq 'volume:mixed' -and $_.mechanical_ok -and -not $_.before})
 if($reference.commit -ne '16009ac' -or $reference.seed -ne 42 -or !$reference.frozen_unchanged -or !$reference.same_pair -or $groundRows.Count -ne 1 -or $groundRows[0].identity.Count -ne 2){throw 'Missing exact historical mixed-zone ground identity reference'}
 $referenceGround=$groundRows[0]
 $summary['ground_only']=$true
 $summary['reference_commit']=$reference.commit
 $summary['reference_ground_png_sha256']=$referenceGround.png_sha256
 $summary['reference_pair_match']=$null
}
SaveManifest
if(!$SkipBefore){$before=Capture 'before' 'volume:mixed:before' $true}
$ground=Capture 'ground' 'volume:mixed' $false
if($GroundOnly){
 # same_pair stays null: no actual ground-vs-flight comparison occurred.
 # Only candidate identity/anchor/scale must match, not image pixels; the
 # new screenshot is explicitly a visual recheck after terrain corrections.
 $summary.reference_pair_match=($ground.identity.Count -eq 2 -and ($ground.identity -join "`n") -ceq ($referenceGround.identity -join "`n"))
 $identityOk=$summary.reference_pair_match
}else{
 $flight=Capture 'flight' 'volume:mixed:flight' $false
 $summary.same_pair=($ground.identity.Count -eq 2 -and $flight.identity.Count -eq 2 -and ($ground.identity -join "`n") -eq ($flight.identity -join "`n"))
 $identityOk=$summary.same_pair
}
$after=@($assets|ForEach-Object{(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash})
$summary.frozen_unchanged=(($hash -join ',') -eq ($after -join ','));SaveManifest
if(!$identityOk -or !$summary.frozen_unchanged){throw 'Actual candidate pair/frozen assets changed'}
if($GroundOnly){
 Write-Host 'Mechanical native ground-only ecotone recheck complete; historical exact pair confirmed. Inspect current real PNG, no new flight/coop sign-off.'
}else{
 Write-Host 'Mechanical native ecotone checks complete. Inspect real PNGs and separate E99 geometry issue; this is not co-op sign-off.'
}
