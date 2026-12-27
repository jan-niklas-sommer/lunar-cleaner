#requires -Version 7.0
<#
.SYNOPSIS
Safe local E171 Playtest ZIP preview/installation, explicit rollback and interrupted-update recovery.
No network, no launch and no modification of shared player data. Supply a SHA256 obtained
separately from a trusted source; the candidate ZIP cannot authenticate its own origin.
#>
[CmdletBinding(SupportsShouldProcess=$true,ConfirmImpact='High')]
param(
    [ValidateSet('Preview','Install','Status','Rollback','Recover')][string]$Action='Preview',
    [Parameter(Mandatory)][string]$InstallRoot,
    [string]$Archive,
    [string]$ExpectedSha256,
    [switch]$Apply,
    [switch]$AllowSameVersion,
    [switch]$AllowDowngrade
)
. (Join-Path $PSScriptRoot 'Install-Library.ps1')
if(!$IsWindows){throw 'E186 unterstützt lokale Windows-Playtestpakete.'}
$root=Get-E186InstallRoot $InstallRoot
if($Apply -and $Action -in @('Preview','Status')){throw '-Apply ist nur für Install, Rollback oder Recover vorgesehen.'}
$marker=Read-E186Root $root
$fingerprint=Get-E186StateFingerprint $root
$opened=$null;$lock=$null
try{
    if($Action -in @('Preview','Install')){
        if(!$Archive -or !(Test-E186Hash $ExpectedSha256)){throw 'Explizites lokales Archiv und separat erhaltene vertrauenswürdige SHA256 angeben.'}
        $archivePath=Get-E186LocalPath $Archive
        if(Test-E186Overlap $root $archivePath){throw 'Das Quell-ZIP muss außerhalb des verwalteten Installationsordners liegen.'}
        $opened=Open-E186Archive $archivePath $ExpectedSha256
        $candidate=Get-E186Identity $opened
        $current=Get-E186State $root $marker
        if($current -and $current.active){Verify-E186Installed $root $current.active|Out-Null}
        $comparison=Get-E186Comparison $current $candidate
        $old=if($current -and $current.active){"$($current.active.version) / $($current.active.commit.Substring(0,12))"}else{'keine'}
        Write-Host "`nLOKALE PLAYTEST-VORSCHAU"
        Write-Host "  Installationsziel: $root"
        Write-Host "  Aktive Version:    $old"
        Write-Host "  Ausgewähltes ZIP:  $(Split-Path -Leaf $archivePath)"
        Write-Host "  Paketversion:      $($candidate.version) / $($candidate.commit.Substring(0,12))"
        Write-Host "  Archiv SHA256:     $($candidate.archive_sha256)"
        Write-Host "  Inhalt geprüft:    $($candidate.files) Dateien, $([Math]::Round($candidate.bytes/1MB,1)) MiB + Manifest"
        Write-Host "  Vergleich:         $($comparison.warning)"
        Write-Host '  Installation neben alter Version. Kein Spielstart; keine Save-/Einstellungen-Änderung.'
        $running=@(Test-E186Busy)
        if($running.Count){Write-Warning 'Eisplanet läuft. Vorschau möglich, Installation gesperrt.'}
        if($Action -eq 'Preview' -or !$Apply){return}
        if($comparison.relation -eq 'identical_archive'){Write-Host 'Bereits exakt aktiv, keine Änderung.';return}
        if($comparison.relation -eq 'downgrade' -and !$AllowDowngrade){throw 'Downgrade erfordert ausdrücklich -AllowDowngrade.'}
        if($comparison.relation -like 'same_version_*' -and !$AllowSameVersion){throw 'Anderes gleichversioniertes Archiv erfordert ausdrücklich -AllowSameVersion.'}
        Assert-E186NotBusy
        if(!$PSCmdlet.ShouldProcess($root,"Geprüftes Paket $($candidate.version) / $($candidate.archive_sha256.Substring(0,12)) installieren und auswählen")){return}
        $lock=Open-E186RootLock $root
        $actual=Get-E186StateFingerprint $root
        if($fingerprint -ceq 'absent'){
            if(!$lock.Created){throw 'Installationsordner wurde seit der Vorschau verändert.'}
        } elseif($actual -cne $fingerprint){throw 'Versionszeiger wurde seit der Vorschau verändert.'}
        $state=Get-E186State $root $lock.Marker
        if($lock.Created -and ($state.generation -ne 0 -or $state.active)){throw 'Frischer Installationsordner enthält bereits eine Auswahl.'}
        if($state.active){Verify-E186Installed $root $state.active|Out-Null}
        $result=Invoke-E186Install $lock $opened $state $actual
        Write-Host "PASS: $result. Aktiver Zeiger: $(Join-Path $root 'CURRENT.json')" -ForegroundColor Green
        Write-Host "Manueller Start: $(Join-Path (Get-E186PackagePath $root $candidate) 'Play-Eisplanet.cmd')"
        return
    }

    if($Archive -or $ExpectedSha256){throw 'Archivparameter sind nur für Preview/Install zulässig.'}
    if(!$marker){
        if($Action -eq 'Status'){Write-Host 'Kein verwalteter E186-Installationsordner.';return}
        throw 'Kein verwalteter E186-Installationsordner.'
    }

    if($Action -eq 'Status'){
        $current=Get-E186State $root $marker
        if($current.active){Verify-E186Installed $root $current.active|Out-Null}
        Write-Host ($current|ConvertTo-Json -Depth 6)
        if($current.active){Write-Host "Manueller Start: $(Join-Path (Get-E186PackagePath $root $current.active) 'Play-Eisplanet.cmd')"}
        $pending=@(Get-E186Pending $root $marker)
        if($pending.Count){Write-Warning "$($pending.Count) offene Transaktion(en); Recover-Vorschau verfügbar."}
        return
    }

    if($Action -eq 'Rollback'){
        $current=Get-E186State $root $marker
        if(!$current.previous){throw 'Keine vorherige installierte Version im Zeiger.'}
        Verify-E186Installed $root $current.previous|Out-Null
        Write-Host "ROLLBACK-VORSCHAU: $($current.active.version) -> $($current.previous.version), Paket $($current.previous.id)"
        Write-Host 'Vorherige Version vollständig nach ihrem verankerten Manifest geprüft; Spielstand bleibt unverändert. Formatkompatibilität von Saves ist nicht garantiert.'
        if(!$Apply){return}
        Assert-E186NotBusy
        if(!$PSCmdlet.ShouldProcess($root,'Verifizierte vorherige Version auswählen (kein Spielstart)')){return}
        $lock=Open-E186RootLock $root
        if((Get-E186StateFingerprint $root) -cne $fingerprint){throw 'Versionszeiger wurde seit der Vorschau verändert.'}
        $state=Get-E186State $root $lock.Marker
        Verify-E186Installed $root $state.previous|Out-Null
        $next=New-E186State $lock.Marker.install_id ($state.generation+1) $state.previous $state.active
        Save-E186Selection $lock $next $fingerprint
        Write-Host "PASS: Vorherige Version ausgewählt. Keine Version gelöscht." -ForegroundColor Green
        return
    }

    if($Action -eq 'Recover'){
        $plan=Get-E186RecoveryPlan $root $marker
        Write-Host 'WIEDERHERSTELLUNGS-VORSCHAU'
        Write-Host $plan.reason
        if($plan.restore){
            $target=if($plan.restore.active){$plan.restore.active.id}else{'keine aktive Version'}
            Write-Host "  Geprüfter Wiederherstellungsstand: $target"
        }
        foreach($row in $plan.pending){
            if($row.valid){Write-Host "  Offene Transaktion $($row.token): Stage=$($row.stage_exists), vollständiger Paketordner vorhanden=$($row.complete_dir_exists)"}
            else{Write-Warning "Unbekanntes Journal bleibt unverändert: $($row.file)"}
        }
        if(!$Apply){return}
        Assert-E186NotBusy
        if(!$PSCmdlet.ShouldProcess($root,'Geprüften Versionszeiger wiederherstellen und eigene offene Stages quarantänisieren')){return}
        $lock=Open-E186RootLock $root
        if((Get-E186StateFingerprint $root) -cne $fingerprint){throw 'Versionszeiger wurde seit der Vorschau verändert.'}
        $livePlan=Get-E186RecoveryPlan $root $lock.Marker
        if($livePlan.restore){Save-E186Selection $lock $livePlan.restore $fingerprint}
        $count=Invoke-E186Quarantine $lock
        Write-Host "PASS: Recovery ausgeführt, $count eigene offene Transaktion(en) abgelegt; keine alte Version gelöscht." -ForegroundColor Green
    }
}finally{
    Close-E186RootLock $lock
    Close-E186Archive $opened
}
