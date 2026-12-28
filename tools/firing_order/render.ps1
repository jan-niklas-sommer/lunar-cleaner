# Render Firing Order to a fresh bench, then apply the CC0 acoustic layers. Requires MinGW and NumPy.
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$build=Join-Path $env:TEMP ('lunex-firing-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $build|Out-Null
$exe=Join-Path $build 'lunex-render.exe'
& g++ -O3 -std=c++17 -static (Join-Path $PSScriptRoot 'lunex_render.cpp') -o $exe -lwinmm -luser32
if($LASTEXITCODE -ne 0){throw 'build failed'}
$sim=Join-Path $build 'sim'
$families=@{g_klasse='road';unimog='road';cessna='air';hovercraft='air';raumschiff='plasma'}
foreach($key in 'g_klasse','unimog','cessna','hovercraft','raumschiff'){
    $dest=Join-Path $sim $families[$key];New-Item -ItemType Directory -Path $dest -Force|Out-Null
    $states=@('idle','load','coast','start','stop')
    if($key -eq 'hovercraft'){$states+='lift'}
    if($key -eq 'raumschiff'){$states+=@('hover','flight')}
    foreach($state in $states){foreach($perspective in 'outside','cabin'){
        & $exe $key $state $perspective (Join-Path $dest "${key}_${state}_${perspective}.wav")
        if($LASTEXITCODE -ne 0){throw "Render failed: $key/$state/$perspective"}
    }}
}
$reference=Join-Path $PSScriptRoot 'reference';New-Item -ItemType Directory -Path $reference -Force|Out-Null
& $exe g_klasse load bay (Join-Path $reference 'g_klasse_load_bay.wav')
if($LASTEXITCODE -ne 0){throw 'bay render failed'}
& python -B (Join-Path $PSScriptRoot 'foley.py') $sim
if($LASTEXITCODE -ne 0){throw 'engine acoustic pass failed'}
& python -B (Join-Path $PSScriptRoot 'render_road_bands.py')
if($LASTEXITCODE -ne 0){throw 'road band render failed'}
& python (Join-Path $PSScriptRoot 'validate.py')
if($LASTEXITCODE -ne 0){throw 'validation failed'}
& python -B (Join-Path $root 'assets/audio/engines/probes/render_probe.py')
if($LASTEXITCODE -ne 0){throw 'probe render failed'}
