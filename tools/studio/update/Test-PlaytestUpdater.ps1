#requires -Version 7.0
<#
Real local E171 archive test. Both expected SHA256 values must come from a separately
trusted source (e.g. accepted E171 proof notes), not be learned from the candidate ZIPs.
The provided proof directory must be new; only its own test profile/managed root are touched.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$FirstArchive,
    [Parameter(Mandatory)][string]$FirstSha256,
    [Parameter(Mandatory)][string]$SecondArchive,
    [Parameter(Mandatory)][string]$SecondSha256,
    [Parameter(Mandatory)][string]$ProofDirectory
)
. (Join-Path $PSScriptRoot 'Install-Library.ps1')
$firstPath=Get-E186LocalPath $FirstArchive
$secondPath=Get-E186LocalPath $SecondArchive
$proof=Get-E186InstallRoot $ProofDirectory
if(Test-Path -LiteralPath $proof){throw 'Der Testordner muss neu sein.'}
if((Test-E186Overlap $proof $firstPath) -or (Test-E186Overlap $proof $secondPath)){throw 'Quelldateien liegen im Testziel.'}
Assert-E186NotBusy
[IO.Directory]::CreateDirectory($proof)|Out-Null
$root=Join-Path $proof 'Managed Install With Spaces'
$profile=Join-Path $proof 'Synthetic Player Profile'
$saveDir=Join-Path $profile 'Eisplanet'
[IO.Directory]::CreateDirectory($saveDir)|Out-Null
$save=Join-Path $saveDir 'spielstand.eis';$prefs=Join-Path $saveDir 'einstellungen.toml'
[IO.File]::WriteAllText($save,'synthetic-save-sentinel',[Text.Encoding]::UTF8)
[IO.File]::WriteAllText($prefs,'synthetic-settings-sentinel',[Text.Encoding]::UTF8)
$saveBefore=Get-E186Sha $save;$prefsBefore=Get-E186Sha $prefs
$envBackup=@{}
foreach($key in @('LOCALAPPDATA','APPDATA','XDG_DATA_HOME')){
    $envBackup[$key]=[Environment]::GetEnvironmentVariable($key,'Process')
    [Environment]::SetEnvironmentVariable($key,$profile,'Process')
}
$cli=Join-Path $PSScriptRoot 'Update-Playtest.ps1'
$results=[ordered]@{}
function Require([bool]$Condition,[string]$Message){if(!$Condition){throw $Message}}
function Reject([scriptblock]$Run,[string]$Expected){
    $why=$null
    try{& $Run}catch{$why=$_.Exception.Message}
    if(!$why -or $why -notmatch $Expected){throw "Erwartete Ablehnung '$Expected', tatsächlich '$why'"}
    $why
}
function Snapshot($Root){
    $marker=Read-E186Root $Root;$state=Get-E186State $Root $marker
    [ordered]@{fingerprint=(Get-E186StateFingerprint $Root);generation=$state.generation;active=$state.active.id;
      previous=if($state.previous){$state.previous.id}else{$null}}
}
function New-BadZip([string]$Name,[scriptblock]$Body){
    $p=Join-Path $proof "$Name.zip"
    $f=[IO.File]::Open($p,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    $z=[IO.Compression.ZipArchive]::new($f,[IO.Compression.ZipArchiveMode]::Create,$true)
    try{
        $e=$z.CreateEntry('manifest.json');$s=$e.Open();try{$s.Write([byte[]](123,125))}finally{$s.Dispose()}
        & $Body $z
    }finally{$z.Dispose();$f.Dispose()}
    $p
}
function Add-BadEntry($Zip,[string]$Path,[int]$Flags=0){
    $entry=$Zip.CreateEntry($Path);$entry.ExternalAttributes=$Flags
    $s=$entry.Open();try{$s.WriteByte(65)}finally{$s.Dispose()}
}
try{
    $orders=@(@('1.0.0','1.0.0',0),@('1.0.0','1.0.0-rc.2',1),@('1.0.0-rc.10','1.0.0-rc.2',1),
      @('1.2.0','1.10.0',-1),@('1.0.0+build2','1.0.0+build1',0),@('1.0.0-a','1.0.0-1',1))
    foreach($case in $orders){Require ([Math]::Sign((Compare-E186Version $case[0] $case[1])) -eq $case[2]) 'SemVer Vergleich falsch.'}
    Reject {Read-E186Version '1.0.0-01'|Out-Null} 'Prerelease'|Out-Null
    $results.semver_cases=$orders.Count+1

    # Preview, WhatIf, and explicit refusal of a user profile / unrelated folder.
    & $cli -Action Preview -InstallRoot $root -Archive $firstPath -ExpectedSha256 $FirstSha256
    Require (!(Test-Path -LiteralPath $root)) 'Preview schrieb auf das Installationsziel.'
    & $cli -Action Install -InstallRoot $root -Archive $firstPath -ExpectedSha256 $FirstSha256 -Apply -WhatIf
    Require (!(Test-Path -LiteralPath $root)) 'WhatIf schrieb auf das Installationsziel.'
    $results.preview_and_whatif_no_writes=$true
    Reject {& $cli -Action Preview -InstallRoot $saveDir -Archive $firstPath -ExpectedSha256 $FirstSha256} 'geschützten Bereich'|Out-Null
    $unrelated=Join-Path $proof 'Existing Unmanaged Folder'
    [IO.Directory]::CreateDirectory($unrelated)|Out-Null
    [IO.File]::WriteAllText((Join-Path $unrelated 'do-not-touch.txt'),'owner sentinel')
    $uh=Get-E186Sha (Join-Path $unrelated 'do-not-touch.txt')
    Reject {& $cli -Action Preview -InstallRoot $unrelated -Archive $firstPath -ExpectedSha256 $FirstSha256} 'nicht verwalteter Ordner'|Out-Null
    Require ((Get-E186Sha (Join-Path $unrelated 'do-not-touch.txt')) -ceq $uh) 'Fremder Ordner verändert.'
    $results.profile_and_unmanaged_guard=$true

    # Real ZIP whose payload was altered, not a purported executable.
    $bad=Join-Path $proof 'Corrupted Copy of Real E171.zip'
    [IO.File]::Copy($firstPath,$bad,$false)
    $f=[IO.File]::Open($bad,[IO.FileMode]::Open,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    $z=[IO.Compression.ZipArchive]::new($f,[IO.Compression.ZipArchiveMode]::Update,$true)
    try{
        $e=$z.GetEntry('assets/balancing.toml')
        $s=$e.Open()
        try{$b=$s.ReadByte();$s.Position=0;$s.WriteByte([byte]($b -bxor 1))}finally{$s.Dispose()}
    }finally{$z.Dispose();$f.Dispose()}
    $results.wrong_trusted_hash=Reject {Open-E186Archive $bad $FirstSha256|Out-Null} 'Archiv-SHA256'
    $badHash=Get-E186Sha $bad
    $results.corrupt_internal_payload=Reject {Open-E186Archive $bad $badHash|Out-Null} 'ZIP-Dateiinhalt stimmt nicht'
    Require (!(Test-Path -LiteralPath $root)) 'Defektes Archiv schrieb auf das Installationsziel.'

    $badCases=[ordered]@{
        traversal=@{path='../escaped.txt';error='Pfadsegment'}
        absolute=@{path='C:/escaped.txt';error='Manifestpfad'}
        backslash=@{path='assets\..\escaped.txt';error='Manifestpfad'}
        device=@{path='assets/CON.txt';error='Pfadsegment'}
        padded_device=@{path='assets/CON .txt';error='Pfadsegment'}
        alias=@{path='assets/foo. ';error='Pfadsegment'}
        symlink=@{path='assets/link.png';flags=-1610612736;error='Symlink'}
        duplicate=@{path='MANIFEST.JSON';error='Doppelter ZIP-Pfad'}
    }
    $rejections=@()
    foreach($name in $badCases.Keys){
        $case=$badCases[$name];$flags=if($case.ContainsKey('flags')){$case.flags}else{0}
        $tmp=New-BadZip "Bad-$name" {param($zip) Add-BadEntry $zip $case.path $flags}
        $h=Get-E186Sha $tmp
        $why=Reject {Open-E186Archive $tmp $h|Out-Null} $case.error
        $rejections+=@([ordered]@{case=$name;rejected=$true;reason=$why})
    }
    Require (!(Test-Path -LiteralPath (Join-Path $proof 'escaped.txt'))) 'Pfadflucht.'
    $results.unsafe_archives=$rejections

    # A true E171 local bundle is now installed.
    & $cli -Action Install -InstallRoot $root -Archive $firstPath -ExpectedSha256 $FirstSha256 -Apply -Confirm:$false
    $a=Snapshot $root
    Require ($a.active -ceq ('p-'+$FirstSha256.ToLowerInvariant()) -and $a.generation -eq 1) 'Erste Installation nicht ausgewählt.'
    $state=Get-E186State $root (Read-E186Root $root)
    Verify-E186Installed $root $state.active|Out-Null
    $results.initial=$a
    Require ((Get-E186Sha $firstPath) -ieq $FirstSha256) 'Quellarchiv 1 verändert.'
    # Competing updater and same-version explicit gate.
    $lock=Open-E186RootLock $root
    try{$results.concurrent_lock=Reject {Open-E186RootLock $root|Out-Null} 'Sperre|Verwaltung aktiv'}finally{Close-E186RootLock $lock}
    $results.same_version_without_optin=Reject {& $cli -Action Install -InstallRoot $root -Archive $secondPath -ExpectedSha256 $SecondSha256 -Apply -Confirm:$false} 'AllowSameVersion'
    Require ((Get-E186StateFingerprint $root) -ceq $a.fingerprint) 'Gleichversionierte Ablehnung änderte CURRENT.'

    # A real inert Windows process with the standard game process name. No game/GPU,
    # no external connection; only the process started by this test is terminated afterwards.
    $busyDir=Join-Path $proof 'Busy Process Sentinel';[IO.Directory]::CreateDirectory($busyDir)|Out-Null
    $stub=Join-Path $busyDir 'eisplanet.exe';[IO.File]::Copy($env:ComSpec,$stub,$false)
    $psi=[Diagnostics.ProcessStartInfo]::new($stub)
    $psi.Arguments='/d /s /c "pwsh -NoLogo -NoProfile -Command Start-Sleep -Seconds 180"'
    $psi.WorkingDirectory=$busyDir;$psi.UseShellExecute=$false;$psi.CreateNoWindow=$true
    $proc=[Diagnostics.Process]::Start($psi)
    try{
        Start-Sleep -Milliseconds 400
        Require (!$proc.HasExited -and @((Test-E186Busy)|Where-Object {$_.Id -eq $proc.Id}).Count -eq 1) 'Inerter Busy-Prozess läuft nicht.'
        $results.running_process=Reject {& $cli -Action Install -InstallRoot $root -Archive $secondPath -ExpectedSha256 $SecondSha256 -Apply -AllowSameVersion -Confirm:$false} 'Eisplanet läuft'
        Require (!$proc.HasExited -and (Get-E186StateFingerprint $root) -ceq $a.fingerprint) 'Updater stoppte Prozess oder wechselte die Version.'
    }finally{if(!$proc.HasExited){$proc.Kill($true);$proc.WaitForExit()};$proc.Dispose()}

    # Simulate interruption at two exact transaction boundaries using the same library
    # called by the production CLI. The hooks are not exposed by the CLI.
    $opened=Open-E186Archive $secondPath $SecondSha256
    try{
        $lock=Open-E186RootLock $root
        try{
            $s=Get-E186State $root $lock.Marker
            $results.partial_staging=Reject {Invoke-E186Install $lock $opened $s $a.fingerprint {param($phase) if($phase -eq 'partial-staging'){throw 'TEST_INTERRUPTION_PARTIAL_STAGE'}}|Out-Null} 'TEST_INTERRUPTION_PARTIAL_STAGE'
        }finally{Close-E186RootLock $lock}
        Require ((Get-E186StateFingerprint $root) -ceq $a.fingerprint) 'Teilentpackung änderte CURRENT.'
        $pending=@(Get-E186Pending $root (Read-E186Root $root))
        Require ($pending.Count -eq 1 -and $pending[0].valid -and $pending[0].stage_exists) 'Teiltransaktion fehlt.'
        $pt=$pending[0].token
        & $cli -Action Recover -InstallRoot $root
        Require (Test-Path -LiteralPath (Join-Path $root "staging/$pt")) 'Recovery-Preview änderte Stage.'
        & $cli -Action Recover -InstallRoot $root -Apply -Confirm:$false
        Require ((Test-Path -LiteralPath (Join-Path $root "quarantine/$pt")) -and !(Test-Path -LiteralPath (Join-Path $root "staging/$pt")) -and (Get-E186StateFingerprint $root) -ceq $a.fingerprint) 'Recovery der Teilentpackung fehlgeschlagen.'
        $results.partial_quarantined=$true
        $lock=Open-E186RootLock $root
        try{
            $s=Get-E186State $root $lock.Marker
            $results.before_pointer=Reject {Invoke-E186Install $lock $opened $s $a.fingerprint {param($phase) if($phase -eq 'before-selection'){throw 'TEST_INTERRUPTION_BEFORE_SELECTION'}}|Out-Null} 'TEST_INTERRUPTION_BEFORE_SELECTION'
        }finally{Close-E186RootLock $lock}
        Require ((Get-E186StateFingerprint $root) -ceq $a.fingerprint) 'Abbruch vor Auswahl änderte CURRENT.'
        $final=Get-E186PackagePath $root (Get-E186Identity $opened)
        Require (Test-Path -LiteralPath $final -PathType Container) 'Vollständiger unselektierter Ordner fehlt.'
        Verify-E186Installed $root (Get-E186Identity $opened)|Out-Null
        & $cli -Action Recover -InstallRoot $root -Apply -Confirm:$false
        Require ((Get-E186StateFingerprint $root) -ceq $a.fingerprint) 'Recovery aktivierte unselektierten Ordner.'
        $results.complete_candidate_preserved=$true
    }finally{Close-E186Archive $opened}

    # Real explicit update reuses the fully verified second candidate without overwriting it.
    & $cli -Action Install -InstallRoot $root -Archive $secondPath -ExpectedSha256 $SecondSha256 -AllowSameVersion -Apply -Confirm:$false
    $b=Snapshot $root
    Require ($b.active -ceq ('p-'+$SecondSha256.ToLowerInvariant()) -and $b.previous -ceq $a.active -and $b.generation -eq 2) 'Zweite Version nicht ausgewählt.'
    $results.updated=$b
    & $cli -Action Install -InstallRoot $root -Archive $secondPath -ExpectedSha256 $SecondSha256 -Apply -Confirm:$false
    Require ((Get-E186StateFingerprint $root) -ceq $b.fingerprint) 'Identisches Archiv schrieb CURRENT.'
    $results.same_archive_noop=$true
    & $cli -Action Rollback -InstallRoot $root
    Require ((Get-E186StateFingerprint $root) -ceq $b.fingerprint) 'Rollback-Vorschau schrieb CURRENT.'
    & $cli -Action Rollback -InstallRoot $root -Apply -Confirm:$false
    $c=Snapshot $root;Require ($c.active -ceq $a.active -and $c.previous -ceq $b.active -and $c.generation -eq 3) 'Rollback fehlgeschlagen.'
    $results.rolled_back=$c

    # Simulate corrupt pointer in THIS OWN synthetic root. Recovery must select a
    # validated backup, not guess the newest folder or execute anything.
    [IO.File]::WriteAllText((Join-Path $root 'CURRENT.json'),'{ interrupted pointer write', [Text.Encoding]::UTF8)
    & $cli -Action Recover -InstallRoot $root -Apply -Confirm:$false
    $d=Snapshot $root;Require ($d.active -ceq $b.active -and $d.previous -ceq $a.active) 'Wiederherstellung des verifizierten Backups/der vorherigen Version fehlgeschlagen.'
    $results.backup_recovered=$d
    $marker=Read-E186Root $root
    $current=Get-E186State $root $marker
    Verify-E186Installed $root $current.active|Out-Null
    $opened=Open-E186Archive $firstPath $FirstSha256
    try{Verify-E186Installed $root (Get-E186Identity $opened)|Out-Null}finally{Close-E186Archive $opened}
    Require ((Get-E186Sha $firstPath) -ieq $FirstSha256 -and (Get-E186Sha $secondPath) -ieq $SecondSha256) 'Quell-ZIPs verändert.'
    Require ((Get-E186Sha $save) -ceq $saveBefore -and (Get-E186Sha $prefs) -ceq $prefsBefore) 'Synthetische Saves/Einstellungen verändert.'
    Require (@(Get-ChildItem -LiteralPath (Join-Path $root 'packages') -Directory).Count -eq 2) 'Versionen nicht separat erhalten.'
    $results.final_packages=2
    $results.save=[ordered]@{before=$saveBefore;after=(Get-E186Sha $save)}
    $results.settings=[ordered]@{before=$prefsBefore;after=(Get-E186Sha $prefs)}
    $results.source_zips_unmodified=$true
    $results.native_game_process_started=$false
    $results.network_used=$false
    Write-E186NewJson (Join-Path $proof 'test-summary.json') $results
    Write-Host "PASS: E186 echte ZIPs, Vorschau, Pfad-/Hashangriffe, Busy-Prozess, Unterbrechung, Auswahl/Rollback/Recovery, Profil unverändert. $proof" -ForegroundColor Green
}finally{
    foreach($key in $envBackup.Keys){[Environment]::SetEnvironmentVariable($key,$envBackup[$key],'Process')}
}
