# Real local renderer performance comparison. Parent directory must exist. Never overwrites.
param(
 [Parameter(Mandatory=$true)][string]$Exe,
 [Parameter(Mandatory=$true)][string]$OutDir,
 [string]$RepoRoot=(Get-Location).Path,
 [ValidateRange(120,5000)][int]$Frames=600,
 [switch]$RequireNoRustBuilds,
 [switch]$Interleaved
)
$ErrorActionPreference='Stop'
$Exe=(Resolve-Path -LiteralPath $Exe).Path
$RepoRoot=(Resolve-Path -LiteralPath $RepoRoot).Path
$OutDir=[IO.Path]::GetFullPath($OutDir)
if(Test-Path -LiteralPath $OutDir){throw 'Use a new evidence directory'}
if(!(Test-Path -LiteralPath (Split-Path -Parent $OutDir))){throw 'Output parent must exist'}
if(!(Test-Path -LiteralPath (Join-Path $RepoRoot 'assets/nature/manifest.toml'))){throw 'RepoRoot assets missing'}
[void](New-Item $OutDir -ItemType Directory)
[IO.File]::WriteAllText((Join-Path $OutDir 'exe-sha256.txt'),(Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash)
Push-Location $RepoRoot
try {
 $pairs=@(@('base','off','1280x720'),@('base','on','1280x720'),@('forest','on','1280x720'),@('forest','off','1280x720'),@('machines','off','1280x720'),@('machines','on','1280x720'),@('base','on','2520x1080'),@('base','off','2520x1080'))
 if($Interleaved){$pairs=@(@('base','cycle','1280x720'),@('forest','cycle','1280x720'),@('machines','cycle','1280x720'),@('base','cycle','2520x1080'))}
 foreach($t in $pairs){
    if($RequireNoRustBuilds -and (Get-Process -Name cargo,rustc -ErrorAction SilentlyContinue)){throw 'Build processes are active; use a quiet comparison window'}
    $id=$t[0]+'-'+$t[1]+'-'+$t[2]
    Add-Content -LiteralPath (Join-Path $OutDir 'load-context.txt') -Value ("$id before Rust process count="+(@(Get-Process -Name cargo,rustc -ErrorAction SilentlyContinue).Count))
    $out=Join-Path $OutDir $id
    & $Exe $t[0] $t[1] $out $t[2] $Frames 2>&1 | Tee-Object -FilePath (Join-Path $OutDir ($id+'.log'))
    if($LASTEXITCODE -ne 0){throw ('E172 native failure '+$id)}
    if($Interleaved){
       foreach($b in @('block-01-off','block-02-on','block-03-on','block-04-off')){
          if(!(Test-Path -LiteralPath (Join-Path (Join-Path $out $b) 'capture.png'))){throw ('Missing screenshot '+$id+'/'+$b)}
       }
    } elseif(!(Test-Path -LiteralPath (Join-Path $out 'capture.png'))){throw ('Missing screenshot '+$id)}
    Add-Content -LiteralPath (Join-Path $OutDir 'load-context.txt') -Value ("$id after Rust process count="+(@(Get-Process -Name cargo,rustc -ErrorAction SilentlyContinue).Count))
    if($RequireNoRustBuilds -and (Get-Process -Name cargo,rustc -ErrorAction SilentlyContinue)){throw 'A Rust build began during comparison; rerun when quiet'}
    Write-Output "E172_GPU_PASS $id"
 }
} finally { Pop-Location }
