#requires -Version 7.0
. (Join-Path $PSScriptRoot 'Archive-Library.ps1')

function Read-E186Json([string]$Path) {
    Assert-E186NoReparse $Path
    $info=Get-Item -LiteralPath $Path -Force
    if($info.PSIsContainer -or $info.Length -gt 2MB){throw "Ungültige Verwaltungsdatei: $Path"}
    Get-Content -LiteralPath $Path -Raw -Encoding utf8|ConvertFrom-Json -AsHashtable -Depth 15
}
function Write-E186NewJson([string]$Path,$Value){
    Assert-E186NoReparse ([IO.Path]::GetDirectoryName($Path))
    $data=[Text.UTF8Encoding]::new($false).GetBytes(($Value|ConvertTo-Json -Depth 12)+"`n")
    $f=[IO.File]::Open($Path,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try{$f.Write($data,0,$data.Length);$f.Flush($true)}finally{$f.Dispose()}
}
function Test-E186Busy {
    # Conservative: even a game started manually from another local version is not stopped.
    @(Get-Process -Name eisplanet -ErrorAction SilentlyContinue|Where-Object {!$_.HasExited})
}
function Assert-E186NotBusy{
    $running=@(Test-E186Busy)
    if($running.Count){throw "Eisplanet läuft (PID $($running.Id -join ', ')). Spiel normal schließen und erneut versuchen; kein Prozess wird beendet."}
}
function Read-E186Root([string]$Root){
    if(!(Test-Path -LiteralPath $Root)){return $null}
    if(!(Test-Path -LiteralPath $Root -PathType Container)){throw 'Installationsziel ist kein Ordner.'}
    Assert-E186NoReparse $Root
    $marker=Join-Path $Root '.e186-root.json'
    if(!(Test-Path -LiteralPath $marker)){
        $existing=@(Get-ChildItem -LiteralPath $Root -Force)
        if(@($existing|Where-Object {$_.Name -ne '.e186.lock' -or $_.PSIsContainer -or ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $_.Length -ne 0}).Count){
            throw 'Bestehender, nicht verwalteter Ordner wird nicht übernommen.'
        }
        return $null
    }
    $m=Read-E186Json $marker
    if($m.schema -cne 'eisplanet.playtest-root/v1' -or [string]$m.install_id -cnotmatch '^[0-9a-f]{32}$'){throw 'Ungültige E186-Verwaltungsmarke.'}
    $m
}
function New-E186State([string]$InstallId,[long]$Generation,$Active,$Previous){
    [ordered]@{schema='eisplanet.playtest-selection/v1';install_id=$InstallId;generation=$Generation;active=$Active;previous=$Previous;
      changed_utc=[DateTime]::UtcNow.ToString('o')}
}
function Assert-E186Identity($Record){
    if($null -eq $Record){return}
    if([string]$Record.id -cnotmatch '^p-[0-9a-f]{64}$' -or !(Test-E186Hash $Record.archive_sha256) -or
       $Record.id -cne ('p-'+$Record.archive_sha256.ToLowerInvariant()) -or !(Test-E186Hash $Record.manifest_sha256) -or
       [string]$Record.commit -cnotmatch '^[0-9a-f]{40}([0-9a-f]{24})?$' -or $Record.target -cne 'x86_64-pc-windows-msvc' -or
       $Record.files -lt 1 -or $Record.files -gt $script:MaxFiles -or $Record.bytes -lt 0 -or $Record.bytes -gt $script:MaxExtracted){
        throw 'Ungültiger Paketidentitätsdatensatz.'
    }
    Read-E186Version ([string]$Record.version)|Out-Null
}
function Assert-E186State($State,[string]$InstallId){
    if($State.schema -cne 'eisplanet.playtest-selection/v1' -or $State.install_id -cne $InstallId -or
       ($State.generation -isnot [long] -and $State.generation -isnot [int]) -or $State.generation -lt 0 -or $State.generation -ge [long]::MaxValue){
       throw 'Ungültiger lokaler Versionszeiger.'
    }
    Assert-E186Identity $State.active;Assert-E186Identity $State.previous
    if($State.active -and $State.previous -and $State.active.id -eq $State.previous.id){throw 'Aktive/Vorherige Paketidentität doppelt.'}
}
function Get-E186State([string]$Root,$Marker) {
    if(!$Marker){return $null}
    $path=Join-Path $Root 'CURRENT.json'
    $s=Read-E186Json $path;Assert-E186State $s $Marker.install_id
    $s
}
function Get-E186StateFingerprint([string]$Root){
    $path=Join-Path $Root 'CURRENT.json'
    if(Test-Path -LiteralPath $path -PathType Leaf){Assert-E186NoReparse $path;Get-E186Sha $path}else{'absent'}
}
function Open-E186RootLock([string]$Root){
    $before=Read-E186Root $Root
    Assert-E186NotBusy
    [IO.Directory]::CreateDirectory($Root)|Out-Null
    Assert-E186NoReparse $Root
    $lockPath=Join-Path $Root '.e186.lock'
    Assert-E186NoReparse $lockPath
    try{$lock=[IO.File]::Open($lockPath,[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)}
    catch{throw "Andere E186-Verwaltung aktiv oder Sperre nicht zugänglich: $($_.Exception.Message)"}
    try{
        $marker=Read-E186Root $Root
        $created=$false
        if(!$marker){
            $created=$true
            $marker=[ordered]@{schema='eisplanet.playtest-root/v1';install_id=[guid]::NewGuid().ToString('N')}
            Write-E186NewJson (Join-Path $Root '.e186-root.json') $marker
        }
        foreach($name in @('packages','staging','transactions','history','quarantine','states')){
            $p=Join-Path $Root $name;Assert-E186NoReparse $p
            [IO.Directory]::CreateDirectory($p)|Out-Null;Assert-E186NoReparse $p
        }
        $current=Join-Path $Root 'CURRENT.json'
        if($created -and !(Test-Path -LiteralPath $current)){
            Write-E186NewJson $current (New-E186State $marker.install_id 0 $null $null)
        }
        [ordered]@{Root=$Root;Marker=$marker;Stream=$lock;Created=$created}
    }catch{$lock.Dispose();throw}
}
function Close-E186RootLock($Lock){if($Lock){$Lock.Stream.Dispose()}}
function Get-E186PackagePath([string]$Root,$Record){
    Assert-E186Identity $Record
    if(!$Record){throw 'Kein Paket ausgewählt.'}
    Get-E186Child $Root ('packages/'+$Record.id)
}
function Verify-E186Installed([string]$Root,$Record){
    $path=Get-E186PackagePath $Root $Record
    Assert-E186NoReparse $path
    if(!(Test-Path -LiteralPath $path -PathType Container)){throw "Installierte Paketversion fehlt: $($Record.id)"}
    $mf=Join-Path $path 'manifest.json'
    Assert-E186NoReparse $mf
    $fi=Get-Item -LiteralPath $mf -Force
    if($fi.PSIsContainer -or $fi.Length -gt $script:MaxManifest){throw 'Installiertes Manifest ungültig.'}
    $m=Read-E186Manifest ([IO.File]::ReadAllBytes($mf))
    if($m.Sha256 -ine $Record.manifest_sha256 -or $m.Manifest.version -cne $Record.version -or
       $m.Manifest.commit -cne $Record.commit -or $m.Manifest.target -cne $Record.target -or
       $m.Files.Count -ne $Record.files -or $m.Bytes -ne $Record.bytes){throw "Installierte Paketidentität stimmt nicht: $($Record.id)"}
    $seen=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    # Inspect recursively without following a single link.
    $stack=[Collections.Generic.Stack[string]]::new();$stack.Push($path)
    while($stack.Count){
        foreach($item in Get-ChildItem -LiteralPath $stack.Pop() -Force){
            if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Reparse-Point in installierter Version: $($item.Name)"}
            $rel=[IO.Path]::GetRelativePath($path,$item.FullName).Replace('\','/')
            if($item.PSIsContainer){
                if(!$m.Directories.ContainsKey($rel) -or $m.Directories[$rel] -cne $rel){throw "Unerwarteter Ordner in installierter Version: $rel"}
                $stack.Push($item.FullName);continue
            }
            if($rel -ceq 'manifest.json'){continue}
            if(!$seen.Add($rel) -or !$m.Files.ContainsKey($rel) -or $m.Files[$rel].path -cne $rel){throw "Unerwartete Datei in installierter Version: $rel"}
            if($item.Length -ne $m.Files[$rel].bytes -or (Get-E186Sha $item.FullName) -cne $m.Files[$rel].sha256){throw "Installierte Datei beschädigt: $rel"}
        }
    }
    if($seen.Count -ne $m.Files.Count){throw 'Installierte Version unvollständig.'}
    $m
}
function Save-E186Selection($Lock,$Next,[string]$ExpectedFingerprint){
    $root=$Lock.Root
    Assert-E186State $Next $Lock.Marker.install_id
    Assert-E186NotBusy
    if((Get-E186StateFingerprint $root) -cne $ExpectedFingerprint){throw 'CURRENT änderte sich; neue Vorschau erforderlich.'}
    $nonce=[guid]::NewGuid().ToString('N')
    $temp=Join-Path $root ".e186-current-$nonce.tmp"
    $current=Join-Path $root 'CURRENT.json'
    $backup=Join-Path $root "states/backup-$nonce.json"
    try{
        Write-E186NewJson $temp $Next
        if(Test-Path -LiteralPath $current){
            Assert-E186NoReparse $current;Assert-E186NoReparse $backup
            [IO.File]::Replace($temp,$current,$backup)
        }else{[IO.File]::Move($temp,$current)}
    }finally{
        if(Test-Path -LiteralPath $temp -PathType Leaf){Assert-E186NoReparse $temp;[IO.File]::Delete($temp)}
    }
}
function Get-E186Comparison($Current,$Candidate){
    if(!$Current -or !$Current.active){return [ordered]@{relation='initial';warning='Erste verwaltete Installation.'}}
    $old=$Current.active
    if($old.id -ceq $Candidate.id){return [ordered]@{relation='identical_archive';warning='Dieses exakte Archiv ist bereits aktiv.'}}
    $order=Compare-E186Version $Candidate.version $old.version
    if($order -lt 0){return [ordered]@{relation='downgrade';warning='Niedrigere semantische Version; nur ausdrücklich zulassen. Save-Kompatibilität nicht garantiert.'}}
    if($order -gt 0){return [ordered]@{relation='upgrade';warning='Höhere semantische Versionsnummer. Save-Kompatibilität nicht automatisch garantiert.'}}
    if($old.commit -ceq $Candidate.commit){return [ordered]@{relation='same_version_commit';warning='Gleiche Version und gleicher Commit, aber anderes verifiziertes Archiv. Kein chronologischer Versionssprung.'}}
    [ordered]@{relation='same_version_other_commit';warning='Gleiche Version, anderer Commit; Commit-Chronologie ohne Git nicht feststellbar.'}
}
function Write-E186Journal([string]$Root,[string]$Token,$Record,$Marker,[string]$Fingerprint){
    $j=[ordered]@{schema='eisplanet.playtest-transaction/v1';install_id=$Marker.install_id;token=$Token;
      candidate=$Record;base_current_sha256=$Fingerprint;started_utc=[DateTime]::UtcNow.ToString('o')}
    $path=Join-Path $Root "transactions/$Token.json"
    Write-E186NewJson $path $j
    $path
}
function Read-E186Journal([string]$Path,$Marker){
    $j=Read-E186Json $Path
    if($j.schema -cne 'eisplanet.playtest-transaction/v1' -or $j.install_id -cne $Marker.install_id -or
       [string]$j.token -cnotmatch '^[0-9a-f]{32}$' -or [IO.Path]::GetFileName($Path) -cne ($j.token+'.json') -or
       !(Test-E186Hash $j.base_current_sha256)){throw 'Ungültiger E186-Transaktionseintrag.'}
    Assert-E186Identity $j.candidate
    $j
}
function Expand-E186Verified($Opened,[string]$Stage,[scriptblock]$TestHook=$null){
    if(Test-Path -LiteralPath $Stage){throw 'Staging muss neu sein.'}
    [IO.Directory]::CreateDirectory($Stage)|Out-Null;Assert-E186NoReparse $Stage
    $count=0
    foreach($f in $Opened.Manifest.Files.Values){
        $dest=Get-E186Child $Stage $f.path
        $dir=[IO.Path]::GetDirectoryName($dest)
        Assert-E186NoReparse $dir
        [IO.Directory]::CreateDirectory($dir)|Out-Null;Assert-E186NoReparse $dir
        $s=$Opened.Entries[$f.path].Open()
        $out=$null
        try{
            $out=[IO.File]::Open($dest,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
            $sha=Copy-E186Stream $s $f.bytes $out
            if($sha -cne $f.sha256){throw "ZIP-Datei bei Entpacken verändert: $($f.path)"}
            $out.Flush()
        }finally{if($out){$out.Dispose()};$s.Dispose()}
        $count++
        if($TestHook -and $count -eq 1){& $TestHook 'partial-staging'}
    }
    $e=$Opened.Entries['manifest.json'];$s=$e.Open();$f=$null
    try{
        $f=[IO.File]::Open((Join-Path $Stage 'manifest.json'),[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
        if((Copy-E186Stream $s $e.Length $f) -cne $Opened.Manifest.Sha256){throw 'Manifest verändert.'}
        $f.Flush($true)
    }finally{if($f){$f.Dispose()};$s.Dispose()}
}
function Invoke-E186Install($Lock,$Opened,$Current,[string]$ExpectedFingerprint,[scriptblock]$TestHook=$null){
    $root=$Lock.Root;$candidate=Get-E186Identity $Opened
    if($Current.active -and $Current.active.id -ceq $candidate.id){Verify-E186Installed $root $candidate|Out-Null;return 'unchanged'}
    if((Get-E186StateFingerprint $root) -cne $ExpectedFingerprint){throw 'Versionszeiger während Installation geändert.'}
    Assert-E186NotBusy
    $token=[guid]::NewGuid().ToString('N')
    $journal=Write-E186Journal $root $token $candidate $Lock.Marker $ExpectedFingerprint
    $stage=Get-E186Child $root ('staging/'+$token)
    $final=Get-E186PackagePath $root $candidate
    if(Test-Path -LiteralPath $final){
        # A previous interrupted publish can leave a complete but inactive version. It
        # can only be reused after full verification against the NEW independently trusted ZIP.
        Verify-E186Installed $root $candidate|Out-Null
    }else{
        Expand-E186Verified $Opened $stage $TestHook
        Assert-E186NotBusy
        Assert-E186NoReparse $stage;Assert-E186NoReparse $final
        [IO.Directory]::Move($stage,$final)
        Verify-E186Installed $root $candidate|Out-Null
    }
    if($TestHook){& $TestHook 'before-selection'}
    $next=New-E186State $Lock.Marker.install_id ($Current.generation+1) $candidate $Current.active
    Save-E186Selection $Lock $next $ExpectedFingerprint
    # Journal completed after pointer publication. On interruption, recovery never guesses
    # which package to activate, even if a fully extracted unselected directory exists.
    try{[IO.File]::Move($journal,(Join-Path $root "history/$token-completed.json"))}
    catch{Write-Warning 'Paket bereits ausgewählt; Journal blieb für Recover erhalten.';return 'installed_pending_journal'}
    'installed'
}
function Get-E186Pending([string]$Root,$Marker){
    $items=@()
    $dir=Join-Path $Root 'transactions';Assert-E186NoReparse $dir
    if(Test-Path -LiteralPath $dir -PathType Container){
        foreach($p in Get-ChildItem -LiteralPath $dir -File -Force -Filter '*.json'){
            try{
                $j=Read-E186Journal $p.FullName $Marker
                $stage=Join-Path $Root "staging/$($j.token)"
                $final=Get-E186PackagePath $Root $j.candidate
                $items+=@([ordered]@{token=$j.token;stage_exists=(Test-Path -LiteralPath $stage);version=$j.candidate.version;
                    id=$j.candidate.id;complete_dir_exists=(Test-Path -LiteralPath $final);valid=$true})
            }catch{$items+=@([ordered]@{valid=$false;file=$p.Name;reason=$_.Exception.Message})}
        }
    }
    $items
}
function Invoke-E186Quarantine($Lock){
    $root=$Lock.Root;$pending=@(Get-E186Pending $root $Lock.Marker);$count=0
    foreach($x in $pending){
        if(!$x.valid){Write-Warning "Unbekanntes Journal bleibt unberührt: $($x.file)";continue}
        $token=$x.token;$stage=Join-Path $root "staging/$token";$j=Join-Path $root "transactions/$token.json"
        if(Test-Path -LiteralPath $stage){
            Assert-E186NoReparse $stage
            if(!(Test-Path -LiteralPath $stage -PathType Container)){throw 'Staging ist kein Ordner.'}
            # Rename only updater-owned staging approved by its journal. No recursive deletion.
            $q=Join-Path $root "quarantine/$token"
            Assert-E186NoReparse $q
            if(Test-Path -LiteralPath $q){throw 'Quarantäneziel existiert bereits.'}
            [IO.Directory]::Move($stage,$q)
        }
        Assert-E186NoReparse $j
        [IO.File]::Move($j,(Join-Path $root "history/$token-recovered.json"))
        $count++
    }
    $count
}
function Get-E186RecoveryPlan([string]$Root,$Marker){
    $current=$null;$errorText=$null
    try{
        $current=Get-E186State $Root $Marker
        if($current.active){Verify-E186Installed $Root $current.active|Out-Null}
        return [ordered]@{current_valid=$true;restore=$null;generation=$current.generation;pending=@(Get-E186Pending $Root $Marker);reason='Aktiver Zeiger gültig; offene Transaktionen bleiben unaktiv.'}
    }catch{$errorText=$_.Exception.Message}
    if($current -and $current.previous){
        try{
            Verify-E186Installed $Root $current.previous|Out-Null
            $s=New-E186State $Marker.install_id ($current.generation+1) $current.previous $null
            return [ordered]@{current_valid=$false;restore=$s;generation=$current.generation;pending=@(Get-E186Pending $Root $Marker);reason=$errorText}
        }catch{}
    }
    $backups=@()
    Assert-E186NoReparse (Join-Path $Root 'states')
    foreach($p in @(Get-ChildItem -LiteralPath (Join-Path $Root 'states') -Filter 'backup-*.json' -File -ErrorAction SilentlyContinue)){
        try{$b=Read-E186Json $p.FullName;Assert-E186State $b $Marker.install_id;if($b.active){$backups+=@($b)}}catch{}
    }
    foreach($b in ($backups|Sort-Object generation -Descending)){
        try{
            Verify-E186Installed $Root $b.active|Out-Null
            $verifiedPrevious=$null
            if($b.previous){
                try{Verify-E186Installed $Root $b.previous|Out-Null;$verifiedPrevious=$b.previous}catch{}
            }
            $next=New-E186State $Marker.install_id ([Math]::Max($b.generation, $(if($current){$current.generation}else{0}))+1) $b.active $verifiedPrevious
            return [ordered]@{current_valid=$false;restore=$next;generation=$b.generation;pending=@(Get-E186Pending $Root $Marker);reason=$errorText}
        }catch{}
    }
    # If initialization was interrupted before the first pointer was even created,
    # an explicitly empty root may be recovered without activating an unknown package.
    Assert-E186NoReparse (Join-Path $Root 'packages')
    if(@(Get-ChildItem -LiteralPath (Join-Path $Root 'packages') -Force -ErrorAction SilentlyContinue).Count -eq 0){
        $s=New-E186State $Marker.install_id 0 $null $null
        return [ordered]@{current_valid=$false;restore=$s;generation=0;pending=@(Get-E186Pending $Root $Marker);reason='Unterbrochene Erstinitialisierung; keine aktivierbare Version.'}
    }
    throw "Kein verifizierter Wiederherstellungsstand gefunden: $errorText"
}
