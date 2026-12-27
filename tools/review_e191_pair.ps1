# Explicit E191 local native pair proof. Run ONLY in the coordinator's exclusive
# GPU slot. No real player profile, clipboard, public tunnel or OS input.
[CmdletBinding(DefaultParameterSetName='Run')]
param(
  [Parameter(Mandatory)][string]$Executable,
  [Parameter(Mandatory,ParameterSetName='Run')][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha,
  [Parameter(Mandatory,ParameterSetName='Run')][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedAssetsSha,
  [Parameter(Mandatory,ParameterSetName='Run')][ValidatePattern('^[0-9A-Fa-f]{40}$')][string]$ExpectedCommit,
  [Parameter(Mandatory,ParameterSetName='Run')][string]$ReviewRoot,
  [Parameter(ParameterSetName='Run')][ValidateRange(60,350)][int]$TimeoutSeconds=205,
  [Parameter(ParameterSetName='Run')][switch]$ConsentCancel,
  [Parameter(ParameterSetName='Run')][switch]$LocalePurchase,
  [Parameter(Mandatory,ParameterSetName='Fingerprint')][switch]$FingerprintOnly
)
$ErrorActionPreference='Stop'
if($LocalePurchase -and !$PSBoundParameters.ContainsKey('TimeoutSeconds')){$TimeoutSeconds=340}
if(!$IsWindows -or $PSVersionTable.PSVersion -lt [version]'7.4'){throw 'Windows / PowerShell 7.4+ required.'}
function Assert-PlainPath([string]$path){
    $item=Get-Item -LiteralPath $path -ErrorAction Stop
    for($p=$item;$null-ne$p;$p=if($p.PSIsContainer){$p.Parent}else{$p.Directory}){
        if($p.Attributes-band [IO.FileAttributes]::ReparsePoint){throw 'Frozen/review path includes a reparse point.'}
    }
}
function Get-AssetTreeSha([string]$directory){
    Assert-PlainPath $directory
    if(!(Test-Path -LiteralPath $directory -PathType Container)){throw 'Frozen assets directory missing.'}
    $lines=[System.Collections.Generic.List[string]]::new()
    foreach($entry in Get-ChildItem -LiteralPath $directory -Force -Recurse){
        if($entry.Attributes-band [IO.FileAttributes]::ReparsePoint){throw 'Frozen assets contain a reparse point.'}
        if(!$entry.PSIsContainer){
            $relative=[IO.Path]::GetRelativePath($directory,$entry.FullName).Replace('\','/')
            if($relative.Contains("`t") -or $relative.Contains("`n") -or $relative.Contains("`r")){throw 'Ambiguous frozen asset filename.'}
            $hash=(Get-FileHash -LiteralPath $entry.FullName -Algorithm SHA256).Hash
            $lines.Add("$relative`t$($entry.Length.ToString([Globalization.CultureInfo]::InvariantCulture))`t$hash")
        }
    }
    if(!$lines.Count){throw 'Frozen asset tree is empty.'}
    [string[]]$sorted=$lines.ToArray();[Array]::Sort($sorted,[StringComparer]::Ordinal)
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.UTF8Encoding]::new($false).GetBytes(($sorted -join "`n"))))
}
if(![IO.Path]::IsPathFullyQualified($Executable)){throw 'Executable must be an explicit absolute local frozen path.'}
$exe=[IO.Path]::GetFullPath($Executable)
if($exe-notmatch '^[A-Za-z]:\\' -or [IO.Path]::GetFileName($exe)-ne'eisplanet.exe' -or !(Test-Path -LiteralPath $exe -PathType Leaf)){throw 'Expected existing local frozen eisplanet.exe.'}
Assert-PlainPath $exe
$wd=[IO.Path]::GetDirectoryName($exe);$assetDir=Join-Path $wd 'assets'
$exeSha=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
$assetsSha=Get-AssetTreeSha $assetDir
if($FingerprintOnly){[pscustomobject]@{exe_sha256=$exeSha;assets_sha256=$assetsSha}|ConvertTo-Json -Compress;return}
if($exeSha-ne$ExpectedSha -or $assetsSha-ne$ExpectedAssetsSha){throw 'Frozen EXE or complete matching asset tree fingerprint mismatch.'}
if(![IO.Path]::IsPathFullyQualified($ReviewRoot)){throw 'ReviewRoot must be a fully qualified local directory.'}
$root=[IO.Path]::GetFullPath($ReviewRoot)
if($root-notmatch '^[A-Za-z]:\\' -or [IO.Path]::GetFileName($root)-notmatch '^e191-pair-[A-Za-z0-9._-]+$' -or (Test-Path -LiteralPath $root) -or !(Test-Path -LiteralPath ([IO.Path]::GetDirectoryName($root)) -PathType Container)){throw 'Use a fresh explicit e191-pair-* directory with existing local parent.'}
Assert-PlainPath ([IO.Path]::GetDirectoryName($root))
if(Get-Process -Name 'eisplanet' -ErrorAction SilentlyContinue){throw 'Another Eisplanet process exists; do not launch or disturb it.'}
[IO.Directory]::CreateDirectory($root)|Out-Null
. (Join-Path $PSScriptRoot 'test_world.ps1')
New-EisplanetTestWorld -Root $root -Kind review
$utf8=[Text.UTF8Encoding]::new($false)
foreach($peer in 'host','guest'){
    $profile=Join-Path $root "$peer-profile"
    [IO.Directory]::CreateDirectory((Join-Path $profile 'Eisplanet'))|Out-Null
    [IO.Directory]::CreateDirectory((Join-Path $root "$peer-proof"))|Out-Null
    [IO.File]::WriteAllText((Join-Path $profile 'e191-review.marker'),'EISPLANET-E191-PAIR-REVIEW-V1',$utf8)
    [IO.File]::WriteAllText((Join-Path $profile 'Eisplanet/einstellungen.toml'),'master = 0.0',$utf8)
}
$exchange=Join-Path $root 'exchange';$logs=Join-Path $root 'logs'
[IO.Directory]::CreateDirectory($exchange)|Out-Null;[IO.Directory]::CreateDirectory($logs)|Out-Null
# Preserve even present-empty inherited env values exactly. Only the child
# receives the review flags and isolated data locations, not the user shell.
function Invoke-ReviewEnvironment([hashtable]$values,[scriptblock]$launch){
    $keys=@(@('BEVY_ASSET_ROOT','CARGO_MANIFEST_DIR','RUST_LOG')+@($values.Keys)+@(Get-ChildItem Env:|Where-Object {$_.Name-like'EISPLANET_*'-or$_.Name-like'LUNEX_*'}|ForEach-Object {$_.Name}))|Sort-Object -Unique
    $old=@{};foreach($k in $keys){$e=Get-Item -LiteralPath "Env:$k" -ErrorAction SilentlyContinue;if($null-ne$e){$old[$k]=[string]$e.Value}}
    if($PSVersionTable.PSVersion-lt[version]'7.5'-and @($old.Values|Where-Object {$_-eq''}).Count){throw 'PowerShell 7.5+ required to preserve present-empty environment entries.'}
    try{
        foreach($k in $keys){if(Test-Path -LiteralPath "Env:$k"){Remove-Item -LiteralPath "Env:$k"}}
        foreach($k in $values.Keys){Set-Item -LiteralPath "Env:$k" -Value $values[$k]}
        & $launch
    }finally{
        foreach($k in $keys){if($old.ContainsKey($k)){Set-Item -LiteralPath "Env:$k" -Value $old[$k]}elseif(Test-Path -LiteralPath "Env:$k"){Remove-Item -LiteralPath "Env:$k"}}
    }
}
$owned=[System.Collections.Generic.List[object]]::new()
function Assert-NoForeignGame {
    foreach($p in Get-Process -Name 'eisplanet' -ErrorAction SilentlyContinue){
        if($p.HasExited){continue}
        $matches=@($owned|Where-Object {$_.Pid-eq$p.Id -and $_.Started-eq$p.StartTime.ToUniversalTime().Ticks})
        if($matches.Count-ne 1){throw 'Foreign Eisplanet process appeared; abort only our own review children.'}
    }
}
function Start-Peer([string]$peer){
    Assert-NoForeignGame
    $profile=Join-Path $root "$peer-profile"
    $child=@{'EISPLANET_TEST_WORLD'=$root;'LOCALAPPDATA'=$profile;'APPDATA'=$profile;'XDG_DATA_HOME'=$profile;'EISPLANET_E191_REVIEW_PAIR'=$peer;'EISPLANET_E191_REVIEW_PAIR_COMMIT'=$ExpectedCommit.ToLowerInvariant();'EISPLANET_REVIEW_SIZE'='1280x720';'EISPLANET_VOLUME'='1';'VK_LOADER_LAYERS_DISABLE'='~implicit~'}
    if($ConsentCancel){$child['EISPLANET_E191_REVIEW_PAIR_CONSENT_CANCEL']='1'}
    if($LocalePurchase){$child['EISPLANET_E191_REVIEW_PAIR_LOCALE_PURCHASE']='1'}
    $process=Invoke-ReviewEnvironment $child {Start-Process -FilePath $exe -WorkingDirectory $wd -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $logs "$peer.stdout.private.log") -RedirectStandardError (Join-Path $logs "$peer.stderr.private.log")}
    # Register exactly the Process object and start ticks immediately after our
    # own launch. A reused PID is never permission to terminate a new process.
    try{$started=$process.StartTime.ToUniversalTime().Ticks}catch{if(!$process.HasExited){$process.Kill();$null=$process.WaitForExit(5000)};throw}
    $record=[pscustomobject]@{Peer=$peer;Process=$process;Pid=$process.Id;Started=$started}
    $owned.Add($record);return $record
}
# Reuse the proven E105 focus strategy, ONLY for this exact owned guest
# window and once on the opt-in ordinary gameplay continuation. No injected OS
# keyboard/fake focus, no other window/thread/process control.
function Focus-NativeGuest([object]$r){
    if(!('E191LocaleReviewFocus' -as [type])){
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class E191LocaleReviewFocus {
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h,int n);
}
"@
    }
    $clock=[Diagnostics.Stopwatch]::StartNew()
    while($clock.Elapsed.TotalSeconds-lt15){
        Assert-NoForeignGame
        if($r.Process.HasExited-or$r.Peer-ne'guest'){throw 'Exact owned guest unavailable for native input.'}
        $r.Process.Refresh();$h=$r.Process.MainWindowHandle
        if($h-ne[IntPtr]::Zero){
            [uint32]$owner=0;$null=[E191LocaleReviewFocus]::GetWindowThreadProcessId($h,[ref]$owner)
            if($owner-ne$r.Pid-or$r.Started-ne$r.Process.StartTime.ToUniversalTime().Ticks){throw 'Foreign window identity.'}
            [uint32]$foregroundOwner=0;$null=[E191LocaleReviewFocus]::GetWindowThreadProcessId([E191LocaleReviewFocus]::GetForegroundWindow(),[ref]$foregroundOwner)
            if($foregroundOwner-eq$owner){return}
            $null=[E191LocaleReviewFocus]::ShowWindowAsync($h,9);$null=[E191LocaleReviewFocus]::SetForegroundWindow($h)
        }
        Start-Sleep -Milliseconds 150
    }
    throw 'Exact guest native focus could not be established; no fake focus.'
}
function Read-Receipt([string]$peer){
    $file=Join-Path $root "$peer-proof/pair.ok"
    if(!(Test-Path -LiteralPath $file -PathType Leaf)){throw "Missing $peer actual pass receipt."}
    Assert-PlainPath $file
    $map=@{};foreach($line in Get-Content -LiteralPath $file){
        if($line-notmatch '^([a-z_]+)=(\S+)$' -or $map.ContainsKey($Matches[1])){throw "Malformed $peer receipt."}
        $map[$Matches[1]]=$Matches[2]
    }
    $count=if($peer-eq'host'){1}else{6}
    if($LocalePurchase){$count+=2};$count=[string]$count
    $common=@{peer=$peer;status='pass';build_commit=$ExpectedCommit.ToLowerInvariant();local_loopback='true';pixel_gate='passed';accepted_screenshots=$count;no_save='true'}
    foreach($k in $common.Keys){if($map[$k]-cne$common[$k]){throw "Missing/incorrect $peer receipt $k."}}
    if(!$map['build_version'] -or $map['build_version']-like'*dirty*'){throw 'Unverifiable build version in native receipt.'}
    if($peer-eq'host'){
        $extra=@{actual_host_ui='true';real_departures='2';real_reconnections='2';host_preferences_unchanged='true'}
        if($LocalePurchase){$extra['host_round_unchanged_during_rejoins']='true'}else{$extra['host_round_unchanged']='true'}
    }
    else{
        $relayCount=if($ConsentCancel){'4'}else{'3'}
        $cancelProof=if($ConsentCancel){'true'}else{'false'}
        $extra=@{actual_join_ui='true';actual_loss_twice='true';conscious_modal_transport_rejoin='true';actual_cancel='true';actual_apply='true';actual_retry_ui='true';relay_connections=$relayCount;verified_host_rules_accepted='true';consent_cancel_verified=$cancelProof;stale_offer_rejected=$cancelProof}
    }
    if($LocalePurchase){
        $extra['locale_purchase']='true';$extra['local_purchase_language']=if($peer-eq'host'){'de'}else{'en'}
        $extra['actual_purchase_actor']='guest';$extra['actual_purchase_item']='feuerstock'
        $extra['ordinary_income_and_paid_purchase']='true';$extra['locale_long_labels_and_owned_state']='true'
        if($map['locale_purchase_fingerprint']-cnotmatch '^\d+\|\d+\|[1-9]\d*(\|[0-9a-f]{16}){4}$'){throw 'Missing genuine locale purchase fingerprint.'}
    }elseif($map.ContainsKey('locale_purchase')){throw 'Unexpected opt-in locale proof.'}
    foreach($k in $extra.Keys){if($map[$k]-cne$extra[$k]){throw "Missing/incorrect $peer lifecycle receipt $k."}}
    if($peer-eq'guest'){
        if($map['local_epochs']-notmatch '^\d+,\d+,\d+$'){throw 'Guest real SnapshotEpoch receipt missing.'}
        [uint64[]]$epochs=@($map['local_epochs'].Split(',')|ForEach-Object {[uint64]$_})
        if($epochs[0]-eq 0-or$epochs[1]-le$epochs[0]-or$epochs[2]-le$epochs[1]){throw 'Guest actual rejoin epochs did not advance.'}
    }
    return $map
}
function Read-PngProof([string]$peer,[string]$name){
    $file=Join-Path $root "$peer-proof/$name";Assert-PlainPath $file
    $stream=[IO.File]::OpenRead($file)
    try{
        $header=[byte[]]::new(24)
        if($stream.Read($header,0,24)-ne 24-or[Convert]::ToHexString([byte[]]$header[0..7])-ne'89504E470D0A1A0A'-or[Text.Encoding]::ASCII.GetString($header,12,4)-ne'IHDR'){throw 'Invalid native PNG evidence.'}
        $w=[int]($header[16]*16777216+$header[17]*65536+$header[18]*256+$header[19]);$h=[int]($header[20]*16777216+$header[21]*65536+$header[22]*256+$header[23])
        if($w-ne1280-or$h-ne720){throw 'Native proof resolution mismatch.'}
    }finally{$stream.Dispose()}
    [pscustomobject]@{peer=$peer;file=$name;width=$w;height=$h;sha256=(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash}
}
function Assert-Exited([object]$record){
    if(!$record.Process.HasExited){throw "$($record.Peer) remained live after review."}
    $record.Process.WaitForExit()
    if($record.Process.ExitCode-ne 0){throw "$($record.Peer) native review failed; inspect only isolated private logs."}
}
$timer=[Diagnostics.Stopwatch]::StartNew();$hostRecord=$null;$guestRecord=$null
try{
    $hostRecord=Start-Peer 'host'
    # Wait for the real UI-created HostInfo rendezvous; don't read/display its
    # synthetic code. The native guest independently validates it and uses it.
    $invite=Join-Path $exchange 'invite.private'
    while(!(Test-Path -LiteralPath $invite -PathType Leaf)){
        Assert-NoForeignGame
        if($hostRecord.Process.HasExited-or$timer.Elapsed.TotalSeconds-gt 45){throw 'Actual host invitation not available.'}
        Start-Sleep -Milliseconds 150
    }
    Assert-PlainPath $invite
    $guestRecord=Start-Peer 'guest';$localeFocused=$false
    while(!$hostRecord.Process.HasExited-or!$guestRecord.Process.HasExited){
        Assert-NoForeignGame
        if($timer.Elapsed.TotalSeconds-gt$TimeoutSeconds){throw 'Bounded pair review timeout.'}
        if($LocalePurchase-and!$localeFocused-and(Test-Path -LiteralPath (Join-Path $exchange 'guest-locale-ready') -PathType Leaf)){
            Assert-PlainPath (Join-Path $exchange 'guest-locale-ready');Focus-NativeGuest $guestRecord;$localeFocused=$true
        }
        foreach($record in $owned){if($record.Process.HasExited){Assert-Exited $record}}
        Start-Sleep -Milliseconds 200
    }
    Assert-Exited $hostRecord;Assert-Exited $guestRecord
    $hostReceipt=Read-Receipt 'host';$guestReceipt=Read-Receipt 'guest'
    if($hostReceipt['build_version']-cne$guestReceipt['build_version']){throw 'Frozen peer build identities differ.'}
    if($LocalePurchase-and(!$localeFocused-or$hostReceipt['locale_purchase_fingerprint']-cne$guestReceipt['locale_purchase_fingerprint'])){throw 'Native localized guest paid purchase proof differs across peers.'}
    $pictures=@(Read-PngProof 'host' 'host-play.png')
    foreach($name in 'guest-play.png','guest-pause.png','guest-settings-lost.png','guest-settings-rejoined.png','guest-pause-applied.png','guest-pause-rejoined.png'){$pictures+=Read-PngProof 'guest' $name}
    if($LocalePurchase){foreach($peer in 'host','guest'){foreach($phase in 'before','after'){$pictures+=Read-PngProof $peer "$peer-locale-$phase.png"}}}
    foreach($peer in 'host','guest'){
        $proof=Join-Path $root "$peer-proof";$count=if($peer-eq'host'){1}else{6};if($LocalePurchase){$count+=2}
        if(@(Get-ChildItem -LiteralPath $proof -File -Filter '*.png').Count-ne$count){throw 'Unexpected additional native screenshot.'}
        if(Test-Path -LiteralPath (Join-Path $root "$peer-profile/Eisplanet/spielstand.eis")){throw 'Unexpected save in review profile.'}
    }
    if((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash-ne$ExpectedSha -or (Get-AssetTreeSha $assetDir)-ne$ExpectedAssetsSha){throw 'Frozen executable/assets changed during native pair.'}
    # Only sanitized, known-key results; never copy raw logs or rendezvous data.
    $summary=[ordered]@{status='passed';build_commit=$ExpectedCommit.ToLowerInvariant();build_version=$hostReceipt['build_version'];exe_sha256=$exeSha;assets_sha256=$assetsSha;size='1280x720';host_exit=0;guest_exit=0;actual_guest_epochs=$guestReceipt['local_epochs'];actual_loopback_connections=[int]$guestReceipt['relay_connections'];verified_host_rules_accepted=$true;actual_initial_consent_cancel=[bool]$ConsentCancel;stale_offer_rejected=[bool]$ConsentCancel;physical_two_pc=$false;external_tunnel=$false;screenshots=$pictures}
    if($LocalePurchase){$summary['locale_purchase']=[ordered]@{host='de';guest='en';actual_paid_guest_item='feuerstock';actual_same_fingerprint=$hostReceipt['locale_purchase_fingerprint'];localized_glyph_and_pixel_proof=$true;guest_preferences_persisted_after_reconnect=$true}}
    $dest=Join-Path $root 'summary.json';$bytes=$utf8.GetBytes(($summary|ConvertTo-Json -Depth 5));$out=[IO.File]::Open($dest,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try{$out.Write($bytes,0,$bytes.Length);$out.Flush()}finally{$out.Dispose()}
    'E191 native local pair PASS: actual UI Host/Join/verified host-rule acceptance/Pause, conscious settings through TCP loss/rejoin, Cancel/Apply, actual native Retry; seven gated screenshots. Physical two-PC/tunnel still separate.'
    if($LocalePurchase){'E120 optional proof PASS: real native ordinary income and paid guest catalogue purchase, exact matching receipts and ledger fingerprint, host DE / guest EN, four further 720p glyph/pixel screenshots.'}
    if($ConsentCancel){'E161 optional proof PASS: real Escape from first offer, no world install, new token, stale token rejected, actual new Accept; four loopback connections.'}
}finally{
    # Never use a process name/group kill. Only exact owned children even on
    # timeout/foreign process detection. No recursive deletion of any path.
    foreach($record in $owned){
        $p=$record.Process
        if(!$p.HasExited){
            $current=Get-Process -Id $record.Pid -ErrorAction SilentlyContinue
            if($null-ne$current-and!$current.HasExited-and$current.StartTime.ToUniversalTime().Ticks-eq$record.Started){$p.Kill();$null=$p.WaitForExit(5000)}
        }
    }
    # Remove only this run's explicit synthetic invitation files after both
    # peers exited, and only while the original checked local root remains.
    if(@($owned|Where-Object {!$_.Process.HasExited}).Count){throw 'Owned review child has not exited; private rendezvous remains isolated.'}
    Assert-PlainPath $root;Assert-PlainPath $exchange
    if([IO.Path]::GetFullPath($exchange)-eq(Join-Path $root 'exchange')){
        foreach($name in 'invite.private','invite.pending'){
            $path=Join-Path $exchange $name
            if(Test-Path -LiteralPath $path -PathType Leaf){Assert-PlainPath $path;Remove-Item -LiteralPath $path}
        }
    }
}
