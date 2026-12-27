#requires -Version 7.0
<#
Local native proof of the packaged release. Run only on a machine with coordinated GPU access.
Produces a fresh extraction, isolated userdata and real in-game captures.
LibraryOnly exposes the same preparation/validation functions for the CPU regression, with no launch.
#>
[CmdletBinding(DefaultParameterSetName='Native')]
param(
    [Parameter(Mandatory,ParameterSetName='Native')][string]$OutputDirectory,
    [Parameter(Mandatory,ParameterSetName='Native')][string]$ProofDirectory,
    [Parameter(ParameterSetName='Native')][switch]$Execute,
    # Optional exact scale of the monitor used by Winit. When omitted, measure the primary monitor.
    [Parameter(ParameterSetName='Native')][ValidateRange(1.0,3.0)][double]$DpiScale,
    [Parameter(Mandatory,ParameterSetName='Library')][switch]$LibraryOnly
)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
. (Join-Path $PSScriptRoot '..\..\test_world.ps1')

function Test-SmokePathWithin([string]$Child,[string]$Parent) {
    $childFull=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($Child))
    $parentFull=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($Parent))
    $childFull.Equals($parentFull,[StringComparison]::OrdinalIgnoreCase) -or
        $childFull.StartsWith(($parentFull.TrimEnd('\','/')+[IO.Path]::DirectorySeparatorChar),[StringComparison]::OrdinalIgnoreCase)
}

function Assert-SmokeNewRoot([string]$Root) {
    if($Root -notmatch '^[A-Za-z]:\\'){throw 'Prüfroot muss ein lokaler absoluter Laufwerkspfad sein.'}
    Assert-NoReparse $Root
    if(Test-Path -LiteralPath $Root){throw 'Die Prüfentpackung muss neu sein.'}
    # The core checks these protected paths again before renderer, preferences or save initialization.
    # Also refuse to create proof artifacts inside an inherited/custom game data root before it starts.
    $homes=@(@($env:USERPROFILE,$env:HOME)|Where-Object { $_ -and [IO.Path]::IsPathFullyQualified($_) })
    $bases=@(@($env:LOCALAPPDATA,$env:APPDATA,$env:XDG_DATA_HOME)|Where-Object { $_ -and [IO.Path]::IsPathFullyQualified($_) })
    foreach($homeDir in $homes) {
        if(Test-SmokePathWithin $homeDir $Root){throw 'Prüfroot darf kein persönliches Basisverzeichnis enthalten.'}
        $bases+=@(Join-Path $homeDir 'AppData\Local';Join-Path $homeDir 'AppData\Roaming')
    }
    foreach($base in $bases) {
        if(Test-SmokePathWithin $base $Root){throw 'Prüfroot darf keine Datenbasis enthalten.'}
        foreach($name in 'Eisplanet','Eisplanet-Sandbox') {
            $protected=Join-Path $base $name
            if((Test-SmokePathWithin $Root $protected) -or (Test-SmokePathWithin $protected $Root)){
                throw 'Prüfroot überschneidet normalen oder historischen Spielerdatenpfad.'
            }
        }
    }
}

function New-SmokeTestRoot([string]$Root) {
    Assert-SmokeNewRoot $Root
    [IO.Directory]::CreateDirectory($Root)|Out-Null
    # Core API needs a caller-created, empty root. No package extraction or profile may precede this.
    New-EisplanetTestWorld -Root $Root -Kind review
    $extract=Join-Path $Root 'Fresh Extracted Eisplanet Release'
    $cwd=Join-Path $Root 'Different Starting Folder'
    $profile=Join-Path $Root 'userdata'
    [IO.Directory]::CreateDirectory($cwd)|Out-Null
    [IO.Directory]::CreateDirectory($profile)|Out-Null
    Write-Utf8 (Join-Path $profile 'E155-ISOLATED-REVIEW') "E155 native isolated route`n"
    [ordered]@{root=$Root;extract=$extract;cwd=$cwd;profile=$profile}
}

function Get-SmokePrimaryDpiScale {
    # Query the primary monitor's effective desktop scale. No DPI-awareness context,
    # resolution, registry, user profile or OS settings are changed.
    if(!$IsWindows){throw 'Windows-Paketsmoke benötigt Windows.'}
    if(!('EisplanetSmokeMonitorScale' -as [type])){
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class EisplanetSmokeMonitorScale {
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int x,y; }
    [DllImport("user32.dll")] private static extern IntPtr MonitorFromPoint(POINT point, uint flags);
    [DllImport("shcore.dll")] private static extern int GetScaleFactorForMonitor(IntPtr monitor, out int percent);
    public static double Primary() {
        IntPtr monitor = MonitorFromPoint(new POINT(), 1);
        int percent;
        if (monitor == IntPtr.Zero || GetScaleFactorForMonitor(monitor, out percent) != 0 || percent < 100 || percent > 300)
            throw new InvalidOperationException("Monitor scale cannot be determined. Supply the measured -DpiScale explicitly.");
        return percent / 100.0;
    }
}
'@
    }
    [EisplanetSmokeMonitorScale]::Primary()
}

function Get-SmokeReviewSize([double]$Scale) {
    if([double]::IsNaN($Scale) -or $Scale -lt 1.0 -or $Scale -gt 3.0){throw 'Ungültiger Monitor-DPI-Faktor.'}
    # Bevy 0.20 Winit uses logical size without a scale-factor override on window creation.
    # Core review_ui::size rejects h<480 and w<640, silently defaulting to 1600x900.
    $w=[int][Math]::Round(1280.0/$Scale,[MidpointRounding]::AwayFromZero)
    $h=[int][Math]::Round(720.0/$Scale,[MidpointRounding]::AwayFromZero)
    if($w -lt 640 -or $h -lt 480){
        throw "Monitor-DPI $Scale erzeugt unzulässige logische Größe ${w}x${h}; für 720p einen Monitor mit höchstens 150 Prozent Skalierung wählen. Keine Systemeinstellungen verändert."
    }
    "${w}x${h}"
}

function Set-SmokeLaunchRecipe([Diagnostics.ProcessStartInfo]$Start,[System.Collections.IDictionary]$Paths,[string]$ReviewSize) {
    $launcher=Join-Path $Paths.extract 'Play-Eisplanet.cmd'
    $Start.FileName=Join-Path ([Environment]::GetFolderPath([Environment+SpecialFolder]::System)) 'cmd.exe'
    $Start.Arguments='/d /v:off /s /c ""%E171_PROOF_LAUNCHER%""'
    $Start.WorkingDirectory=$Paths.cwd
    $Start.UseShellExecute=$false
    $Start.CreateNoWindow=$true
    $Start.RedirectStandardOutput=$true
    $Start.RedirectStandardError=$true
    foreach($name in @($Start.Environment.Keys)){
        # Remove every inherited fixture and all foreign launch paths, not just the old E155 subset.
        # Case-insensitive because Windows environment names are case-insensitive.
        if($name -in @('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR') -or $name -match '^(EISPLANET_|LUNEX_)'){
            $Start.Environment.Remove($name)|Out-Null
        }
    }
    $Start.Environment['E171_PROOF_LAUNCHER']=$launcher
    $Start.Environment['LOCALAPPDATA']=$Paths.profile
    $Start.Environment['APPDATA']=$Paths.profile
    $Start.Environment['XDG_DATA_HOME']=$Paths.profile
    $Start.Environment['EISPLANET_TEST_WORLD']=$Paths.root
    $Start.Environment['EISPLANET_REVIEW_CASE']='first-minute'
    $Start.Environment['EISPLANET_REVIEW_E155_GATE']='1'
    $Start.Environment['EISPLANET_REVIEW_PNG']=(Join-Path $Paths.root 'capture.png')
    $Start.Environment['EISPLANET_REVIEW_FRAMES']='6000'
    $Start.Environment['EISPLANET_REVIEW_SIZE']=$ReviewSize
    $Start.Environment['RUST_LOG']='info'
    $Start.Environment['NO_COLOR']='1'
}

function Assert-SmokePhysicalPng([string]$Path) {
    $name=Split-Path -Leaf $Path
    Assert-NoReparse $Path
    $stream=[IO.File]::OpenRead($Path)
    try{
        $reader=[IO.BinaryReader]::new($stream,[Text.Encoding]::ASCII,$true)
        try{$b=$reader.ReadBytes(33)}finally{$reader.Dispose()}
        if($b.Length -ne 33 -or [Convert]::ToHexString([byte[]]$b[0..7]) -ne '89504E470D0A1A0A' -or
           [Convert]::ToHexString([byte[]]$b[8..11]) -ne '0000000D' -or [Text.Encoding]::ASCII.GetString($b,12,4) -cne 'IHDR'){
            throw "Kein echtes natives PNG: $name"
        }
        $w=[int64]$b[16]*16777216+[int64]$b[17]*65536+[int64]$b[18]*256+$b[19]
        $h=[int64]$b[20]*16777216+[int64]$b[21]*65536+[int64]$b[22]*256+$b[23]
        if($w -ne 1280 -or $h -ne 720){throw "Erwartet exakt 1280x720 physisch; $name ist ${w}x${h}. Kein Resizing oder Teil-PASS."}
        # Native PNGs must also decode, not merely have a plausible IHDR. A cheap RGB grid
        # rules out black/empty or completely uniform readback. This is not a visual QA replacement.
        $stream.Position=0
        $image=[Drawing.Image]::FromStream($stream,$false,$true)
        try{
            if($image.Width -ne $w -or $image.Height -ne $h -or $image.RawFormat.Guid -ne [Drawing.Imaging.ImageFormat]::Png.Guid){
                throw "Dekodierte PNG-Geometrie stimmt nicht: $name"
            }
            $bitmap=[Drawing.Bitmap]::new($image)
            try{
                $colors=[Collections.Generic.HashSet[int]]::new()
                $nonblack=0;$samples=0
                for($y=15;$y -lt 720;$y+=30){
                    for($x=16;$x -lt 1280;$x+=32){
                        $pix=$bitmap.GetPixel($x,$y);$samples++
                        if($pix.A -gt 0 -and [Math]::Max($pix.R,[Math]::Max($pix.G,$pix.B)) -gt 12){$nonblack++}
                        if($pix.A -gt 0){[void]$colors.Add(($pix.ToArgb() -band 0xffffff))}
                    }
                }
                $ratio=$nonblack/[double]$samples
                if($ratio -lt 0.05 -or $colors.Count -lt 4){throw "Leerer oder einfarbiger RGB-Readback: $name"}
            }finally{$bitmap.Dispose()}
        }finally{$image.Dispose()}
    }finally{$stream.Dispose()}
    [ordered]@{file=$name;pixels=@($w,$h);sha256=(Get-Sha $Path);sample_nonblack=[Math]::Round($ratio,5);sample_colors=$colors.Count}
}

if($LibraryOnly){return}
if(!$Execute){throw 'Native Prüfung nur mit bewusstem -Execute und freier GPU.'}
$out=[IO.Path]::GetFullPath($OutputDirectory)
$proof=[IO.Path]::GetFullPath($ProofDirectory)
Assert-SmokeNewRoot $proof
Assert-NoReparse $out
if((Test-SmokePathWithin $proof $out) -or (Test-SmokePathWithin $out $proof)){throw 'Paketquelle und Prüfroot müssen getrennt sein.'}
if(Get-Process -Name 'eisplanet' -ErrorAction SilentlyContinue){throw 'Anderer Eisplanet-Prozess aktiv; Native-Prüfung verschieben.'}
$dpiSource=if($PSBoundParameters.ContainsKey('DpiScale')){'caller-measured'}else{'primary-monitor'}
if($dpiSource -eq 'primary-monitor'){$DpiScale=Get-SmokePrimaryDpiScale}
$reviewSize=Get-SmokeReviewSize $DpiScale
$latest=(Get-Content -LiteralPath (Join-Path $out 'LATEST.json') -Raw -Encoding utf8)|ConvertFrom-Json -AsHashtable
if($latest.schema -ne 'eisplanet.latest/v1'){throw 'LATEST-Schema falsch.'}
$archive=Get-SafePath $out $latest.archive
$published=Get-SafePath $out $latest.directory
if((Get-Sha $archive) -ne $latest.archive_sha256 -or (Get-Sha (Join-Path $published 'manifest.json')) -ne $latest.manifest_sha256){throw 'Quellen-Hashes passen nicht.'}
Assert-Archive $archive (Join-Path $published 'manifest.json')
$paths=New-SmokeTestRoot $proof
$extract=$paths.extract
[IO.Compression.ZipFile]::ExtractToDirectory($archive,$extract)
& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $extract
$manifest=Get-Content -LiteralPath (Join-Path $extract 'manifest.json') -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable
$start=[Diagnostics.ProcessStartInfo]::new()
Set-SmokeLaunchRecipe $start $paths $reviewSize
if(Get-Process -Name 'eisplanet' -ErrorAction SilentlyContinue){throw 'Anderer Eisplanet-Prozess aktiv; Native-Prüfung verschieben.'}
$before=(Get-Date).ToUniversalTime()
$native=[Diagnostics.Process]::Start($start)
try{
    $stdout=$native.StandardOutput.ReadToEndAsync();$stderr=$native.StandardError.ReadToEndAsync()
    if(!$native.WaitForExit(170000)){
        if(!$native.HasExited){$native.Kill($true);$native.WaitForExit()}
        Write-Utf8 (Join-Path $proof 'stdout.log') ($stdout.GetAwaiter().GetResult())
        Write-Utf8 (Join-Path $proof 'stderr.log') ($stderr.GetAwaiter().GetResult())
        throw 'Native Paketprobe überschritt 170 Sekunden.'
    }
    $stdoutText=$stdout.GetAwaiter().GetResult();$stderrText=$stderr.GetAwaiter().GetResult()
    $exitCode=$native.ExitCode
}finally{$native.Dispose()}
Write-Utf8 (Join-Path $proof 'stdout.log') $stdoutText
Write-Utf8 (Join-Path $proof 'stderr.log') $stderrText
$log=$stdoutText+"`n"+$stderrText
# Check package immutability even when the subsequent native or capture gate fails.
& (Join-Path $PSScriptRoot 'Verify-Playtest.ps1') -Directory $extract
if($exitCode -ne 0 -or $log -cmatch ' ERROR ' -or $log -match 'panicked at|AssetLoaderError|Failed to load asset|Path not found|UI review timed out|REVIEW E155 route failed|Shader compilation error|ShaderImportNotFound|Shader .* failed'){
    throw "Paketstart/Assets fehlgeschlagen (Exit $exitCode)."
}
foreach($required in @('normal fresh round via native Solo action','first tool purchase confirmed from normal income',
    'actual vehicle entry confirmed','real_model=true','fine_terrain=true','gate drive confirmed',
    'native_chase=true','gate_in_view=true','complete=true')){
    if(!$log.Contains($required)){throw "Native Bestätigung fehlt: $required"}
}
$shots=@();$captureErrors=@()
foreach($name in @('01-menu.png','02-tool-purchase.png','03-car-entered.png','capture.png')){
    try{$shots+=@(Assert-SmokePhysicalPng (Join-Path $proof $name))}catch{$captureErrors+= "$name : $($_.Exception.Message)"}
}
if($captureErrors.Count){throw "Kein 720p-Paketbeleg:`n$($captureErrors -join "`n")"}
$summary=[ordered]@{commit=$manifest.commit;target=$manifest.target;profile=$manifest.profile;archive_sha256=(Get-Sha $archive);manifest_sha256=(Get-Sha (Join-Path $extract 'manifest.json'));
    exe_sha256=(Get-Sha (Join-Path $extract 'eisplanet.exe'));extracted_dir=(Split-Path -Leaf $extract);caller_dir=(Split-Path -Leaf $paths.cwd);
    bevy_asset_root_removed=(!$start.Environment.ContainsKey('BEVY_ASSET_ROOT'));cargo_manifest_dir_removed=(!$start.Environment.ContainsKey('CARGO_MANIFEST_DIR'));
    test_world='review';marker_sha256=(Get-Sha (Join-Path $proof '.eisplanet-test-world'));
    dpi_scale=$DpiScale;dpi_source=$dpiSource;requested_logical=$reviewSize;required_physical='1280x720';
    exit_code=$exitCode;elapsed_s=[Math]::Round(((Get-Date).ToUniversalTime()-$before).TotalSeconds,3);screenshots=$shots;
    native_receipts=@($log -split "`r?`n"|Where-Object {$_ -match 'native Solo action|first tool purchase confirmed|actual vehicle entry confirmed|gate drive confirmed|REVIEW E155 route:'});
    note='Native stills need visual inspection of menu, glyphs and rendered texture/shader/model.'}
Write-Utf8 (Join-Path $proof 'smoke-summary.json') ($summary|ConvertTo-Json -Depth 7)
Write-Host "Native Paketprobe vollständige Quittungen: $proof"
