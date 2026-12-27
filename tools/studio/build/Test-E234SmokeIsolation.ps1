#requires -Version 7.0
<# CPU-only regression of the *actual* Smoke-Playtest functions. No game, Cargo,
   archive, real save, user settings or GPU is touched. Output root must be new. #>
[CmdletBinding()]
param([Parameter(Mandatory)][string]$ProofDirectory)
$requestedProof=$ProofDirectory
. (Join-Path $PSScriptRoot 'Smoke-Playtest.ps1') -LibraryOnly
$proof=[IO.Path]::GetFullPath($requestedProof)
Assert-SmokeNewRoot $proof
[IO.Directory]::CreateDirectory($proof)|Out-Null
$checks=[Collections.Generic.List[string]]::new()
function Check([bool]$Pass,[string]$Description) {
    if(!$Pass){throw "FAIL: $Description"}
    $checks.Add($Description)
}
function Expect-Failure([scriptblock]$Action,[string]$Description,[string]$Message='') {
    $rejected=$false
    try{& $Action|Out-Null}catch{
        if(!$Message -or $_.Exception.Message -match $Message){$rejected=$true}
        else {throw "Unexpected failure ($Description): $($_.Exception.Message)"}
    }
    Check $rejected $Description
}
function Make-Png([string]$Path,[int]$W,[int]$H,[switch]$Black) {
    $bitmap=[Drawing.Bitmap]::new($W,$H)
    try{
        $g=[Drawing.Graphics]::FromImage($bitmap)
        try{
            $g.Clear([Drawing.Color]::Black)
            if(!$Black){
                $g.FillRectangle([Drawing.Brushes]::SteelBlue,0,0,$W,$H)
                $g.FillRectangle([Drawing.Brushes]::DarkSlateGray,0,0,($W/2),($H/2))
                $g.FillRectangle([Drawing.Brushes]::Ivory,($W/2),0,($W/2),($H/2))
                $g.FillRectangle([Drawing.Brushes]::Coral,0,($H/2),($W/2),($H/2))
            }
        }finally{$g.Dispose()}
        $bitmap.Save($Path,[Drawing.Imaging.ImageFormat]::Png)
    }finally{$bitmap.Dispose()}
}

# A synthetic sibling save proves recipe preparation does not consume any profile data.
$outside=Join-Path $proof 'Synthetic inherited profile'
$save=Join-Path $outside 'Eisplanet/spielstand.eis'
[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($save))|Out-Null
[IO.File]::WriteAllBytes($save,[byte[]]@(1,2,127,3,155,4,0,255))
$original=Get-Sha $save
$testRoot=Join-Path $proof 'Fresh isolated Smoke'
$keys=@('USERPROFILE','LOCALAPPDATA','APPDATA','XDG_DATA_HOME','EISPLANET_TEST_WORLD','EISPLANET_REVIEW_CASE','LUNEX_AUDIO_PROBE')
$inherited=@{}
foreach($key in $keys){$inherited[$key]=[Environment]::GetEnvironmentVariable($key,'Process')}
$paths=New-SmokeTestRoot $testRoot
$markerPath=Join-Path $testRoot '.eisplanet-test-world'
$marker=[IO.File]::ReadAllText($markerPath)
$markerBytes=[IO.File]::ReadAllBytes($markerPath)
Check ($marker -cmatch '^EISPLANET_TEST_WORLD_V1\nkind=review\nid=[0-9a-f]{32}\n$' -and [Convert]::ToHexString([byte[]]$markerBytes[0..2]) -ne 'EFBBBF') 'central review marker, nonce, UTF-8 no BOM'
Check ((Get-Content -LiteralPath (Join-Path $paths.profile 'E155-ISOLATED-REVIEW') -Raw).Trim() -ceq 'E155 native isolated route') 'specialized E155 marker matches gate'
Check (@(Get-ChildItem -LiteralPath $paths.profile -Force).Count -eq 1) 'profile fresh, legacy marker is only entry'
Check (@(Get-ChildItem -LiteralPath $paths.cwd -Force).Count -eq 0) 'alternate starting CWD empty'
Check (!(Test-Path -LiteralPath $paths.extract)) 'marker generated before archive extraction'
foreach($p in @($paths.extract,$paths.cwd,$paths.profile)){Check (Test-SmokePathWithin $p $paths.root) 'each child path contained in the marked root'}
Expect-Failure {New-SmokeTestRoot $testRoot} 'existing proof root rejected' 'neu sein'
Expect-Failure {New-EisplanetTestWorld -Root $testRoot -Kind review} 'central helper rejects nonempty reused root' 'new and empty'
Expect-Failure {New-SmokeTestRoot '\\server\share\do-not-write'} 'UNC proof root rejected preflight' 'lokaler absoluter'
Check (!(Test-SmokePathWithin (Join-Path $proof 'FakeSibling') (Join-Path $proof 'Fake'))) 'no false prefix containment for siblings'

$psi=[Diagnostics.ProcessStartInfo]::new()
foreach($key in @('LOCALAPPDATA','APPDATA','XDG_DATA_HOME')){$psi.Environment[$key]=$outside}
foreach($key in @('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','EISPLANET_TEST_WORLD','EISPLANET_REVIEW_E155_GATE','EISPLANET_E191_REVIEW','EISPLANET_START','EISPLANET_DEMO','EISPLANET_REVIEW_INVITE_FILE','EISPLANET_GROVE_PAIR_ROOT','EISPLANET_REVIEW_PNG','eisplanet_legacy','lunex_old_audio','LUNEX_AUDIO_PROBE')){$psi.Environment[$key]=$outside}
Set-SmokeLaunchRecipe $psi $paths (Get-SmokeReviewSize 1.5)
$expected=@{'LOCALAPPDATA'=$paths.profile;'APPDATA'=$paths.profile;'XDG_DATA_HOME'=$paths.profile;
    'EISPLANET_TEST_WORLD'=$paths.root;'EISPLANET_REVIEW_CASE'='first-minute';'EISPLANET_REVIEW_E155_GATE'='1';
    'EISPLANET_REVIEW_PNG'=(Join-Path $paths.root 'capture.png');'EISPLANET_REVIEW_FRAMES'='6000';
    'EISPLANET_REVIEW_SIZE'='853x480';'RUST_LOG'='info';'NO_COLOR'='1';
    'E171_PROOF_LAUNCHER'=(Join-Path $paths.extract 'Play-Eisplanet.cmd')}
foreach($key in $expected.Keys){Check ($psi.Environment[$key] -ceq $expected[$key]) "child override $key"}
$foreign=@($psi.Environment.Keys|Where-Object {($_ -match '^(EISPLANET_|LUNEX_)' -or $_ -in @('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR')) -and !$expected.ContainsKey($_)})
Check (!$foreign.Count) 'all foreign inherited EISPLANET/LUNEX/asset overrides removed'
Check ($psi.WorkingDirectory -ceq $paths.cwd -and [IO.Path]::GetFileName($psi.FileName) -ieq 'cmd.exe' -and
    !$psi.UseShellExecute -and $psi.CreateNoWindow -and $psi.RedirectStandardOutput -and $psi.RedirectStandardError -and
    $psi.Arguments -ceq '/d /v:off /s /c ""%E171_PROOF_LAUNCHER%""') 'verified packaged launcher recipe, no native process start'
Check ((Get-Sha $save) -ceq $original) 'synthetic ordinary-profile save remains byte-identical'
foreach($key in $keys){Check ([Environment]::GetEnvironmentVariable($key,'Process') -ceq $inherited[$key]) "parent environment unchanged: $key"}

Check ((Get-SmokeReviewSize 1.0) -ceq '1280x720') '100 percent DPI'
Check ((Get-SmokeReviewSize 1.25) -ceq '1024x576') '125 percent DPI'
Check ((Get-SmokeReviewSize 1.5) -ceq '853x480') '150 percent DPI'
Expect-Failure {Get-SmokeReviewSize 2.0} 'impossible 200 percent factor fails before launch' 'unzulässige logische Größe'
Expect-Failure {Get-SmokeReviewSize ([double]::NaN)} 'nonfinite factor fails' 'Ungültiger Monitor'
$unusedRoot=Join-Path $proof 'Must Not Launch'
Expect-Failure {& (Join-Path $PSScriptRoot 'Smoke-Playtest.ps1') -OutputDirectory $outside -ProofDirectory $unusedRoot} 'Execute opt-in stays mandatory' 'bewusstem -Execute'
Check (!(Test-Path -LiteralPath $unusedRoot)) 'missing Execute creates no proof files'

$normal=Join-Path $proof 'synthetic-1280x720.png';Make-Png $normal 1280 720
$receipt=Assert-SmokePhysicalPng $normal
Check ($receipt.pixels[0] -eq 1280 -and $receipt.pixels[1] -eq 720 -and $receipt.sha256 -ceq (Get-Sha $normal) -and $receipt.sample_nonblack -gt 0.9 -and $receipt.sample_colors -ge 4) 'decoded physical 720p and RGB grid'
$old=Join-Path $proof 'synthetic-1280x322.png';Make-Png $old 1280 322
Expect-Failure {Assert-SmokePhysicalPng $old} 'historical 1280x322 dimension is rejected' '1280x322'
$almost=Join-Path $proof 'synthetic-1279x720.png';Make-Png $almost 1279 720
Expect-Failure {Assert-SmokePhysicalPng $almost} 'no one-pixel tolerance' '1279x720'
$black=Join-Path $proof 'synthetic-black.png';Make-Png $black 1280 720 -Black
Expect-Failure {Assert-SmokePhysicalPng $black} 'black 720p readback rejected' 'einfarbiger RGB'
$header=Join-Path $proof 'synthetic-header-only.png'
[IO.File]::WriteAllBytes($header,[byte[]]([IO.File]::ReadAllBytes($normal)[0..32]))
Expect-Failure {Assert-SmokePhysicalPng $header} 'valid IHDR alone is not a real image'
$bad=Join-Path $proof 'synthetic-bad-signature.png'
[IO.File]::WriteAllText($bad,'Not a PNG')
Expect-Failure {Assert-SmokePhysicalPng $bad} 'malformed PNG rejected' 'Kein echtes natives PNG'
Expect-Failure {Assert-SmokePhysicalPng (Join-Path $proof 'missing.png')} 'missing PNG rejected'

$summary=[ordered]@{kind='CPU-only synthetic smoke-recipe/dimension test';checks=$checks.Count;passed=$checks;
    marker_sha256=(Get-Sha $markerPath);synthetic_save_sha256=$original;synthetic_save_unchanged=((Get-Sha $save) -ceq $original);
    synthetic_png=$receipt;native_started=$false}
Write-Utf8 (Join-Path $proof 'cpu-smoke-isolation-summary.json') ($summary|ConvertTo-Json -Depth 6)
Write-Host "PASS $($checks.Count) E234 CPU checks; no game started."
