# Windows-Entwicklungsprobe. Neben die gepruefte EXE und den Ordner
# runtime-assets kopieren. Der Feldbuch-Dialog eroeffnet die Runde.
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Host', 'Gast')]
    [string] $Rolle,
    [switch] $Lan,
    [string] $HostIPv4
)

$ErrorActionPreference = 'Stop'
if ($Lan -and $Rolle -eq 'Host' -and !$HostIPv4) {
    throw 'Fuer den LAN-Host die eigene private IPv4-Adresse mit -HostIPv4 angeben.'
}
if ($HostIPv4 -and (!$Lan -or $Rolle -ne 'Host')) {
    throw '-HostIPv4 ist nur beim LAN-Host vorgesehen.'
}

$exe = Join-Path $PSScriptRoot 'forest_planet_global_play.exe'
$assets = Join-Path $PSScriptRoot 'runtime-assets'
foreach ($file in @($exe, (Join-Path $assets 'balancing.toml'),
        (Join-Path $assets 'studio/cozy/menus/fieldbook-profile.txt'))) {
    if (!(Test-Path -LiteralPath $file -PathType Leaf)) {
        throw "Unvollstaendige Entwicklungsprobe. Es fehlt $file"
    }
}

# Nur der Kindprozess bekommt die Wahl. Andere FOREST-Variablen wie
# Speicherorte oder Profilumschalter bleiben in der aufrufenden Shell.
$start = [System.Diagnostics.ProcessStartInfo]::new($exe)
$start.UseShellExecute = $false
$start.WorkingDirectory = $PSScriptRoot
$settings = $start.EnvironmentVariables
foreach ($key in @($settings.Keys)) {
    if ($key -like 'FOREST_*') { $settings.Remove($key) }
}
$settings['FOREST_ASSET_ROOT'] = $assets
$settings['FOREST_FIELDBOOK'] = '1'
$settings['FOREST_FIELDBOOK_EXTENDED'] = '1'
$settings['FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK'] = '1'
$settings['FOREST_FIELDBOOK_CONFIGURED_HEAT'] = '1'
$settings['FOREST_FIELDBOOK_INDUSTRY'] = '0'
$settings['FOREST_FIELDBOOK_GUEST_CONFIGURED_V10'] = '1'
$settings['FOREST_FIELDBOOK_HOST_BREATH_V11'] = '1'
$settings['FOREST_FIELDBOOK_HOST_TOOLS_V13'] = '1'
if ($Lan) { $settings['FOREST_SESSION_NETWORK_SCOPE'] = 'trusted-lan' }
if ($Rolle -eq 'Host') {
    if ($Lan) { $settings['FOREST_BOOK_HOST_IP'] = $HostIPv4 }
    $privateDir = Join-Path $env:USERPROFILE ('Waldprobe-' + [guid]::NewGuid().ToString())
    New-Item -ItemType Directory -Path $privateDir | Out-Null
    $settings['FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT'] = Join-Path $privateDir 'runde.forest-globe-compact-extended-host-checkpoint'
    $settings['FOREST_BOOK_TICKET_OUT'] = Join-Path $privateDir 'einladung.txt'
    Write-Output 'Nach "Runde hosten" und "Runde oeffnen" liegt die private Einladung hier'
    Write-Output $settings['FOREST_BOOK_TICKET_OUT']
} else {
    Write-Output 'Im Feldbuch "Beitreten" waehlen und den lokalen Pfad der privaten Einladungsdatei angeben.'
}

$game = [System.Diagnostics.Process]::Start($start)
try {
    $game.WaitForExit()
    if ($game.ExitCode -ne 0) { throw "Eisplanet endete mit Code $($game.ExitCode)." }
} finally {
    $game.Dispose()
}
