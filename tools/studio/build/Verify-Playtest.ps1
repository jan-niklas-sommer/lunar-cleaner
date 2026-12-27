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

# E234: the inventory proves bytes, not whether the required notices were selected.
# These anchors are independent of the packaging allowlist and work offline in a fresh extraction.
function Require-File([string]$Path) {
    if (!$seen.Contains($Path)) {throw "Pflichtbeilage nicht inventarisiert: $Path"}
    if ((Get-Item -LiteralPath (Join-Path $root $Path)).Length -eq 0) {throw "Leere Pflichtbeilage: $Path"}
}
function Require-Reference([string]$From,[string]$Literal,[string]$Dest) {
    Require-File $From
    if (![IO.File]::ReadAllText((Join-Path $root $From)).Contains($Literal)) {
        throw "Fehlender Quellenverweis in $From auf $Literal"
    }
    Require-File $Dest
}
function Require-Original([string]$Path,[string]$Expected) {
    Require-File $Path
    # Compare complete original texts, ignoring Windows vs. Git line endings only.
    $bytes=[IO.File]::ReadAllBytes((Join-Path $root $Path))
    $utf8=[Text.UTF8Encoding]::new($false,$true)
    $text=$utf8.GetString($bytes).Replace("`r`n","`n")
    $sha=[Security.Cryptography.SHA256]::Create()
    try {$actual=([BitConverter]::ToString($sha.ComputeHash($utf8.GetBytes($text)))).Replace('-','')}
    finally {$sha.Dispose()}
    if ($actual -ne $Expected) {throw "Original-Lizenztext abweichend: $Path"}
}
Require-File 'assets/fonts/FiraSans-Bold.ttf'
Require-File 'assets/fonts/FiraMono-Medium.ttf'
$fonts='assets/fonts/QUELLE.md'
Require-Reference $fonts 'FiraSans-License.txt' 'assets/fonts/FiraSans-License.txt'
Require-Reference $fonts 'FiraMono-License.txt' 'assets/fonts/FiraMono-License.txt'
Require-Original 'assets/fonts/FiraSans-License.txt' 'CE5303DCECB360DAB738CC93ECF5D1483855F9FC9347938CC1949BEB0EB132B7'
Require-Original 'assets/fonts/FiraMono-License.txt' '587DD9548304FD421CD254F7550BD101C1250FFC95417F2F7F92D55B44ECBE53'
foreach ($file in 'assets/licenses/bevy-planet-engine-0.1.1.txt','assets/licenses/fastnoise-lite-1.1.1.txt','LICENSES/README.txt') {Require-File $file}
# Require credits for the actual families shipped; no editor-only evidence or repository-only tooling.
$groups=[ordered]@{
  '^assets/audio/.+\.(wav|ogg|mp3|flac)$'='assets/audio/CREDITS.md'
  '^assets/audio/engines/(.+\.(wav|ogg|mp3|flac)|mix\.toml)$'='assets/audio/engines/CREDITS.md'
  '^assets/audio/ice_layers/.+\.wav$'='assets/audio/ice_layers/README.md'
  '^assets/nature/.+\.glb$'='assets/nature/README.md'
  '^assets/ui/catalog/.+\.png$'='assets/ui/catalog/QUELLE.md'
  '^assets/ui/svg/equipment/raster/.+\.png$'='assets/ui/svg/equipment/README.md'
}
foreach ($family in 'menu','rewards','tools','world') {$groups["^assets/audio/$family/.+\.wav$"]="assets/audio/$family/CREDITS.md"}
foreach ($family in 'foundation','heater','status') {$groups["^assets/ui/svg/$family/raster/.+\.png$"]="assets/ui/svg/$family/CREDITS.md"}
foreach($family in 'bots','early','heavy','home_base','jetpack','player','registry','supply','terrain','transport','work') {
    $groups["^assets/models/$family/.+\.glb$"]="assets/models/$family/README.md"
}
foreach($family in 'common','station','tech','vehicles','wear') {
    $groups["^assets/materials/trims/$family/.+\.(ktx2|png|rgba8)$"]="assets/materials/trims/$family/README.md"
}
foreach ($pattern in $groups.Keys) {if ($seen -match $pattern) {Require-File $groups[$pattern]}}
if ($seen.Contains('assets/audio/engines/CREDITS.md')) {
    $firing='tools/firing_order/upstream/LICENSE'
    Require-Reference 'assets/audio/engines/CREDITS.md' $firing $firing
    Require-Original $firing 'D081BE759A9544893EA05607D304C3831B3B3CD20509B1575733F3A9B9C45CAD'
}
if ($seen.Contains('assets/audio/CREDITS.md')) {Require-Reference 'assets/audio/CREDITS.md' 'engines/CREDITS.md' 'assets/audio/engines/CREDITS.md'}
if ($seen.Contains('assets/nature/README.md')) {Require-Reference 'assets/nature/README.md' 'manifest.toml' 'assets/nature/manifest.toml'}

# The Cargo index points to per-component notices and their original or explicitly labeled
# substitute files. Manifest membership alone did not catch a missing notice with a fresh manifest.
$readJson={param($path) return ,([Newtonsoft.Json.Linq.JToken]::Parse([IO.File]::ReadAllText((Join-Path $root $path))))}
$index=& $readJson 'LICENSES/INDEX.json'
$entries=[Collections.Generic.List[Newtonsoft.Json.Linq.JToken]]::new()
if($index -is [Newtonsoft.Json.Linq.JArray]) {
    foreach($component in $index) {$entries.Add($component)}
} elseif($index -is [Newtonsoft.Json.Linq.JObject]) {
    # Write-Licenses serializes a one-component index as an object in a minimal build.
    $entries.Add($index)
} else {throw 'Ungueltige Struktur des Lizenzindex.'}
if (!$entries.Count -or !$manifest.Contains('dependency_notices') -or $manifest.dependency_notices -ne $entries.Count) {
    throw 'Anzahl der Dependency-Notices stimmt nicht.'
}
$legal=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
foreach($p in 'LICENSES/README.txt','LICENSES/INDEX.json'){[void]$legal.Add($p)}
function Add-NoticeFile([string]$Prefix,[string]$Leaf) {
    if (!$Leaf -or $Leaf -match '[/\\:\x00-\x1f]' -or $Leaf -in @('.','..')) {throw "Unbrauchbarer Beilagename: $Leaf"}
    $rel="$Prefix/$Leaf"
    Require-File $rel
    [void]$legal.Add($rel)
}
foreach($entry in $entries){
    $name=[string]$entry['name'];$version=[string]$entry['version']
    if($name -notmatch '^[a-zA-Z0-9_-]+$' -or $version -notmatch '^[a-zA-Z0-9][a-zA-Z0-9.+_-]*$' -or
       !([uri]::IsWellFormedUriString([string]$entry['source'],[UriKind]::Absolute)) -or [string]$entry['source'] -notmatch '^https?://') {
        throw "Ungueltige Komponentenherkunft: $name $version"
    }
    $prefix="LICENSES/$name-$version"
    if($legal.Contains("$prefix/NOTICE.json")) {throw "Doppelte Komponentenangabe: $prefix"}
    Add-NoticeFile $prefix 'NOTICE.json'
    $notice=& $readJson "$prefix/NOTICE.json"
    if(![Newtonsoft.Json.Linq.JToken]::DeepEquals($entry,$notice)) {throw "NOTICE.json widerspricht Lizenzindex: $prefix"}
    if($entry['local_original_files'].Count + $entry['standard_texts'].Count -le 0){throw "Keine Lizenztexte referenziert: $prefix"}
    foreach($file in $entry['local_original_files']) {Add-NoticeFile $prefix ([string]$file)}
    foreach($item in $entry['standard_texts']) {Add-NoticeFile $prefix ([string]$item['file'])}
    if([bool]$entry['notice_excerpt'].Value){Add-NoticeFile $prefix 'UPSTREAM-NOTICE-EXCERPT.txt'}
}
foreach($p in $seen){if($p.StartsWith('LICENSES/',[StringComparison]::OrdinalIgnoreCase) -and !$legal.Contains($p)){throw "Nicht im Lizenzindex verknuepft: $p"}}

Write-Host "OK: $($seen.Count) Dateien, Commit $($manifest.commit), SHA256 vollständig geprüft."
