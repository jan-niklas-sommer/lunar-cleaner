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
$canonical=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
foreach($f in $manifest.files){
    $rel=[string]$f.path
    # Paths in the package contract are literal, slash-separated relative names.
    # Reject aliases (including Win32 trailing spaces/dots and case duplicates)
    # before doing any filesystem lookup or evaluating the Studio allowlist.
    if($f.path -isnot [string] -or !$rel -or [IO.Path]::IsPathRooted($rel) -or
       $rel -match '^[\/]|\/$|//|[\\:\x00-\x1f<>|?*]|[. ](/|$)' -or !$seen.Add($rel)){
        throw "Ungültiger oder doppelter Manifestpfad: $rel"
    }
    [void]$canonical.Add($rel)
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
    if($rel -cne 'manifest.json' -and !$canonical.Contains($rel)){throw "Nicht inventarisierte Datei (exakter Pfad): $rel"}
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
function Require-Original([string]$Path,[string]$Expected,[string]$Kind='Original-Lizenztext') {
    Require-File $Path
    # Compare complete original texts, ignoring Windows vs. Git line endings only.
    $bytes=[IO.File]::ReadAllBytes((Join-Path $root $Path))
    $utf8=[Text.UTF8Encoding]::new($false,$true)
    $text=$utf8.GetString($bytes).Replace("`r`n","`n")
    $sha=[Security.Cryptography.SHA256]::Create()
    try {$actual=([BitConverter]::ToString($sha.ComputeHash($utf8.GetBytes($text)))).Replace('-','')}
    finally {$sha.Dispose()}
    if ($actual -ne $Expected) {throw "${Kind} abweichend: $Path"}
}
# E236: independent offline closure of the actual activated triplets. The manifest
# has proven the file bytes above, but is not a trusted statement of what belongs.
# Pin ordinal path + lowercase SHA256 + LF per GLB. The README has a separate
# full-text Git-LF pin. Update only after checking the production slot candidate.
$e236Prefix='assets/models/e226/'
$e236Readme=$e236Prefix+'README.md'
if(!$canonical.Contains($e236Readme)){throw "E236: Familienprovenienz fehlt: $e236Readme"}
Require-Original $e236Readme 'FB2E9FFFD269B9A4C809054E05BBE6670E481ECCB173287DF71D89A4DE81D83F' 'E236 Familienprovenienz'
$e236Rows=[Collections.Generic.List[string]]::new()
foreach($item in $manifest.files){
    $path=[string]$item.path
    if($path.StartsWith('art/',[StringComparison]::OrdinalIgnoreCase)){throw "E236: Raw-Art ist kein Runtime-Export: $path"}
    if(!$path.StartsWith($e236Prefix,[StringComparison]::OrdinalIgnoreCase) -or $path -ceq $e236Readme){continue}
    if($path -cnotmatch '^assets/models/e226/[a-z0-9_]+_lod[012]\.glb$'){throw "E236: Unerwarteter Familienpfad: $path"}
    foreach($level in 0..2){
        $needed=$path -creplace '_lod[012]\.glb$',"_lod$level.glb"
        if(!$canonical.Contains($needed)){throw "E236: Unvollstaendiges Modell-Tripel: $needed"}
    }
    $e236Rows.Add($path+':'+([string]$item.sha256).ToLowerInvariant()+"`n")
}
$e236Rows.Sort([StringComparer]::Ordinal)
$modelDigest=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes([string]::Concat($e236Rows.ToArray()))))
if($modelDigest -cne 'E1E9B05F69443CCADFCA44194F7FE0A3EE8DBC26F722EF2CE5CB668A843DBCE6'){
    throw 'E236: Aktive Modellnamen/GLB-Bytes entsprechen nicht dem freigegebenen Produktionssatz.'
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

# E191/E235 runtime contract. The packaged source metadata is NOT derived from
# the payload inventory. The trusted verifier pins its original Git-LF bytes
# (CRLF tolerated for Windows checkout) independently of both packaged manifests.
# Any deliberate contract change must update this pin in the same source commit
# as tools/e191_runtime_assets.json and the corresponding packager/tests.
# E234 Cozy candidate: 11 original base assets + exactly 450 PNGs;
# ambience stays six. No wildcard/path-family can substitute for this pin.
# Integrate ONLY with the confirmed Core source contract, not provisionally.
$contractPath='tools/e191_runtime_assets.json'
if (!$canonical.Contains($contractPath)) {throw "Runtime-Vertrag nicht exakt inventarisiert: $contractPath"}
Require-Original $contractPath 'B4681618F3A5C3C4B2ECC63BC01C33974FD8052DAAA726A59C93874B7A33C659' 'Runtime-Vertrag'
$contract=[IO.File]::ReadAllText((Join-Path $root $contractPath))|ConvertFrom-Json -AsHashtable
if ($contract.Count -ne 3 -or $contract.schema -cne 'eisplanet.e191-runtime-assets/v1' -or
    $contract.base -isnot [array] -or $contract.ambience -isnot [array] -or
    $contract.base.Count -ne 461 -or $contract.ambience.Count -ne 6) {
    throw 'Unerwartete Struktur des Runtime-Vertrags.'
}
$runtime=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
foreach ($p in @($contract.base)+@($contract.ambience)) {
    if ($p -isnot [string] -or $p -cnotmatch '^assets/studio/(?:[A-Za-z0-9_-]+/)+[A-Za-z0-9_.-]+$' -or
        $p -match '[. ](/|$)' -or !$runtime.Add($p)) {throw "Ungueltiger oder doppelter Runtime-Vertrags-Pfad: $p"}
    if (!$canonical.Contains($p)) {throw "Runtime-Pflichtasset nicht exakt inventarisiert: $p"}
    Require-File $p
}
foreach ($p in $canonical) {
    if ($p.StartsWith('assets/studio/',[StringComparison]::OrdinalIgnoreCase) -and !$runtime.Contains($p)) {
        throw "Nicht freigegebene Studio-Datei: $p"
    }
}
# E169/E176/E179 and E180 source documents are mandatory in the exact contract.
# E180 names additional retained project credits; keep them even if a future
# inventory omits the corresponding ordinary audio asset family.
$ambienceCredits='assets/studio/ambience/CREDITS.md'
Require-Reference $ambienceCredits '../../audio/world/CREDITS.md' 'assets/audio/world/CREDITS.md'
Require-Reference $ambienceCredits '../../audio/ice_layers/README.md' 'assets/audio/ice_layers/README.md'
Require-Reference $ambienceCredits '../../audio/engines/CREDITS.md' 'assets/audio/engines/CREDITS.md'
Require-Reference $ambienceCredits 'tools/firing_order/upstream/LICENSE' 'tools/firing_order/upstream/LICENSE'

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
