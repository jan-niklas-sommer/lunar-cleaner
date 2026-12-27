#requires -Version 7.0
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-Sha([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Write-Utf8([string]$Path, [string]$Text) {
    [IO.File]::WriteAllText($Path,$Text,[Text.UTF8Encoding]::new($false))
}
function Get-SafePath([string]$Root,[string]$Relative) {
    if ([IO.Path]::IsPathRooted($Relative) -or $Relative -match '(^|[/\\])\.\.($|[/\\])' -or
        $Relative -match '[:\x00-\x1f]' -or !$Relative) { throw "Unsicherer relativer Pfad: $Relative" }
    $p=[IO.Path]::GetFullPath([IO.Path]::Combine($Root,$Relative))
    $prefix=[IO.Path]::TrimEndingDirectorySeparator($Root)+[IO.Path]::DirectorySeparatorChar
    if (!$p.StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)) {throw "Pfad außerhalb: $Relative"}
    $p
}
function Assert-NoReparse([string]$Path) {
    $p=$Path
    while ($p) {
        if (Test-Path -LiteralPath $p) {
            $item=Get-Item -LiteralPath $p -Force
            if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {throw "Reparse-Point nicht zulässig: $p"}
        }
        $p=[IO.Path]::GetDirectoryName($p)
    }
}
function Copy-Safe([string]$Source,[string]$Dest) {
    Assert-NoReparse $Source
    if (!(Test-Path -LiteralPath $Source -PathType Leaf)) {throw "Datei fehlt: $Source"}
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($Dest))|Out-Null
    [IO.File]::Copy($Source,$Dest,$false)
}
function Get-Git([string]$Root,[string[]]$Arguments) {
    $r=& git -C $Root @Arguments
    if ($LASTEXITCODE -ne 0) {throw "git fehlgeschlagen: $Arguments"}
    $r
}
function Assert-Source([string]$Root,[string]$Commit) {
    if ((Get-Git $Root @('rev-parse','HEAD')) -ne $Commit) {throw 'HEAD änderte sich während der Paketierung.'}
    # build.rs stamps the cleanliness of the entire checkout, not just compiled inputs.
    # The runtime allowlist and packaging/verification scripts are build inputs as well.
    $dirty=Get-Git $Root @('status','--porcelain','--untracked-files=all')
    if ($dirty) {throw "Buildquellen müssen mit Commit übereinstimmen:`n$($dirty -join "`n")"}
}
function Get-RuntimeAssetPlan([string]$Repo,[string]$Commit) {
    $contract='tools/e191_runtime_assets.json'
    $path=Get-SafePath $Repo $contract
    Assert-NoReparse $path
    if(!(Test-Path -LiteralPath $path -PathType Leaf)){throw "E191-Laufzeitvertrag fehlt: $contract"}
    # The current production contract is independently reviewed. Normalize only Git/Windows
    # line endings, not names/order/content; intentionally changing it needs verifier review too.
    $utf8=[Text.UTF8Encoding]::new($false,$true)
    $raw=$utf8.GetString([IO.File]::ReadAllBytes($path))
    $expected='b4681618f3a5c3c4b2ecc63bc01c33974fd8052daaa726a59c93874b7a33c659'
    $digest=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($utf8.GetBytes($raw.Replace("`r`n","`n")))).ToLowerInvariant()
    if($digest -cne $expected){throw "Geänderter E191-Laufzeitvertrag: $contract; Plan und Verifier gemeinsam aktualisieren."}
    $data=$raw|ConvertFrom-Json -AsHashtable
    if($data -isnot [System.Collections.IDictionary] -or $data.Count -ne 3 -or
       $data['schema'] -cne 'eisplanet.e191-runtime-assets/v1' -or
       $data['base'] -isnot [array] -or $data['ambience'] -isnot [array] -or
       $data['base'].Count -ne 461 -or $data['ambience'].Count -ne 6){throw "Ungültiger E191-Laufzeitvertrag: $contract"}
    $unique=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $studio=@($data['base']+$data['ambience'])
    foreach($p in $studio){
        if($p -isnot [string] -or $p -cnotmatch '^assets/studio/(?:[A-Za-z0-9_-]+/)+[A-Za-z0-9_.-]+\.(?:wesl|wgsl|png|wav|md|json)$' -or !$unique.Add($p)){
            throw "Ungültiger oder doppelter E191-Laufzeitpfad: $p"
        }
    }
    # Exact case, regular Git blobs only; a dirty, missing, symlink or untracked file
    # cannot be accepted by virtue of its name. Query Git's exact identities rather
    # than passing 468 individual paths on a Windows command line (32k limit).
    # Enumerating tree entries here does NOT grant inclusion to any other Studio asset.
    $names=@($contract)+$studio
    $requested=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach($p in $names){[void]$requested.Add($p)}
    $gitBlobs=[Collections.Generic.Dictionary[string,string]]::new([StringComparer]::Ordinal)
    foreach($row in (Get-Git $Repo @('-c','core.quotepath=false','ls-tree','-r',$Commit,'--','assets/studio',$contract))){
        if($row -cmatch '^100(?:644|755) blob ([a-f0-9]{40,64})\t(.+)$' -and $requested.Contains($Matches[2])){
            $gitBlobs.Add($Matches[2],$Matches[1])
        }
    }
    $hashes=[Collections.Generic.Dictionary[string,string]]::new([StringComparer]::Ordinal)
    foreach($p in $names){
        if(!$gitBlobs.ContainsKey($p)){throw "E191-Pflichtpfad nicht exakt in Git: $p"}
        $file=Get-SafePath $Repo $p
        Assert-NoReparse $file
        if(!(Test-Path -LiteralPath $file -PathType Leaf) -or (Get-Item -LiteralPath $file).Length -eq 0){throw "E191-Pflichtdatei fehlt oder leer: $p"}
        $hashes.Add($p,(Get-Sha $file))
    }
    # hash-object applies the repository filters for each relative stdin path,
    # as for the former individual --path invocation. Bound process overhead;
    # preserve path ordering and test every result against its exact committed blob.
    $actual=@($names | & git -C $Repo hash-object --stdin-paths)
    if($LASTEXITCODE -ne 0 -or $actual.Count -ne $names.Count){throw 'E191-Git-Blobprüfung unvollständig.'}
    for($i=0;$i -lt $names.Count;$i++){
        if($actual[$i] -cne $gitBlobs[$names[$i]]){throw "E191-Pflichtdatei weicht von Git ab: $($names[$i])"}
    }
    [ordered]@{Contract=$contract;Studio=@($studio|Sort-Object -CaseSensitive);Hashes=$hashes}
}
# Original legal documents only: names vary (LICENSE-MIT, FiraSans-License.txt,
# OFL.txt). Accept the legal basename in a runtime asset family, not a whole
# source tree and not arbitrary *license* or *README* files in the repository.
function Test-AssetNoticeName([string]$Path) {
    if ($Path -notmatch '^assets/(audio|fonts|ui|nature|models|materials)/') {return $false}
    $name=[IO.Path]::GetFileName($Path)
    if ([IO.Path]::GetExtension($name) -notin @('.md','.txt','')) {return $false}
    # Preserve the original LICENSE*/NOTICE* prefix rules as well as common
    # suffix forms and bare OFL/COPYING/COPYRIGHT notices.
    $name -match '^(?:CREDITS\.(?:md|txt)|QUELLE\.(?:md|txt)|LICEN[CS]E.*|NOTICE.*|(?:[^/]+[-_.])?(?:LICEN[CS]E|NOTICE|OFL|COPYING|COPYRIGHT)(?:[-_.].*)?)$'
}
# The model adapter is independent of the exact 467-entry E191 Studio allowlist.
# Compare the production slot literals in the requested Git revision (not tests)
# with the regular Git blobs we ship. Do not copy drafts/unused models.
function Get-RegisteredModelExports([string]$Repo,[string]$Commit) {
    $owners=@('src/models/early.rs','src/models/heavy.rs','src/models/transport.rs','src/models/work.rs')
    $sources=@(Get-Git $Repo (@('ls-tree','-r','--name-only',$Commit,'--')+$owners))
    $rows=@(Get-Git $Repo @('ls-tree','-r',$Commit,'--','assets/models/e226'))
    # E234 also exercises the planner against a synthetic, asset-only repository.
    if(!$rows.Count -and !$sources.Count -and !(Get-Git $Repo @('ls-tree',$Commit,'--','Cargo.toml'))){return}
    if($sources.Count -ne $owners.Count){throw 'E236: Produktionsquellen der Modell-Slots fehlen.'}
    $expected=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach($src in $sources){
        $rust=(Get-Git $Repo @('show',("${Commit}:$src"))) -join "`n"
        $rust=[regex]::Replace($rust,'(?s)/\*.*?\*/|(?m)//[^\n]*','')
        $rust=($rust -csplit '(?m)^\s*#\[cfg\(test\)\]',2)[0]
        foreach($m in [regex]::Matches($rust,'"models/e226/([^"]+)"')){
            if($m.Groups[1].Value -cnotmatch '^[a-z0-9_]+_lod[012]\.glb$'){throw "E236: unerwartete Modellreferenz in ${src}: $m"}
            [void]$expected.Add('assets/models/e226/'+$m.Groups[1].Value)
        }
    }
    if(!$expected.Count){throw 'E236: Kein aktives Produktionsmodell gefunden.'}
    foreach($path in $expected){
        foreach($level in 0..2){
            $needed=$path -creplace '_lod[012]\.glb$',"_lod$level.glb"
            if(!$expected.Contains($needed)){throw "E236: Unvollstaendiger produktiver Slot: $needed"}
        }
    }
    [void]$expected.Add('assets/models/e226/README.md')
    $gitBlobs=[Collections.Generic.Dictionary[string,string]]::new([StringComparer]::Ordinal)
    foreach($row in $rows){
        if($row -cnotmatch '^100(?:644|755) blob ([a-f0-9]{40,64})\t(.+)$'){throw "E236: Kein regulaerer Git-Blob: $row"}
        $rel=$Matches[2];$blob=$Matches[1]
        if(!$expected.Contains($rel)){throw "E236: Nicht registrierter Export oder fremde Familienbeilage: $rel"}
        $gitBlobs.Add($rel,$blob)
    }
    $ordered=[string[]]@($expected);[Array]::Sort($ordered,[StringComparer]::Ordinal)
    foreach($rel in $ordered){
        if(!$gitBlobs.ContainsKey($rel)){throw "E236: Aktiver Export/Familienprovenienz fehlt im Git-Baum: $rel"}
        $full=Get-SafePath $Repo $rel;Assert-NoReparse $full
        if(!(Test-Path -LiteralPath $full -PathType Leaf)){throw "E236: Export nicht lokal vorhanden: $rel"}
    }
    $actual=@($ordered | & git -C $Repo hash-object --stdin-paths)
    if($LASTEXITCODE -ne 0 -or $actual.Count -ne $ordered.Count){throw 'E236: Git-Blobpruefung unvollstaendig.'}
    for($i=0;$i -lt $ordered.Count;$i++){
        if($actual[$i] -cne $gitBlobs[$ordered[$i]]){throw "E236: Export stimmt nicht mit angefordertem Commit ueberein: $($ordered[$i])"}
    }
    $ordered
}
function Get-AssetPlan([string]$Repo,[string]$Commit) {
    $runtime=Get-RuntimeAssetPlan $Repo $Commit
    $activeModels=@(Get-RegisteredModelExports $Repo $Commit)
    $tracked=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $keep=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach($p in (Get-Git $Repo @('-c','core.quotepath=false','ls-tree','-r','--name-only',$Commit,'--','assets'))) {
        $p=$p.Replace('\','/')
        if (!$tracked.Add($p)) {throw "Doppelter Pfad in Git: $p"}
        # Whitelist only actual exported/consumed asset families. Artist sources, screenshots,
        # engine probes, generated audio sidecars, test fixtures and Studio drafts are excluded.
        if ($p -match '^assets/(studio|private|saves|screenshots)/' -or
            $p -match '/(probes|preview[s]?|vehicle_previews|raw|source[s]?|review|proof[s]?|tests?|fixtures?)/' -or
            $p -match '/(preview_sheet|contact_sheet|bevy_contact)\.') {continue}
        $yes=$p -eq 'assets/balancing.toml' -or $p -eq 'assets/nature/manifest.toml' -or
             $p -eq 'assets/audio/engines/mix.toml' -or
             $p -match '^assets/audio/[^.]+\.(wav|ogg|mp3|flac)$' -or
             $p -match '^assets/fonts/[^/]+\.(ttf|otf)$' -or
             $p -match '^assets/shaders/.+\.(wesl|wgsl)$' -or
             $p -match '^assets/(models|nature)/.+\.glb$' -or
             $p -match '^assets/materials/.+\.(png|ktx2|rgba8)$' -or
             $p -match '^assets/ui/(catalog|svg/.+/raster)/.+\.png$' -or
             $p -match '^assets/licenses/[^/]+\.txt$' -or
             (Test-AssetNoticeName $p) -or
             $p -eq 'assets/nature/README.md' -or $p -eq 'assets/ui/catalog/QUELLE.md' -or
             $p -eq 'assets/audio/ice_layers/README.md'
        if ($yes) {[void]$keep.Add($p)}
    }
    # Some original family provenance accompanies a runtime export as README.md
    # rather than CREDITS.md (equipment cites the model sources and catalog;
    # station decals cite the two Fira families). Only pair with shipped assets.
    $sourceDocs=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach($p in $keep) {
        if ($p -match '^(assets/(?:models/[^/]+|materials/trims/[^/]+))/.+\.(?:glb|png|ktx2|rgba8)$') {
            $candidate=$Matches[1]+'/README.md'
            if ($tracked.Contains($candidate)) { [void]$sourceDocs.Add($candidate) }
        }
        if ($p -match '^assets/ui/svg/equipment/raster/.+\.png$') { [void]$sourceDocs.Add('assets/ui/svg/equipment/README.md') }
    }
    foreach($p in $activeModels){[void]$keep.Add($p)}
    foreach($doc in $sourceDocs) {
        if (!$tracked.Contains($doc)) {throw "Asset-Quellnachweis fehlt in Git: $doc"}
        [void]$keep.Add($doc)
    }
    # The production registry explicitly consumes these exact Studio paths. No general
    # Studio directory rules, source files, unregistered Cozy alternatives or previews are shipped.
    foreach($p in $runtime.Studio){[void]$keep.Add($p)}
    [void]$keep.Add($runtime.Contract)
    # The shipped engine credits literally name this original MIT notice. Keep
    # its exact repo-relative path; do NOT open a general tools/ packaging rule.
    $engineNotice='tools/firing_order/upstream/LICENSE'
    if ((Get-Git $Repo @('ls-tree','-r','--name-only',$Commit,'--',$engineNotice)) -cne $engineNotice) {
        throw "Referenzierte Originalbeilage fehlt in Git: $engineNotice"
    }
    [void]$keep.Add($engineNotice)
    # GLB external references are an explicit transitive closure, not a generic directory copy.
    $refs=@()
    foreach($p in @($keep|Where-Object {$_ -match '\.glb$'}|Sort-Object)) {
        $path=Get-SafePath $Repo $p
        Assert-NoReparse $path
        $f=[IO.File]::OpenRead($path);$reader=[IO.BinaryReader]::new($f)
        try {
            if ($reader.ReadUInt32() -ne 0x46546C67 -or $reader.ReadUInt32() -ne 2 -or $reader.ReadUInt32() -ne $f.Length) {throw "Ungültiges GLB: $p"}
            $n=$reader.ReadUInt32(); if($n -gt 64MB -or $reader.ReadUInt32() -ne 0x4E4F534A){throw "Ungültiger GLB JSON-Chunk: $p"}
            $json=[Text.Encoding]::UTF8.GetString($reader.ReadBytes([int]$n))|ConvertFrom-Json -AsHashtable
        } finally {$reader.Dispose();$f.Dispose()}
        foreach($entry in (@($json['images']|Where-Object {$_})+@($json['buffers']|Where-Object {$_}))) {
            if (!$entry.Contains('uri')) {continue}
            $uri=[string]$entry.uri
            if ($uri.StartsWith('data:',[StringComparison]::OrdinalIgnoreCase)) {continue}
            $uri=[Uri]::UnescapeDataString($uri)
            if ([IO.Path]::IsPathRooted($uri) -or $uri -match '[:?#\x00-\x1f]') {throw "Externe/absolute GLB-URI in ${p}: $uri"}
            $resolved=[IO.Path]::GetFullPath([IO.Path]::Combine([IO.Path]::GetDirectoryName($path),$uri))
            $relative=[IO.Path]::GetRelativePath($Repo,$resolved).Replace('\','/')
            if ($relative -notmatch '^assets/(materials|models|nature)/.+\.(png|jpe?g|ktx2|bin|webp)$' -or
                $relative -match '/(studio|raw|sources?|saves|review|private|tests?|proofs?)/' -or !$tracked.Contains($relative)) {
                throw "GLB-Verweis ist nicht freigegeben/getrackt: $p -> $uri"
            }
            [void]$keep.Add($relative);$refs+=@([ordered]@{model=$p;resource=$relative})
        }
    }
    $required=@('assets/balancing.toml','assets/fonts/FiraSans-Regular.ttf','assets/shaders/planet_surface.wesl',
        'assets/shaders/e154_wear_surface.wesl','assets/audio/engines/mix.toml','assets/nature/manifest.toml',
        'assets/models/transport/g_klasse.glb','assets/materials/trims/vehicles/base_color.png',
        'assets/fonts/FiraSans-Bold.ttf','assets/fonts/FiraMono-Medium.ttf','assets/fonts/QUELLE.md',
        'assets/fonts/FiraSans-License.txt','assets/fonts/FiraMono-License.txt','assets/audio/engines/CREDITS.md',
        'assets/audio/CREDITS.md','assets/nature/README.md','assets/licenses/fastnoise-lite-1.1.1.txt',
        'assets/licenses/bevy-planet-engine-0.1.1.txt','assets/audio/world/CREDITS.md','assets/audio/ice_layers/README.md')
    foreach($p in $required){if(!$keep.Contains($p)){throw "Pflichtasset fehlt: $p"}}
    [ordered]@{Files=@($keep|Sort-Object -CaseSensitive);Refs=$refs;Tracked=$tracked.Count;
        ActiveModelExports=$activeModels;RuntimeStudioFiles=$runtime.Studio;RuntimeContractPath=$runtime.Contract;RuntimeHashes=$runtime.Hashes}
}
function Get-LicenseFiles([string]$Root) {
    @(Get-ChildItem -LiteralPath $Root -File -Force|Where-Object { $_.Name -match '^(licen[cs]e|copying|notice|copyright|unlicense|licensing)([._-].*)?$' }|Sort-Object Name)
}
function Write-Licenses([hashtable]$Metadata,[string]$Repo,[string]$Stage) {
    $licenseRoot=Join-Path $Stage 'LICENSES'
    [IO.Directory]::CreateDirectory($licenseRoot)|Out-Null
    $index=@()
    $fallbackMap=@{
        MIT=@('bevy','LICENSE-MIT');'Apache-2.0'=@('bevy','LICENSE-APACHE');
        'MIT-0'=@('encase','LICENSE');'BSL-1.0'=@('error-code','LICENSE')
    }
    foreach($pkg in @($Metadata.packages|Sort-Object name,version)) {
        if (!$pkg.source) {
            if ($pkg.name -ne 'eisplanet') {throw "Unbekannte lokale Abhängigkeit: $($pkg.name)"}
            continue
        }
        if (!$pkg.license -and !$pkg.license_file) {throw "Abhängigkeit ohne Lizenzangabe: $($pkg.name)"}
        $base=[IO.Path]::GetDirectoryName([string]$pkg.manifest_path)
        $folder=Join-Path $licenseRoot "$($pkg.name)-$($pkg.version)"
        [IO.Directory]::CreateDirectory($folder)|Out-Null
        $actual=@(Get-LicenseFiles $base)
        if(Test-Path -LiteralPath (Join-Path $base 'licenses') -PathType Container){
            $actual+=@(Get-ChildItem -LiteralPath (Join-Path $base 'licenses') -File|Where-Object {$_.Extension -in @('.txt','.md','')})
        }
        # The pinned Git workspace bevy_lunex declares its license at the Git checkout root.
        if(!$actual -and $pkg.source.StartsWith('git+')){
            $parent=[IO.Path]::GetDirectoryName($base)
            $checkout=(Get-Git $base @('rev-parse','--show-toplevel')).Replace('/','\')
            while($parent -and !$actual -and ($parent -eq $checkout -or $parent.StartsWith($checkout+'\',[StringComparison]::OrdinalIgnoreCase))){
                $actual=@(Get-LicenseFiles $parent)
                if($parent -eq $checkout){break}
                $parent=[IO.Path]::GetDirectoryName($parent)
            }
        }
        if($pkg.license_file){
            $declared=Get-Item -LiteralPath ([IO.Path]::GetFullPath([IO.Path]::Combine($base,[string]$pkg.license_file)))
            if(!$declared.PSIsContainer -and $declared.FullName -notin @($actual|ForEach-Object {$_.FullName})) {$actual+=@($declared)}
        }
        $sourceType=if($pkg.source.StartsWith('registry+')){'registry'}else{'git'}
        $sourceUrl=if($sourceType -eq 'registry'){"https://crates.io/api/v1/crates/$($pkg.name)/$($pkg.version)/download"}else{$pkg.source.Substring(4)}
        $e=[ordered]@{name=$pkg.name;version=$pkg.version;license=$pkg.license;authors=@($pkg.authors);
             source=$sourceUrl;repository=$pkg.repository;local_original_files=@();standard_texts=@();notice_excerpt=$false;vcs_revision=$null;vcs_package_path=$null}
        $vcsFile=Join-Path $base '.cargo_vcs_info.json'
        if(Test-Path -LiteralPath $vcsFile -PathType Leaf){
            $vcs=(Get-Content -LiteralPath $vcsFile -Raw -Encoding utf8)|ConvertFrom-Json -AsHashtable
            if($vcs['git'] -and $vcs.git['sha1']){$e.vcs_revision=$vcs.git.sha1}
            if($vcs.Contains('path_in_vcs')){$e.vcs_package_path=$vcs.path_in_vcs}
        }
        foreach($item in $actual) {
            $dest=Join-Path $folder $item.Name
            if(Test-Path -LiteralPath $dest){if((Get-Sha $dest) -ne (Get-Sha $item.FullName)){throw "Widersprüchliche Lizenzdateien: $($pkg.name) $($item.Name)"}}
            else {Copy-Safe $item.FullName $dest}
            $e.local_original_files+=@($item.Name)
        }
        if(!$actual) {
            if($pkg.name -eq 'fastnoise-lite' -and $pkg.version -eq '1.1.1'){
                Copy-Safe (Join-Path $Repo 'assets/licenses/fastnoise-lite-1.1.1.txt') (Join-Path $folder 'LICENSE-project-retained.txt')
                $e.local_original_files+=@('LICENSE-project-retained.txt')
            }else{
                # Several upstream crates publish only Cargo's SPDX declaration. Retain the
                # supplied authors, exact source URL and verbatim standard texts. Do not invent
                # copyright notices or pretend a standard text is a crate-specific file.
                $ids=@([regex]::Matches([string]$pkg.license,'[A-Za-z0-9][A-Za-z0-9.+-]*')|ForEach-Object {$_.Value}|Where-Object {$_ -notin @('AND','OR','WITH')}|Sort-Object -Unique)
                foreach($id in $ids){
                    if(!$fallbackMap.ContainsKey($id)){throw "Lizenz ohne lokale Original- oder Referenzdatei: $($pkg.name) $id"}
                    $pair=$fallbackMap[$id];$example=@($Metadata.packages|Where-Object {$_.name -eq $pair[0]})[0]
                    $path=Join-Path ([IO.Path]::GetDirectoryName([string]$example.manifest_path)) $pair[1]
                    $name="STANDARD-$id.txt";Copy-Safe $path (Join-Path $folder $name);$e.standard_texts+=@([ordered]@{file=$name;reference_package="$($example.name) $($example.version)"})
                }
                $notices=@()
                foreach($candidate in @('README.md','src/lib.rs','src/main.rs')){
                    $path=Join-Path $base $candidate
                    if(Test-Path -LiteralPath $path -PathType Leaf){
                        $lines=Get-Content -LiteralPath $path -Encoding utf8 -TotalCount 200
                        $notices+=@($lines|Where-Object {$_ -match '(?i)^\s*(//[/!]?\s*)?copyright\b|\bcopyright\s*(\(c\)|©)'}|Select-Object -First 12)
                    }
                }
                if($notices.Count){Write-Utf8 (Join-Path $folder 'UPSTREAM-NOTICE-EXCERPT.txt') ($notices -join "`n");$e.notice_excerpt=$true}
            }
        }
        Write-Utf8 (Join-Path $folder 'NOTICE.json') ($e|ConvertTo-Json -Depth 6)
        $index+=@($e)
    }
    Write-Utf8 (Join-Path $licenseRoot 'INDEX.json') ($index|ConvertTo-Json -Depth 8)
    Write-Utf8 (Join-Path $licenseRoot 'README.txt') @"
Licenses for the locked Windows-target Cargo resolution. Package license expressions
may offer a license choice. All available original notices are retained, and
standard texts for crates declaring an SPDX license without a packaged license
file are clearly marked with the reference crate and original source URL.
The index also includes build-time packages conservatively. Exact sources:
see each NOTICE.json. For MPL-2.0 and any other applicable source obligations,
retain the listed exact upstream source URL; before redistribution review any
additional obligations and upstream notices. No source checkout is distributed.
Project asset credits and font licenses remain at assets/...
This is a local playtest bundle, not publication or an automatic license clearance.
"@
    $index.Count
}
function Get-PeImports([string]$Path) {
    $b=[IO.File]::ReadAllBytes($Path)
    if($b.Length -lt 256 -or [BitConverter]::ToUInt16($b,0) -ne 0x5A4D){throw 'Kein PE-Exe.'}
    $pe=[BitConverter]::ToInt32($b,60)
    if($pe -lt 0 -or $pe+256 -gt $b.Length -or [BitConverter]::ToUInt32($b,$pe) -ne 0x4550 -or
       [BitConverter]::ToUInt16($b,$pe+4) -ne 0x8664){throw 'PE-Exe ist nicht Windows x64.'}
    $n=[BitConverter]::ToUInt16($b,$pe+6);$op=$pe+24
    if([BitConverter]::ToUInt16($b,$op) -ne 0x20B){throw 'Kein PE32+.'}
    $sections=$op+[BitConverter]::ToUInt16($b,$pe+20)
    $map={
        param([uint32]$rva)
        for($i=0;$i -lt $n;$i++){
            $s=$sections+40*$i;$va=[BitConverter]::ToUInt32($b,$s+12);$size=[BitConverter]::ToUInt32($b,$s+16)
            if($rva -ge $va -and $rva-$va -lt $size){return [int]([BitConverter]::ToUInt32($b,$s+20)+$rva-$va)}
        }
        throw "PE-RVA unaufgelöst: $rva"
    }
    $rva=[BitConverter]::ToUInt32($b,$op+120)
    if(!$rva){return @()}
    $offset=&$map $rva;$names=@()
    for($i=0;$i -lt 1024;$i++){
        $idx=$offset+20*$i;$nameRva=[BitConverter]::ToUInt32($b,$idx+12)
        if(!$nameRva){break}
        $start=&$map $nameRva;$end=$start
        while($end -lt $b.Length -and $b[$end] -ne 0 -and $end-$start -lt 256){$end++}
        $name=[Text.Encoding]::ASCII.GetString($b,$start,$end-$start).ToLowerInvariant()
        if($name -notmatch '^[a-z0-9_.-]+\.dll$'){throw "Ungültiger PE-Import: $name"}
        $names+=@($name)
    }
    @($names|Sort-Object -Unique)
}
function Assert-Archive([string]$Zip,[string]$ManifestPath){
    $manifest=(Get-Content -LiteralPath $ManifestPath -Raw -Encoding utf8)|ConvertFrom-Json -AsHashtable
    $expected=@{}
    foreach($f in $manifest.files){$expected[$f.path]=@{bytes=$f.bytes;sha256=$f.sha256}}
    $expected['manifest.json']=@{bytes=(Get-Item -LiteralPath $ManifestPath).Length;sha256=(Get-Sha $ManifestPath)}
    $archive=[IO.Compression.ZipFile]::OpenRead($Zip)
    $found=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    try{
        foreach($e in $archive.Entries){
            $rel=$e.FullName.Replace('\','/')
            if($rel.EndsWith('/')){continue} # ZipFile can emit empty directory entries
            if(!$expected.ContainsKey($rel) -or !$found.Add($rel)){throw "Unerwarteter ZIP-Eintrag: $rel"}
            if($e.Length -ne $expected[$rel].bytes){throw "ZIP-Dateigröße stimmt nicht: $rel"}
            $s=$e.Open();try{$hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($s)).ToLowerInvariant()}finally{$s.Dispose()}
            if($hash -ne $expected[$rel].sha256){throw "ZIP-Hash stimmt nicht: $rel"}
        }
        if($found.Count -ne $expected.Count){throw 'ZIP ist unvollständig.'}
    } finally {$archive.Dispose()}
    Write-Host "OK: $($found.Count) ZIP-Dateien einschließlich Manifest."
}
