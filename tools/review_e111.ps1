param(
 [Parameter(Mandatory=$true)][string]$Exe,
 [Parameter(Mandatory=$true)][string]$RunDir,
 [string]$ExpectedSha='', [string]$Commit='unlabelled',
 [ValidatePattern('^\d+x\d+$')][string]$Size='1280x720',
 [ValidateRange(60,300)][int]$TimeoutSeconds=215,
 [switch]$Sequence
)
# Native, ordinary E111 earning. No existing profile, no direct wallet or
# depth mutations, no public network, no shared Cargo. The real first-minute
# review path is untouched and extended only by its explicit E111 opt-in.
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $Exe).Path
$gameDir=[IO.Path]::GetDirectoryName($exe)
$balance=Join-Path $gameDir 'assets\balancing.toml'
$shader=Join-Path $gameDir 'assets\shaders\ice_layers.wesl'
foreach($p in @($balance,$shader)){if(!(Test-Path -LiteralPath $p -PathType Leaf)){throw 'Frozen required game assets missing.'}}
$sha=(Get-FileHash -LiteralPath $exe).Hash
$balanceSha=(Get-FileHash -LiteralPath $balance).Hash
$shaderSha=(Get-FileHash -LiteralPath $shader).Hash
if($ExpectedSha -and $sha -ne $ExpectedSha){throw 'Frozen executable SHA mismatch.'}
$toml=[IO.File]::ReadAllText($balance)
$mat=[regex]::Match($toml,'(?m)^\s*feuerzeug\s*=\s*\{[^}\r\n]*?preis\s*=\s*([0-9._eE+-]+)')
if(!$mat.Success){throw 'Frozen Flame price unavailable.'}
function Number([string]$s){[double]::Parse($s.Replace('_',''),[Globalization.CultureInfo]::InvariantCulture)}
$price=Number $mat.Groups[1].Value
if($price -le 0 -or ![double]::IsFinite($price)){throw 'Frozen Flame price invalid.'}
if(Test-Path -LiteralPath $RunDir){throw 'RunDir must be fresh. No prior evidence or saves overwritten.'}
$root=(New-Item -ItemType Directory -Path $RunDir).FullName
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
$profile=(New-Item -ItemType Directory -Path (Join-Path $root 'userdata')).FullName
'E111 native isolated progression'|Set-Content -LiteralPath (Join-Path $profile 'E111-ISOLATED-REVIEW') -Encoding utf8
$png=Join-Path $root 'view.png'
$rawOut=Join-Path $root 'stdout.private.log';$rawErr=Join-Path $root 'stderr.private.log'
$keys=@('LOCALAPPDATA','APPDATA','XDG_DATA_HOME','EISPLANET_TEST_WORLD','BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG','EISPLANET_REVIEW_CASE','EISPLANET_REVIEW_PNG','EISPLANET_REVIEW_SIZE','EISPLANET_REVIEW_FRAMES','EISPLANET_REVIEW_E111_FLAME','EISPLANET_REVIEW_SEQUENCE','EISPLANET_VOLUME')
$keys=@($keys+@(Get-ChildItem Env:|Where-Object {$_.Name -like 'EISPLANET_*' -or $_.Name -like 'LUNEX_*'}|ForEach-Object {$_.Name})|Sort-Object -Unique)
$old=@{};foreach($k in $keys){$old[$k]=[Environment]::GetEnvironmentVariable($k,'Process')}
$proc=$null;$errorText=$null;$timedOut=$false;$watch=[Diagnostics.Stopwatch]::StartNew()
try{
 foreach($k in $keys){[Environment]::SetEnvironmentVariable($k,$null,'Process')}
 $env:EISPLANET_TEST_WORLD=$root;$env:LOCALAPPDATA=$profile;$env:APPDATA=$profile;$env:XDG_DATA_HOME=$profile;$env:BEVY_ASSET_ROOT=$gameDir;$env:RUST_LOG='info'
 $env:EISPLANET_VOLUME='1';$env:EISPLANET_REVIEW_E111_FLAME='1';$env:EISPLANET_REVIEW_CASE='first-minute'
 $env:EISPLANET_REVIEW_SIZE=$Size;$env:EISPLANET_REVIEW_PNG=$png;$env:EISPLANET_REVIEW_FRAMES='6000'
 if($Sequence){$env:EISPLANET_REVIEW_SEQUENCE=(New-Item -ItemType Directory -Path (Join-Path $root 'frames')).FullName}
 # No --solo: the actual native Solo menu action is required.
 $proc=Start-Process -FilePath $exe -WorkingDirectory $gameDir -ArgumentList @('--volume') -WindowStyle Hidden -RedirectStandardOutput $rawOut -RedirectStandardError $rawErr -PassThru
}catch{$errorText=$_.Exception.Message}finally{
 foreach($k in $keys){[Environment]::SetEnvironmentVariable($k,$old[$k],'Process')}
}
if($proc -and !$proc.WaitForExit($TimeoutSeconds*1000)){
 $timedOut=$true
 # Stop only this owned Process instance.
 try{$proc.Kill();$null=$proc.WaitForExit(5000)}catch{$errorText=$_.Exception.Message}
}
function Safe([string]$s){return ($s -replace [regex]::Escape($gameDir),'<frozen-game>' -replace [regex]::Escape($root),'<review-root>' -replace '(?i)[a-z]:\\users\\[^\\\s]+','<user-home>')}
$logs=@()
foreach($p in @($rawErr,$rawOut)){
 if(Test-Path -LiteralPath $p -PathType Leaf){
  $data=[IO.File]::ReadAllText($p)
  $logs+=@($data -split '\r?\n')
  $name=if($p -eq $rawErr){'stderr.log'}else{'stdout.log'}
  [IO.File]::WriteAllText((Join-Path $root $name),(Safe $data),[Text.UTF8Encoding]::new($false))
  Remove-Item -LiteralPath $p
 }
}
$native=@($logs|Where-Object {$_ -match 'REVIEW: (normal fresh round|normal first walk|native first breath|first tool purchase confirmed|normal sequence affordable|case=first-minute)|REVIEW E111 native (Flame start|new Spark row|Spark|Flame affordable|Flame purchased|progression summary|progression FAILED)'})
$first=@($native|Where-Object {$_ -match 'first tool purchase confirmed from normal income'}|Select-Object -Last 1)
$start=@($native|Where-Object {$_ -match 'native Flame start from actual first buy'}|Select-Object -Last 1)
$done=@($native|Where-Object {$_ -match 'native Flame purchased from ordinary income'}|Select-Object -Last 1)
$summary=@($native|Where-Object {$_ -match 'native progression summary pass=true'}|Select-Object -Last 1)
$errors=@($logs|Where-Object {$_ -match '\bERROR\b|REVIEW E111 native progression FAILED|panicked at|Shader compilation|shader.*(failed|invalid)|validation error|DeviceLost'}|Select-Object -First 30)
$wallet=$null;$walletOk=$false
if($start -and $done){
 $before=[regex]::Match($start[0],'balance=([0-9.]+) earned=([0-9.]+) m3=([0-9.]+) requested_price=([0-9.]+)')
 $after=[regex]::Match($done[0],'after_first_s=([0-9.]+) total_new_earned=([0-9.]+) new_m3=([0-9.]+) paid=([0-9.]+) balance=([0-9.]+)')
 if($before.Success -and $after.Success){
  $wallet=[ordered]@{initial_money=(Number $before.Groups[1].Value);initial_earned=(Number $before.Groups[2].Value);initial_m3=(Number $before.Groups[3].Value);configured_price=$price;after_first_s=(Number $after.Groups[1].Value);actual_new_earned=(Number $after.Groups[2].Value);actual_new_m3=(Number $after.Groups[3].Value);actual_paid=(Number $after.Groups[4].Value);final_money=(Number $after.Groups[5].Value)}
  $walletOk=$wallet.actual_new_earned -gt 0 -and $wallet.actual_new_m3 -gt 0 -and [math]::Abs($wallet.actual_paid-$price) -lt 1e-6 -and [math]::Abs($wallet.initial_money+$wallet.actual_new_earned-$wallet.actual_paid-$wallet.final_money) -lt 1e-6
 }
}
$pngInfo=$null
if(Test-Path -LiteralPath $png -PathType Leaf){
 $fs=[IO.File]::OpenRead($png)
 try{
  $b=[byte[]]::new(24)
  if($fs.Length -gt 1024 -and $fs.Read($b,0,24) -eq 24 -and [Convert]::ToHexString([byte[]]$b[0..7]) -eq '89504E470D0A1A0A'){
   $w=([int]$b[16]-shl 24)+([int]$b[17]-shl 16)+([int]$b[18]-shl 8)+[int]$b[19]
   $h=([int]$b[20]-shl 24)+([int]$b[21]-shl 16)+([int]$b[22]-shl 8)+[int]$b[23]
   $pngInfo=[ordered]@{size="$($w)x$($h)";sha256=(Get-FileHash -LiteralPath $png).Hash}
  }
 }finally{$fs.Dispose()}
}
$unchanged=((Get-FileHash -LiteralPath $exe).Hash -eq $sha -and (Get-FileHash -LiteralPath $balance).Hash -eq $balanceSha -and (Get-FileHash -LiteralPath $shader).Hash -eq $shaderSha)
$exitCode=if($proc -and $proc.HasExited){$proc.ExitCode}else{$null}
$ok=(!$timedOut -and !$errorText -and $exitCode -eq 0 -and $first.Count -gt 0 -and $summary.Count -gt 0 -and $walletOk -and $pngInfo -and $pngInfo.size -eq $Size -and $errors.Count -eq 0 -and $unchanged)
$result=[ordered]@{commit=$Commit;exe_sha256=$sha;balancing_sha256=$balanceSha;shader_sha256=$shaderSha;exit_code=$exitCode;timeout=$timedOut;elapsed_wall_s=[math]::Round($watch.Elapsed.TotalSeconds,2);mechanical_pass=[bool]$ok;frozen_unchanged=$unchanged;wallet_exact=[bool]$walletOk;wallet=$wallet;png=$pngInfo;launch_error=(Safe $errorText);native=@($native|ForEach-Object {Safe $_});errors=@($errors|ForEach-Object {Safe $_});scope='Actual fresh native Solo, ordinary Spark walk/input and paid second tool, no test heat/wallet. Visual screenshot inspection separately required; no human or physical two-PC playtime.'}
$result | ConvertTo-Json -Depth 9 | Set-Content -LiteralPath (Join-Path $root 'results.json') -Encoding utf8
$result | ConvertTo-Json -Depth 9
if(!$ok){exit 1}

