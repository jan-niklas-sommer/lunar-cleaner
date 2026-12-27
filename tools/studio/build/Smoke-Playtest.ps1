#requires -Version 7.0
<#
Local native proof of the packaged release. Run only on a machine with coordinated GPU access.
Produces a fresh extraction, isolated userdata and real in-game captures.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][string]$ProofDirectory,
    [switch]$Execute,
    [ValidateRange(1.0,3.0)][double]$DpiScale=1.5
)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
if(!$Execute){throw 'Native Prüfung nur mit bewusstem -Execute und freier GPU.'}
$out=[IO.Path]::GetFullPath($OutputDirectory)
$proof=[IO.Path]::GetFullPath($ProofDirectory)
if(Test-Path -LiteralPath $proof){throw 'Die Prüfentpackung muss neu sein.'}
Assert-NoReparse $out;Assert-NoReparse $proof
$latest=(Get-Content -LiteralPath (Join-Path $out 'LATEST.json') -Raw -Encoding utf8)|ConvertFrom-Json -AsHashtable
if($latest.schema -ne 'eisplanet.latest/v1'){throw 'LATEST-Schema falsch.'}
$archive=Get-SafePath $out $latest.archive
$published=Get-SafePath $out $latest.directory
if((Get-Sha $archive) -ne $latest.archive_sha256 -or (Get-Sha (Join-Path $published 'manifest.json')) -ne $latest.manifest_sha256){throw 'Quellen-Hashes passen nicht.'}
Assert-Archive $archive (Join-Path $published 'manifest.json')
[IO.Directory]::CreateDirectory($proof)|Out-Null
$extract=Join-Path $proof 'Fresh Extracted Eisplanet Release'
$cwd=Join-Path $proof 'Different Starting Folder'
$profile=Join-Path $proof 'userdata'
[IO.Compression.ZipFile]::ExtractToDirectory($archive,$extract)
[IO.Directory]::CreateDirectory($cwd)|Out-Null
[IO.Directory]::CreateDirectory($profile)|Out-Null
Write-Utf8 (Join-Path $profile 'E155-ISOLATED-REVIEW') "E155 native isolated route`n"
& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $extract
$manifest=Get-Content -LiteralPath (Join-Path $extract 'manifest.json') -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable
$launcher=Join-Path $extract 'Play-Eisplanet.cmd'
$start=[Diagnostics.ProcessStartInfo]::new()
$start.FileName=$env:ComSpec
$start.Arguments='/d /v:off /s /c ""%E171_PROOF_LAUNCHER%""'
$start.Environment['E171_PROOF_LAUNCHER']=$launcher
$start.WorkingDirectory=$cwd
$start.UseShellExecute=$false
$start.CreateNoWindow=$true
$start.RedirectStandardOutput=$true
$start.RedirectStandardError=$true
foreach($name in @($start.Environment.Keys)){
    if($name -in @('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR') -or $name.StartsWith('EISPLANET_REVIEW_') -or
       $name -in @('EISPLANET_START','EISPLANET_DEMO','EISPLANET_MACHINE_VIEW','EISPLANET_VOLUME','EISPLANET_WEAR','EISPLANET_WEAR_PERF')){
        $start.Environment.Remove($name)|Out-Null
    }
}
$start.Environment['LOCALAPPDATA']=$profile
$start.Environment['APPDATA']=$profile
$start.Environment['XDG_DATA_HOME']=$profile
$start.Environment['EISPLANET_REVIEW_CASE']='first-minute'
$start.Environment['EISPLANET_REVIEW_E155_GATE']='1'
$start.Environment['EISPLANET_REVIEW_PNG']=(Join-Path $proof 'capture.png')
$start.Environment['EISPLANET_REVIEW_FRAMES']='6000'
$start.Environment['EISPLANET_REVIEW_SIZE']="$([Math]::Round(1280/$DpiScale))x$([Math]::Round(720/$DpiScale))"
$start.Environment['RUST_LOG']='info'
$before=(Get-Date).ToUniversalTime()
$native=[Diagnostics.Process]::Start($start)
$stdout=$native.StandardOutput.ReadToEndAsync();$stderr=$native.StandardError.ReadToEndAsync()
if(!$native.WaitForExit(170000)){
    $native.Kill($true);$native.WaitForExit()
    Write-Utf8 (Join-Path $proof 'stdout.log') ($stdout.GetAwaiter().GetResult())
    Write-Utf8 (Join-Path $proof 'stderr.log') ($stderr.GetAwaiter().GetResult())
    throw 'Native Paketprobe überschritt 170 Sekunden.'
}
$stdoutText=$stdout.GetAwaiter().GetResult();$stderrText=$stderr.GetAwaiter().GetResult()
Write-Utf8 (Join-Path $proof 'stdout.log') $stdoutText
Write-Utf8 (Join-Path $proof 'stderr.log') $stderrText
$log=$stdoutText+"`n"+$stderrText
if($native.ExitCode -ne 0 -or $log -cmatch ' ERROR ' -or $log -match 'panicked at|AssetLoaderError|Failed to load asset|Path not found|UI review timed out|REVIEW E155 route failed|Shader compilation error|ShaderImportNotFound|Shader .* failed'){
    throw "Paketstart/Assets fehlgeschlagen (Exit $($native.ExitCode))."
}
foreach($required in @('normal fresh round via native Solo action','first tool purchase confirmed from normal income',
    'actual vehicle entry confirmed','real_model=true','fine_terrain=true','gate drive confirmed',
    'native_chase=true','gate_in_view=true','complete=true')){
    if(!$log.Contains($required)){throw "Native Bestätigung fehlt: $required"}
}
$shots=@()
foreach($name in @('01-menu.png','02-tool-purchase.png','03-car-entered.png','capture.png')){
    $p=Join-Path $proof $name
    $b=[IO.File]::ReadAllBytes($p)
    if([BitConverter]::ToString($b,0,8) -ne '89-50-4E-47-0D-0A-1A-0A'){throw "Kein echtes natives PNG: $name"}
    $w=[Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($b,16))
    $h=[Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($b,20))
    if([Math]::Abs($w-1280) -gt 1 -or [Math]::Abs($h-720) -gt 1){throw "Erwartet 1280x720, Datei $name ist $($w)x$h"}
    $shots+=@([ordered]@{file=$name;pixels=@($w,$h);sha256=(Get-Sha $p)})
}
# Runtime must not mutate the package, and profile creation was isolated.
& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $extract
$summary=[ordered]@{commit=$manifest.commit;target=$manifest.target;profile=$manifest.profile;archive_sha256=(Get-Sha $archive);manifest_sha256=(Get-Sha (Join-Path $extract 'manifest.json'));
    exe_sha256=(Get-Sha (Join-Path $extract 'eisplanet.exe'));extracted_dir=(Split-Path -Leaf $extract);caller_dir=(Split-Path -Leaf $cwd);
    bevy_asset_root_removed=(!$start.Environment.ContainsKey('BEVY_ASSET_ROOT'));cargo_manifest_dir_removed=(!$start.Environment.ContainsKey('CARGO_MANIFEST_DIR'));
    exit_code=$native.ExitCode;elapsed_s=[Math]::Round(((Get-Date).ToUniversalTime()-$before).TotalSeconds,3);screenshots=$shots;
    native_receipts=@($log -split "`r?`n"|Where-Object {$_ -match 'native Solo action|first tool purchase confirmed|actual vehicle entry confirmed|gate drive confirmed|REVIEW E155 route:'});
    note='Native stills need visual inspection of menu, glyphs and rendered texture/shader/model.'}
Write-Utf8 (Join-Path $proof 'smoke-summary.json') ($summary|ConvertTo-Json -Depth 7)
Write-Host "Native Paketprobe vollständige Quittungen: $proof"
