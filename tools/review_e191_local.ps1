# Explicit local E191 native menu/report review, two separate real starts.
# Parent coordinator owns exclusive GPU slot. No OS keyboard/mouse/focus,
# unrelated processes, system volume, network, raw log dumps or real saves.
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Executable,
  [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha,
  [Parameter(Mandatory)][string]$ReviewRoot,
  [ValidatePattern('^\d{3,4}x\d{3,4}$')][string]$Size='1280x720',
  [ValidateRange(35,120)][int]$TimeoutSeconds=105,
  # The current Cozy Home gate is intentionally calibrated only for 1280x720.
  [switch]$CozyHomeCapture
)
$ErrorActionPreference='Stop'
if (!$IsWindows -or $PSVersionTable.PSVersion -lt [version]'7.4') { throw 'Windows / PowerShell 7.4+ required.' }
if($CozyHomeCapture -and $Size -ne '1280x720'){throw 'Cozy Home Capture requires the calibrated 1280x720 size.'}
$exe=[IO.Path]::GetFullPath($Executable)
if ((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $ExpectedSha) { throw 'Frozen EXE SHA mismatch.' }
$wd=[IO.Path]::GetDirectoryName($exe)
if (!(Test-Path -LiteralPath (Join-Path $wd 'assets') -PathType Container)) {throw 'Frozen matching assets missing.'}
$root=[IO.Path]::GetFullPath($ReviewRoot)
if(![IO.Path]::IsPathFullyQualified($ReviewRoot) -or $root -notmatch '^[A-Za-z]:\\'){throw 'ReviewRoot must be an absolute local disk path.'}
if ([IO.Path]::GetFileName($root) -notmatch '^e191-native-[A-Za-z0-9._-]+$' -or (Test-Path -LiteralPath $root) -or !(Test-Path -LiteralPath ([IO.Path]::GetDirectoryName($root)) -PathType Container)) {throw 'Use a fresh explicit e191-native-* review directory.'}
if (Get-Process -Name 'eisplanet' -ErrorAction SilentlyContinue) {throw 'Another Eisplanet process exists; do not launch or disturb it.'}
# Existing parents themselves must not redirect this fresh test directory.
$parent=Get-Item -LiteralPath ([IO.Path]::GetDirectoryName($root))
while($null-ne $parent){if($parent.Attributes-band [IO.FileAttributes]::ReparsePoint){throw 'Review root parent is a reparse point.'};$parent=$parent.Parent}
[IO.Directory]::CreateDirectory($root)|Out-Null
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
$profile=Join-Path $root 'profile'
$proof=Join-Path $root 'proof'
[IO.Directory]::CreateDirectory((Join-Path $profile 'Eisplanet'))|Out-Null
[IO.Directory]::CreateDirectory($proof)|Out-Null
[IO.File]::WriteAllText((Join-Path $profile 'e191-review.marker'),'EISPLANET-E191-LOCAL-REVIEW-V1',[Text.UTF8Encoding]::new($false))
[IO.File]::WriteAllText((Join-Path $profile 'Eisplanet/einstellungen.toml'),'master = 0.0',[Text.UTF8Encoding]::new($false))
# Process-local mute only. The child gets only this explicit review mode.
# A caller's stale EISPLANET/LUNEX controls do not select another mode.
# Keep optional variables truly absent in the child. In PS 7.7/.NET 11,
# SetEnvironmentVariable(name, $null, 'Process') can leave a present-empty
# entry; E234 correctly refuses even an empty inherited REVIEW_SEQUENCE path.
# Only this runner process is changed during launch; restore both presence
# and original value, including present-empty, even if Start-Process throws.
function Invoke-ReviewEnvironment([hashtable]$values,[scriptblock]$launch) {
    $keys=@(@('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG') + @($values.Keys) +
        @(Get-ChildItem Env: | Where-Object {$_.Name -like 'EISPLANET_*' -or $_.Name -like 'LUNEX_*'} | ForEach-Object {$_.Name})) | Sort-Object -Unique
    $old=@{}
    foreach($k in $keys){
        $entry=Get-Item -LiteralPath "Env:$k" -ErrorAction SilentlyContinue
        if($null -ne $entry){$old[$k]=[string]$entry.Value}
    }
    # PS 7.4 cannot reliably set a present-empty environment value. Refuse
    # before mutation if that older runtime has one we would need to restore.
    if($PSVersionTable.PSVersion -lt [version]'7.5' -and @($old.Values | Where-Object {$_ -eq ''}).Count){throw 'PowerShell 7.5+ required to preserve a present-empty environment entry.'}
    try {
        foreach($k in $keys){if(Test-Path -LiteralPath "Env:$k"){Remove-Item -LiteralPath "Env:$k"}}
        foreach($k in $values.Keys){Set-Item -LiteralPath "Env:$k" -Value $values[$k]}
        & $launch
    } finally {
        foreach($k in $keys){
            if($old.ContainsKey($k)){Set-Item -LiteralPath "Env:$k" -Value $old[$k]}
            elseif(Test-Path -LiteralPath "Env:$k"){Remove-Item -LiteralPath "Env:$k"}
        }
    }
}
$child=@{'EISPLANET_TEST_WORLD'=$root;'LOCALAPPDATA'=$profile;'APPDATA'=$profile;'XDG_DATA_HOME'=$profile;'EISPLANET_E191_REVIEW_PROFILE'=$profile;'EISPLANET_E191_REVIEW_PROOF'=$proof;'EISPLANET_REVIEW_SIZE'=$Size;'VK_LOADER_LAYERS_DISABLE'='~implicit~'}
if($CozyHomeCapture){$child['EISPLANET_E191_COZY_HOME_CAPTURE']='1'}
function Assert-PhaseReceipt([string[]]$receipt,[string]$phase,[bool]$cozy) {
    $expected=if($phase-eq'prepare'){4}else{2}
    if($cozy){$expected++}
    if('pixel_gate=passed' -notin $receipt -or "accepted_screenshots=$expected" -notin $receipt){throw "E191 $phase capture gate receipt missing; functional-only/black PNG is not visual evidence."}
    if($cozy -ne ('cozy_home_capture=passed' -in $receipt)){throw "E191 $phase Cozy Home gate receipt does not match the explicitly requested mode."}
}
function Run-Phase([string]$phase) {
    if(Get-Process -Name 'eisplanet' -ErrorAction SilentlyContinue){throw 'Another Eisplanet process exists; defer review.'}
    $child['EISPLANET_E191_REVIEW']=$phase
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $p=Invoke-ReviewEnvironment $child {Start-Process -FilePath $exe -WorkingDirectory $wd -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $proof "$phase.stdout.log") -RedirectStandardError (Join-Path $proof "$phase.stderr.log")}
    if(!$p.WaitForExit($TimeoutSeconds*1000)){
        # Only the PID this call launched. Never a user game or process group.
        if(!$p.HasExited){$p.Kill();$p.WaitForExit()}
        throw "E191 $phase did not complete in allotted time."
    }
    $timer.Stop()
    $marker=Join-Path $proof "$phase.ok"
    if($p.ExitCode-ne 0 -or !(Test-Path -LiteralPath $marker -PathType Leaf)){
        $fail=Join-Path $proof "$phase.fail"
        if(Test-Path -LiteralPath $fail -PathType Leaf){Get-Content -LiteralPath $fail}
        throw "E191 $phase failed (exit $($p.ExitCode))."
    }
    $receipt=Get-Content -LiteralPath $marker
    Assert-PhaseReceipt $receipt $phase ([bool]$CozyHomeCapture)
    $receipt
    "E191 $phase PASS real native process ($([Math]::Round($timer.Elapsed.TotalSeconds,2))s)."
}
function Report-Fingerprints {
    $items=@(Get-ChildItem -LiteralPath $profile -Directory|Where-Object {$_.Name -like 'Eisplanet-Playtest-Bericht-*'})
    if($items.Count-ne 1){throw 'Expected one report after actual export and original discarded draft.'}
    $files=@(Get-ChildItem -LiteralPath $items[0].FullName -File|Sort-Object Name)
    if(($files.Name -join ',') -ne 'report.html,report.txt' -or (Get-ChildItem -LiteralPath $items[0].FullName -Directory)){throw 'Unexpected report contents.'}
    return ($files|ForEach-Object {$_.Name+':'+(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash}) -join ';'
}
Run-Phase 'prepare'
$prefPath=Join-Path $profile 'Eisplanet/einstellungen.toml'
$prefHash=(Get-FileHash -LiteralPath $prefPath -Algorithm SHA256).Hash
$reportHash=Report-Fingerprints
Run-Phase 'restart'
if((Get-FileHash -LiteralPath $prefPath -Algorithm SHA256).Hash -ne $prefHash -or (Report-Fingerprints) -ne $reportHash){throw 'Preferences/report changed during read-only restart check.'}
$captures=@('main-de.png','draft-en.png','main-en.png','report-review.png','restart-main-en.png','restart-settings-en.png')
if($CozyHomeCapture){$captures+=@('draft-graphics-en.png','restart-graphics-en.png')}
foreach($name in $captures){
    $file=Get-Item -LiteralPath (Join-Path $proof $name)
    $f=[IO.File]::OpenRead($file.FullName)
    try {
        $header=[byte[]]::new(24)
        if($f.Read($header,0,24)-ne 24 -or [Convert]::ToHexString([byte[]]$header[0..7])-ne '89504E470D0A1A0A' -or [Text.Encoding]::ASCII.GetString($header,12,4)-ne 'IHDR'){throw "Invalid PNG $name"}
        $w=[int]($header[16]*16777216+$header[17]*65536+$header[18]*256+$header[19])
        $h=[int]($header[20]*16777216+$header[21]*65536+$header[22]*256+$header[23])
        if("${w}x${h}"-ne $Size){throw "E191 $name unexpected actual PNG size ${w}x${h}, required $Size"}
    } finally { $f.Dispose() }
}
"E191 native local menu/report/restart proof complete; actual report untouched across restart, no report screenshot."
