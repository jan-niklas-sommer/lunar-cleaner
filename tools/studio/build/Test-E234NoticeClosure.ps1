#requires -Version 7.0
<# Negative closure regressions on small synthetic payloads from Test-PackageRules.
   All mutations use new private temp extractions, never a game or an installation. #>
[CmdletBinding()]
param([Parameter(Mandatory)][string]$FixtureArchive,
      [string]$VerifierPath=(Join-Path $PSScriptRoot 'Verify-Playtest.ps1'))
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
$verify=[IO.Path]::GetFullPath($VerifierPath)
Assert-NoReparse $verify
$tmp=Join-Path ([IO.Path]::GetTempPath()) ('Eisplanet-E234-Closure-'+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($tmp)|Out-Null
$repo=[IO.Path]::GetFullPath((Get-Git $PSScriptRoot @('rev-parse','--show-toplevel')))
$baseline=Join-Path $tmp 'good'
[IO.Compression.ZipFile]::ExtractToDirectory($FixtureArchive,$baseline)
$m=Get-Content -LiteralPath (Join-Path $baseline 'manifest.json') -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable
if($m.commit -cne 'synthetic-verifier-test' -or $m.dependency_notices -ne 1){throw 'Nur synthetische Ein-Komponenten-Fixture akzeptiert.'}
& $verify -Directory $baseline
$cases=[Collections.Generic.List[string]]::new()
function Case([string]$Name,[scriptblock]$Change,[string]$Expected) {
    $dir=Join-Path $tmp $Name
    [IO.Compression.ZipFile]::ExtractToDirectory($FixtureArchive,$dir)
    $mf=Join-Path $dir 'manifest.json'
    $meta=Get-Content -LiteralPath $mf -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable
    & $Change
    # Deliberately recalculate all lengths/hashes: a self-consistent yet incomplete
    # package must fail without relying on SHA errors from stale metadata.
    $meta.files=@(foreach($f in Get-ChildItem -LiteralPath $dir -File -Recurse -Force|Where-Object {$_.FullName -cne $mf}){
       [ordered]@{path=[IO.Path]::GetRelativePath($dir,$f.FullName).Replace('\','/');bytes=$f.Length;sha256=(Get-Sha $f.FullName)}
    })
    Write-Utf8 $mf ($meta|ConvertTo-Json -Depth 10)
    try {& $verify -Directory $dir} catch {
        if ($_.Exception.Message -notmatch $Expected){throw "Unerwartete Ablehnung ($Name): $($_.Exception.Message)"}
        $cases.Add($Name)
        return
    }
    throw "Paket trotz Defekt akzeptiert: $Name"
}
Case 'missing-font-sans' {[IO.File]::Delete((Join-Path $dir 'assets/fonts/FiraSans-License.txt'))} 'Pflichtbeilage.*FiraSans-License'
Case 'altered-font-mono' {
    $p=Join-Path $dir 'assets/fonts/FiraMono-License.txt'
    Write-Utf8 $p ([IO.File]::ReadAllText($p).Replace('Mozilla','Mozillx'))
} 'Original-Lizenztext abweichend: assets/fonts/FiraMono-License'
Case 'wrong-font-association' {
    $p=Join-Path $dir 'assets/fonts/QUELLE.md'
    Write-Utf8 $p ([IO.File]::ReadAllText($p).Replace('FiraMono-License.txt','FiraSans-License.txt'))
} 'Fehlender Quellenverweis.*FiraMono-License'
Case 'missing-original-from-index' {
    [IO.File]::Delete((Join-Path $dir 'LICENSES/fastnoise-lite-1.1.1/LICENSE-project-retained.txt'))
} 'Pflichtbeilage.*LICENSE-project-retained'
Case 'disagreeing-notice' {
    $p=Join-Path $dir 'LICENSES/fastnoise-lite-1.1.1/NOTICE.json'
    $n=Get-Content -Raw -LiteralPath $p|ConvertFrom-Json -AsHashtable
    $n.license='not the source expression'
    Write-Utf8 $p ($n|ConvertTo-Json -Depth 10)
} 'NOTICE.json widerspricht Lizenzindex'
Case 'dependency-count' {$meta.dependency_notices=2} 'Anzahl der Dependency-Notices'
Case 'engine-upstream-missing' {
    foreach($p in 'assets/audio/CREDITS.md','assets/audio/engines/CREDITS.md','assets/audio/engines/mix.toml'){
        # Current E191 fixture already contains both original credits due to E180.
        $src=Get-SafePath $repo $p;$dst=Get-SafePath $dir $p
        if(!(Test-Path -LiteralPath $dst)){Copy-Safe $src $dst}
        if((Get-Sha $src) -cne (Get-Sha $dst)){throw "Fixture-Beilage weicht vom Original ab: $p"}
    }
    [IO.File]::Delete((Join-Path $dir 'tools/firing_order/upstream/LICENSE'))
} 'Pflichtbeilage.*firing_order/upstream/LICENSE'
Case 'cargo-standard-text-missing' {
    $npath=Join-Path $dir 'LICENSES/fastnoise-lite-1.1.1/NOTICE.json'
    $n=Get-Content -Raw -LiteralPath $npath|ConvertFrom-Json -AsHashtable
    $n.standard_texts=@(@{file='STANDARD-MIT.txt';reference_package='test reference'})
    $json=$n|ConvertTo-Json -Depth 8
    Write-Utf8 $npath $json
    Write-Utf8 (Join-Path $dir 'LICENSES/INDEX.json') $json
} 'Pflichtbeilage.*STANDARD-MIT'
Case 'cargo-excerpt-missing' {
    $npath=Join-Path $dir 'LICENSES/fastnoise-lite-1.1.1/NOTICE.json'
    $n=Get-Content -Raw -LiteralPath $npath|ConvertFrom-Json -AsHashtable
    $n.notice_excerpt=$true
    $json=$n|ConvertTo-Json -Depth 8
    Write-Utf8 $npath $json
    Write-Utf8 (Join-Path $dir 'LICENSES/INDEX.json') $json
} 'Pflichtbeilage.*UPSTREAM-NOTICE-EXCERPT'
Write-Utf8 (Join-Path $tmp 'result.json') (([ordered]@{baseline='PASS';rejected_as_expected=$cases.ToArray();count=$cases.Count})|ConvertTo-Json)
Write-Host "PASS: original fixture plus $($cases.Count) negative closure cases; $tmp"
