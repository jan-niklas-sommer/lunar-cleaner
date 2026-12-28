# Windows native proof for the local forest_planet_play example.
# No save slot, automation of other windows, or system audio recording.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$Proof,
    [Parameter(Mandatory)][ValidateSet("beta","day","dusk","style","shade","shore","slope","wall","depth","poses","switch","bench","bench_pair","bench_hit","listen","film","tap")][string]$Route,
    [ValidateSet("off","low","medium","high")][string]$Quality = "high",
    [string]$Assets = "runtime-assets",
    [switch]$Reduced
)
$ErrorActionPreference = 'Stop'
$binary = (Resolve-Path -LiteralPath $Exe).ProviderPath
$root = (Resolve-Path -LiteralPath $Assets).ProviderPath
$folder = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Proof)
$record = $Route -in @("listen","film","tap")
if ($record -and [IO.Path]::GetFileName($binary) -ine "eisplanet.exe") {
    throw 'The existing process audio recorder requires a copy of the example named eisplanet.exe.'
}
foreach ($path in @($folder, "$folder.log", "$folder.err")) {
    if (Test-Path -LiteralPath $path) { throw "Use a fresh proof name. Already exists: $path" }
}
if (-not (Test-Path -LiteralPath (Join-Path $root 'forest/asset-manifest.json'))) {
    throw 'Run tools/forest_preview_assets.py first.'
}
[IO.Directory]::CreateDirectory($folder) | Out-Null
$settings = @{
    FOREST_ASSET_ROOT = $root
    FOREST_PROOF = $folder
    FOREST_TOOL_REVIEW = $Route.ToLowerInvariant()
    FOREST_SANDBOX = '1'
    FOREST_TOOL_VFX = $Quality.ToLowerInvariant()
    FOREST_TOOL_REDUCED = if ($Reduced) { '1' } else { '0' }
    FOREST_SAVE_PATH = $null
    FOREST_LOAD = $null
    FOREST_PATCH_UP = $null
    FOREST_REVIEW_ROUTE = $null
    FOREST_MATERIAL_PROOF = $null
    RUST_LOG = 'warn,forest_planet_play=info'
}
# PowerShell otherwise converts $null to the empty string. That still
# counts as a supplied path to Rust's std::env::var_os on current Windows.
function Set-ForestProofVariable($key, $value) {
    if ($null -eq $value) {
        [Environment]::SetEnvironmentVariable($key, [NullString]::Value, 'Process')
    } else {
        [Environment]::SetEnvironmentVariable($key, $value, 'Process')
    }
}
$old = @{}
try {
    foreach ($key in $settings.Keys) {
        $old[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
        Set-ForestProofVariable $key $settings[$key]
    }
    $game = Start-Process -FilePath $binary -WindowStyle Hidden -PassThru -RedirectStandardOutput "$folder.log" -RedirectStandardError "$folder.err"
} finally {
    foreach ($key in $old.Keys) {
        Set-ForestProofVariable $key $old[$key]
    }
}
if ($record) {
    & (Join-Path $PSScriptRoot '../audio/capture_game_process.ps1') -TargetProcessId $game.Id -ExpectedExe $binary -OutputWav (Join-Path $folder 'review.wav') -Seconds 160
}
if ($Route -like 'bench*') {
    $samples = @()
    while (-not $game.HasExited) {
        $data = Get-Counter -Counter '\GPU Process Memory(*)\Dedicated Usage' -ErrorAction SilentlyContinue
        $total = ($data.CounterSamples | Where-Object { $_.InstanceName -like "pid_$($game.Id)_*" } | Measure-Object CookedValue -Sum).Sum
        if ($total -gt 0) { $samples += "$([DateTime]::UtcNow.ToString('o')) $([int64]$total)" }
        Start-Sleep -Milliseconds 700
    }
    $samples | Set-Content -Encoding ascii -LiteralPath (Join-Path $folder 'memory.txt')
}
$game.WaitForExit()
if ($game.ExitCode -ne 0 -or -not (Select-String -Quiet -LiteralPath "$folder.log" -Pattern '^VFX_DONE ')) {
    throw "Incomplete run. See $folder.err"
}
if (Select-String -Quiet -LiteralPath "$folder.err" -Pattern '\bERROR\b|panicked at') {
    throw "Renderer or asset error. See $folder.err"
}
Get-Content -LiteralPath "$folder.log" -Tail 1
