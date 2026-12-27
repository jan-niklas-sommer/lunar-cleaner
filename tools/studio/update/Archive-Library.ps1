#requires -Version 7.0
# E186: local ZIP trust, path validation and selection. No network or execution of package files.
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$script:MaxFiles=25000
$script:MaxArchive=4GB
$script:MaxExtracted=8GB
$script:MaxEntry=2GB
$script:MaxManifest=16MB
$script:RequiredFiles=@('eisplanet.exe','Play-Eisplanet.cmd','Verify-Playtest.ps1','START-HERE.txt',
    'assets/balancing.toml','assets/fonts/FiraSans-Regular.ttf','assets/shaders/planet_surface.wesl',
    'assets/shaders/e154_wear_surface.wesl','LICENSES/INDEX.json')

function Get-E186Sha([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Test-E186Hash([string]$Hash) { $Hash -cmatch '^[0-9a-fA-F]{64}$' }
function Assert-E186NoReparse([string]$Path) {
    $p=[IO.Path]::GetFullPath($Path)
    while($p){
        $item=Get-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue
        if($item -and ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Reparse-Point nicht zulässig: $p"}
        $p=[IO.Path]::GetDirectoryName($p)
    }
}
function Get-E186LocalPath([string]$Path) {
    if(!$Path -or $Path -match '^[\\/]{2}|^[a-zA-Z]+://|^[a-zA-Z]:($|[^\\/])' ){throw "Kein lokaler Dateipfad: $Path"}
    $p=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($Path))
    if($p -notmatch '^[A-Za-z]:[\\/]' -or ([IO.DriveInfo]::new([IO.Path]::GetPathRoot($p))).DriveType -notin @([IO.DriveType]::Fixed,[IO.DriveType]::Removable)){
        throw 'UNC/Netzlaufwerke oder nichtlokale Pfade sind nicht zulässig.'
    }
    if($p.Length -gt 3){Assert-E186RelativePath ($p.Substring(3).Replace('\','/').TrimEnd('/'))}
    Assert-E186NoReparse $p
    $p
}
function Test-E186Overlap([string]$A,[string]$B){
    $pa=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($A))
    $pb=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($B))
    $pa.Equals($pb,[StringComparison]::OrdinalIgnoreCase) -or
      $pa.StartsWith($pb+'\',[StringComparison]::OrdinalIgnoreCase) -or
      $pb.StartsWith($pa+'\',[StringComparison]::OrdinalIgnoreCase)
}
function Get-E186InstallRoot([string]$Path){
    $root=Get-E186LocalPath $Path
    if([IO.Path]::GetPathRoot($root) -eq $root){throw 'Kein Laufwerkswurzelordner.'}
    # Never use the actual shared game-save directory, system folders or the updater checkout.
    $protected=@($env:WINDIR,$env:ProgramFiles,${env:ProgramFiles(x86)},$env:ProgramData,$PSScriptRoot)
    foreach($base in @($env:LOCALAPPDATA,$env:APPDATA,$env:XDG_DATA_HOME)){
        if($base){$protected+=@(Join-Path $base 'Eisplanet')}
    }
    $repo=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../..'))
    if(Test-Path -LiteralPath (Join-Path $repo '.git')){$protected+=@($repo)}
    foreach($p in $protected|Where-Object {$_}){if(Test-E186Overlap $root $p){throw "Installationsordner überlappt geschützten Bereich: $p"}}
    $root
}
function Assert-E186RelativePath([string]$Path){
    # E171 writes canonical slash-separated ZIP names. Windows aliases, ADS,
    # reserved names and normalization/case collisions are rejected before writes.
    if(!$Path -or $Path.Length -gt 240 -or $Path -match '[\\:<>""|?*\x00-\x1f\x7f]' -or
       $Path.StartsWith('/') -or $Path.EndsWith('/') -or
       $Path -cne $Path.Normalize([Text.NormalizationForm]::FormC)){
        throw "Unerlaubter ZIP-/Manifestpfad: $Path"
    }
    foreach($part in $Path.Split('/')){
        if(!$part -or $part -in @('.','..') -or $part.Length -gt 255 -or
           $part.EndsWith('.') -or $part.EndsWith(' ') -or
           ($part.Split('.')[0].TrimEnd(' ')) -match '^(CON|PRN|AUX|NUL|CLOCK\$|CONIN\$|CONOUT\$|COM[1-9¹²³]|LPT[1-9¹²³])$'){
            throw "Unerlaubtes Windows-Pfadsegment: $part"
        }
    }
}
function Get-E186Child([string]$Root,[string]$Relative){
    $Root=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($Root))
    Assert-E186RelativePath $Relative
    $p=[IO.Path]::GetFullPath([IO.Path]::Combine($Root,$Relative))
    if(!$p.StartsWith([IO.Path]::TrimEndingDirectorySeparator($Root)+'\',[StringComparison]::OrdinalIgnoreCase)){throw "Pfadflucht: $Relative"}
    $p
}
function Test-E186AllowedPayload([string]$Path){
    if($Path -cin @('eisplanet.exe','Play-Eisplanet.cmd','Verify-Playtest.ps1','START-HERE.txt','manifest.json')){return $true}
    if($Path -cmatch '^LICENSES/(INDEX\.json|README\.txt)$'){return $true}
    if($Path -cmatch '^LICENSES/[^/]+/[^/]+$'){
        $name=$Path.Split('/')[-1]
        return ($name -match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT|UNLICENSE|LICENSING|STANDARD-|UPSTREAM-NOTICE-EXCERPT)' -and
          $name -notmatch '\.(exe|com|bat|cmd|ps1|dll|msi|vbs|js|scr|lnk|reg|hta|py|rs)$')
    }
    if($Path -cmatch '^assets/(balancing\.toml|nature/manifest\.toml|audio/engines/mix\.toml)$'){return $true}
    if($Path -notmatch '^assets/(audio|fonts|licenses|materials|models|nature|shaders|ui)/.+\.(wav|ogg|mp3|flac|ttf|otf|wesl|wgsl|glb|png|jpe?g|ktx2|rgba8|bin|webp|md|txt)$'){return $false}
    if($Path -match '/(saves?|userdata|profiles?|private|credentials?|secrets?|raw|source[s]?|proof[s]?|review|probes|preview[s]?|vehicle_previews|tests?)/'){return $false}
    $true
}
function Read-E186Version([string]$Version){
    if($Version -cnotmatch '^(0|[1-9][0-9]{0,15})\.(0|[1-9][0-9]{0,15})\.(0|[1-9][0-9]{0,15})(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$' -or $Version.Length -gt 80){
        throw "Ungültige semantische Version: $Version"
    }
    $parts=@([long]$Matches[1],[long]$Matches[2],[long]$Matches[3])
    $pre=@()
    if($Matches.ContainsKey(4)){$pre=@($Matches[4].Split('.'))}
    foreach($id in $pre){if($id -match '^0[0-9]+$'){throw "Ungültiger numerischer Prerelease: $Version"}}
    [ordered]@{core=$parts;pre=@($pre);version=$Version}
}
function Compare-E186Version([string]$A,[string]$B){
    $x=Read-E186Version $A;$y=Read-E186Version $B
    for($i=0;$i -lt 3;$i++){if($x.core[$i] -ne $y.core[$i]){return $x.core[$i].CompareTo($y.core[$i])}}
    if(!$x.pre.Count -and !$y.pre.Count){return 0}
    if(!$x.pre.Count){return 1};if(!$y.pre.Count){return -1}
    for($i=0;$i -lt [Math]::Min($x.pre.Count,$y.pre.Count);$i++){
        $a=$x.pre[$i];$b=$y.pre[$i];if($a -ceq $b){continue}
        $an=$a -cmatch '^[0-9]+$';$bn=$b -cmatch '^[0-9]+$'
        if($an -and $bn){if($a.Length -ne $b.Length){return $a.Length.CompareTo($b.Length)};return [StringComparer]::Ordinal.Compare($a,$b)}
        if($an){return -1};if($bn){return 1}
        return [StringComparer]::Ordinal.Compare($a,$b)
    }
    $x.pre.Count.CompareTo($y.pre.Count)
}
function Read-E186Manifest([byte[]]$Bytes){
    if(!$Bytes.Length -or $Bytes.Length -gt $script:MaxManifest){throw 'Manifestgröße ungültig.'}
    $utf8=[Text.UTF8Encoding]::new($false,$true)
    $text=$utf8.GetString($Bytes)
    # Strictly parse JSON, including case-insensitive duplicate property rejection.
    $doc=[Text.Json.JsonDocument]::Parse($text)
    function Assert-ObjectUnique([Text.Json.JsonElement]$Node){
        if($Node.ValueKind -eq [Text.Json.JsonValueKind]::Object){
            $names=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
            foreach($prop in $Node.EnumerateObject()){
                if(!$names.Add($prop.Name)){throw "Doppelte JSON-Eigenschaft: $($prop.Name)"}
                Assert-ObjectUnique $prop.Value
            }
        } elseif($Node.ValueKind -eq [Text.Json.JsonValueKind]::Array){
            foreach($v in $Node.EnumerateArray()){Assert-ObjectUnique $v}
        }
    }
    try{Assert-ObjectUnique $doc.RootElement}finally{$doc.Dispose()}
    $m=$text|ConvertFrom-Json -AsHashtable -Depth 20
    if($m.schema -cne 'eisplanet.local-playtest/v1' -or $m.project -cne 'Eisplanet' -or $m.profile -cne 'release' -or
       $m.target -cne 'x86_64-pc-windows-msvc' -or $m.locked -isnot [bool] -or !$m.locked -or
       [string]$m.commit -cnotmatch '^[0-9a-f]{40}([0-9a-f]{24})?$' -or !(Test-E186Hash $m.source_lock_sha256)){
        throw 'Kein kompatibles gelocktes E171-Windows-Release-Manifest.'
    }
    Read-E186Version ([string]$m.version)|Out-Null
    if(!$m.files -or $m.files.Count -gt $script:MaxFiles){throw 'Manifest-Dateianzahl ungültig.'}
    $map=[Collections.Generic.Dictionary[string,object]]::new([StringComparer]::OrdinalIgnoreCase)
    $dirs=[Collections.Generic.Dictionary[string,string]]::new([StringComparer]::OrdinalIgnoreCase)
    $total=[long]0
    foreach($f in $m.files){
        if($f.path -isnot [string]){throw 'Falscher Manifest-Dateipfadtyp.'}
        $rel=$f.path;Assert-E186RelativePath $rel
        if($rel -ieq 'manifest.json' -or !(Test-E186AllowedPayload $rel)){throw "Nicht erlaubte Paketdatei: $rel"}
        if($f.bytes -isnot [long] -and $f.bytes -isnot [int]){throw "Ungültige Dateigröße: $rel"}
        if($f.bytes -lt 0 -or $f.bytes -gt $script:MaxEntry -or !(Test-E186Hash $f.sha256)){throw "Dateigröße/Hash ungültig: $rel"}
        if($map.ContainsKey($rel)){throw "Doppelter Manifestpfad: $rel"}
        if($dirs.ContainsKey($rel)){throw "Datei/Ordner-Konflikt: $rel"}
        $segments=$rel.Split('/')
        for($i=1;$i -lt $segments.Count;$i++){
            $prefix=$segments[0..($i-1)] -join '/'
            if($map.ContainsKey($prefix)){throw "Datei/Ordner-Konflikt: $prefix"}
            if($dirs.ContainsKey($prefix)){
                if($dirs[$prefix] -cne $prefix){throw "Ordner-Groß-/Kleinschreibung kollidiert: $prefix"}
            }else{$dirs.Add($prefix,$prefix)}
        }
        $map.Add($rel,[ordered]@{path=$rel;bytes=[long]$f.bytes;sha256=$f.sha256.ToLowerInvariant()});$total+=[long]$f.bytes
        if($total -gt $script:MaxExtracted){throw 'Entpacktes Paket zu groß.'}
    }
    foreach($required in $script:RequiredFiles){if(!$map.ContainsKey($required) -or $map[$required].path -cne $required){throw "Pflichtdatei fehlt: $required"}}
    [ordered]@{Manifest=$m;Files=$map;Directories=$dirs;Bytes=$total;Sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Bytes)).ToLowerInvariant()}
}
function Copy-E186Stream([IO.Stream]$InputStream,[long]$ExpectedBytes,[IO.Stream]$OutputStream=$null){
    $buffer=[byte[]]::new([int][Math]::Max(1,[Math]::Min(1MB,$ExpectedBytes)));$count=[long]0
    $hash=[Security.Cryptography.IncrementalHash]::CreateHash([Security.Cryptography.HashAlgorithmName]::SHA256)
    try{
        while(($n=$InputStream.Read($buffer,0,$buffer.Length)) -gt 0){
            $count+=$n
            if($count -gt $ExpectedBytes){throw 'ZIP-Daten überschreiten deklarierte Größe.'}
            $hash.AppendData($buffer,0,$n)
            if($OutputStream){$OutputStream.Write($buffer,0,$n)}
        }
        if($count -ne $ExpectedBytes){throw 'ZIP-Daten sind unvollständig.'}
        [Convert]::ToHexString($hash.GetHashAndReset()).ToLowerInvariant()
    }finally{$hash.Dispose()}
}
function Read-E186ZipManifest([IO.Compression.ZipArchiveEntry]$Entry){
    if($Entry.Length -le 0 -or $Entry.Length -gt $script:MaxManifest){throw 'ZIP-Manifestgröße ungültig.'}
    $ms=[IO.MemoryStream]::new();$s=$Entry.Open()
    try{Copy-E186Stream $s $Entry.Length $ms|Out-Null;Read-E186Manifest $ms.ToArray()}finally{$s.Dispose();$ms.Dispose()}
}
function Open-E186Archive([string]$Archive,[string]$ExpectedSha256){
    if(!(Test-E186Hash $ExpectedSha256)){throw 'Eine separat vertrauenswürdig erhaltene SHA256-Prüfsumme ist erforderlich.'}
    $path=Get-E186LocalPath $Archive
    if([IO.Path]::GetExtension($path) -ine '.zip'){throw 'Nur ausdrücklich ausgewählte lokale E171-ZIP-Pakete.'}
    $stream=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
    $zip=$null
    try{
        if($stream.Length -le 0 -or $stream.Length -gt $script:MaxArchive){throw 'ZIP-Größe ungültig.'}
        $sha=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($stream)).ToLowerInvariant()
        if($sha -ine $ExpectedSha256){throw 'Vertrauenswürdig erhaltene Archiv-SHA256 stimmt nicht.'}
        $stream.Position=0
        $zip=[IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Read,$true)
        if($zip.Entries.Count -lt 2 -or $zip.Entries.Count -gt $script:MaxFiles+1){throw 'ZIP-Dateianzahl ungültig.'}
        $entries=[Collections.Generic.Dictionary[string,IO.Compression.ZipArchiveEntry]]::new([StringComparer]::OrdinalIgnoreCase)
        foreach($e in $zip.Entries){
            $rel=$e.FullName;Assert-E186RelativePath $rel
            $flags=[long]$e.ExternalAttributes -band 0xffffffffL
            $mode=($flags -shr 16) -band 0xF000
            if(($flags -band 0x400) -or $mode -notin @(0,0x8000) -or ($flags -band 0x10)){
                throw "ZIP-Symlink, Reparse-Point oder Sonderdatei: $rel"
            }
            if($entries.ContainsKey($rel)){throw "Doppelter ZIP-Pfad: $rel"}
            if($e.Length -lt 0 -or $e.Length -gt $script:MaxEntry){throw "ZIP-Dateigröße ungültig: $rel"}
            $entries.Add($rel,$e)
        }
        if(!$entries.ContainsKey('manifest.json') -or $entries['manifest.json'].FullName -cne 'manifest.json'){throw 'ZIP-Manifest fehlt.'}
        $manifest=Read-E186ZipManifest $entries['manifest.json']
        if($entries.Count -ne $manifest.Files.Count+1){throw 'ZIP-Dateianzahl und Manifest unterscheiden sich.'}
        foreach($f in $manifest.Files.Values){
            if(!$entries.ContainsKey($f.path) -or $entries[$f.path].FullName -cne $f.path){throw "ZIP-Datei fehlt/abweichender Name: $($f.path)"}
            $e=$entries[$f.path];if($e.Length -ne $f.bytes){throw "ZIP-Dateigröße widerspricht Manifest: $($f.path)"}
            $s=$e.Open();try{$actual=Copy-E186Stream $s $f.bytes}finally{$s.Dispose()}
            if($actual -cne $f.sha256){throw "ZIP-Dateiinhalt stimmt nicht: $($f.path)"}
        }
        [ordered]@{Zip=$zip;Stream=$stream;Entries=$entries;Manifest=$manifest;ArchiveSha256=$sha;Path=$path}
    } catch {if($zip){$zip.Dispose()};$stream.Dispose();throw}
}
function Close-E186Archive($Opened){if($Opened){$Opened.Zip.Dispose();$Opened.Stream.Dispose()}}
function Get-E186Identity($Opened){
    $m=$Opened.Manifest.Manifest
    # ID includes the trusted archive's full digest, so different packages cannot overwrite one another.
    [ordered]@{id='p-'+$Opened.ArchiveSha256;archive_sha256=$Opened.ArchiveSha256;manifest_sha256=$Opened.Manifest.Sha256;
      version=[string]$m.version;commit=[string]$m.commit;target=[string]$m.target;files=$Opened.Manifest.Files.Count;bytes=$Opened.Manifest.Bytes}
}
