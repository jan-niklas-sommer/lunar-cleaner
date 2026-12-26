param(
  [Parameter(Mandatory=$true)][string]$Before,
  [Parameter(Mandatory=$true)][string]$After,
  [Parameter(Mandatory=$true)][string]$Output,
  [Parameter(Mandatory=$true)][string]$Exe,
  [ValidateSet('native','game')][string]$Mode,
  [string[]]$Keys=@('g_klasse','cessna','unimog','hovercraft','raumschiff'),
  [ValidateSet('before','after','both')][string]$States='both',
  [switch]$Exterior
)
$ErrorActionPreference='Stop'
$beforeRoot=(Resolve-Path -LiteralPath $Before).Path
$afterRoot=(Resolve-Path -LiteralPath $After).Path
$outputRoot=(Resolve-Path -LiteralPath $Output).Path
$bin=(Resolve-Path -LiteralPath $Exe).Path
if ($beforeRoot -eq $afterRoot){throw 'Isolated before and after roots required.'}
$profiles=Join-Path $outputRoot 'profiles'
[void](New-Item -ItemType Directory -Force -Path $profiles)
foreach ($state in 'before','after'){
    if($States -ne 'both' -and $States -ne $state){continue}
    $cwd=if($state -eq 'before'){$beforeRoot}else{$afterRoot}
    foreach($key in $Keys){
        if($key -notin @('g_klasse','cessna','unimog','hovercraft','raumschiff')){throw "Unknown vehicle $key"}
        $family=if ($key -in @('g_klasse','cessna')){'transport'}else{'work'}
        $levels=if($Mode -eq 'native' -and $state -eq 'after'){@('full','lod')}elseif($Mode -eq 'game' -and $Exterior){@('exterior')}else{@('full')}
        foreach($level in $levels){
            $name="$state-$key-$level"
            $prefix=Join-Path $outputRoot $name
            $stdout="$prefix-out.log";$stderr="$prefix-err.log"
            if(Test-Path -LiteralPath $stdout){throw "Preserve existing capture: $name"}
            $profile=Join-Path $profiles $name
            [void](New-Item -ItemType Directory -Force -Path $profile)
            $env:LOCALAPPDATA=$profile
            if($Mode -eq 'native'){
                $asset="models/$family/$key";if($level -eq 'lod'){$asset+='_lod'};$asset+='.glb'
                $argsList=@($asset,"`"$prefix`"")
                if($state -eq 'after' -and $level -eq 'full'){$argsList+='--paint'}
            }else{
                $env:EISPLANET_REVIEW_CASE="vehicle:$key"
                $env:EISPLANET_REVIEW_COCKPIT=if($Exterior){'0'}else{'1'}
                $env:EISPLANET_REVIEW_SIZE='853x480'
                $env:EISPLANET_REVIEW_FRAMES='320'
                $env:EISPLANET_REVIEW_PNG="$prefix.png"
                # Single settled frame; the native reviewer supplies motion
                # strip evidence, independently of variable startup/loading.
                Remove-Item Env:EISPLANET_REVIEW_SEQUENCE -ErrorAction SilentlyContinue
                $argsList=@('--solo')
            }
            $p=Start-Process -FilePath $bin -ArgumentList $argsList -WorkingDirectory $cwd -WindowStyle Hidden -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
            if(-not $p.WaitForExit(120000)){$p.Kill();throw "Only own isolated fixture PID $($p.Id) timed out: $name"}
            if($p.ExitCode -ne 0){Get-Content -LiteralPath $stderr | Select-Object -Last 35;throw "$name exited $($p.ExitCode)"}
            if($Mode -eq 'game'){
                if(!(Test-Path -LiteralPath "$prefix.png")){throw "No game capture: $name"}
                Get-Content -LiteralPath $stderr | Select-String 'Trim materials.*vehicles','REVIEW: player','REVIEW: vehicle=','REVIEW: case=' | ForEach-Object {$_.Line}
            }else{
                Get-Content -LiteralPath $stdout | Select-Object -Last 12
                Get-Content -LiteralPath $stderr | Select-String 'Trim materials.*vehicles' | ForEach-Object {$_.Line}
            }
        }
    }
}
