#requires -Version 7.0
[CmdletBinding()]
param([string]$Directory=$PSScriptRoot)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$root=[IO.Path]::GetFullPath($Directory)
$manifest=(Get-Content -LiteralPath (Join-Path $root 'manifest.json') -Raw -Encoding utf8)|ConvertFrom-Json -AsHashtable
if($manifest.schema -ne 'eisplanet.local-playtest/v1' -or $manifest.locked -ne $true -or $manifest.profile -ne 'release'){
    throw 'Unerwartetes Versionsmanifest.'
}
$seen=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
foreach($f in $manifest.files){
    $rel=[string]$f.path
    if([IO.Path]::IsPathRooted($rel) -or $rel -match '(^|[/\\])\.\.($|[/\\])|[:\x00-\x1f]' -or !$seen.Add($rel)){
        throw "Ungültiger oder doppelter Manifestpfad: $rel"
    }
    $full=[IO.Path]::GetFullPath([IO.Path]::Combine($root,$rel))
    $prefix=[IO.Path]::TrimEndingDirectorySeparator($root)+[IO.Path]::DirectorySeparatorChar
    if(!$full.StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)){throw "Pfad außerhalb: $rel"}
    $parent=[IO.Path]::GetDirectoryName($full)
    while($parent -and $parent.StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)){
        if((Get-Item -LiteralPath $parent -Force).Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Reparse-Point: $rel"}
        $parent=[IO.Path]::GetDirectoryName($parent)
    }
    $item=Get-Item -LiteralPath $full -Force
    if($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $item.Length -ne $f.bytes){
        throw "Dateigröße oder Typ stimmt nicht: $rel"
    }
    $hash=(Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash
    if($hash -ne $f.sha256){throw "SHA256 stimmt nicht: $rel"}
}
foreach($f in Get-ChildItem -LiteralPath $root -File -Recurse -Force){
    $rel=[IO.Path]::GetRelativePath($root,$f.FullName).Replace('\','/')
    if($rel -ne 'manifest.json' -and !$seen.Contains($rel)){throw "Nicht inventarisierte Datei: $rel"}
}
foreach($p in @('eisplanet.exe','Play-Eisplanet.cmd','assets/balancing.toml','assets/fonts/FiraSans-Regular.ttf',
    'assets/shaders/planet_surface.wesl','assets/shaders/e154_wear_surface.wesl','LICENSES/INDEX.json')){
    if(!$seen.Contains($p)){throw "Pflichtdatei nicht inventarisiert: $p"}
}
Write-Host "OK: $($seen.Count) Dateien, Commit $($manifest.commit), SHA256 vollständig geprüft."
