#requires -Version 7.0
<# Final Windows compiler artifact only. Not a candidate, installer, upload or
   normal development command. An approved real E271 product and a separate
   explicit operator build confirmation are mandatory. #>
[CmdletBinding()]param(
    [Parameter(Mandatory)][ValidatePattern('^(?:[a-f0-9]{40}|[a-f0-9]{64})$')][string]$SourceCommit,
    [Parameter(Mandatory)][string]$TargetDirectory,
    [ValidateRange(1,8)][int]$Jobs=2,
    [switch]$AllowDependencyFetch,
    [switch]$ConfirmShippingBuild
)
. (Join-Path $PSScriptRoot 'Package-Library.ps1')
$PSNativeCommandUseErrorActionPreference=$false
if(!$IsWindows -or !$ConfirmShippingBuild){throw 'Final native Windows Shipping build requires explicit operator confirmation.'}
$repo=[IO.Path]::GetFullPath((Get-Git $PSScriptRoot @('rev-parse','--show-toplevel')))
$commit=Get-Git $repo @('rev-parse','--verify',"$SourceCommit^{commit}")
if($commit -cne $SourceCommit){throw 'Full immutable source commit required.'}
Assert-Source $repo $commit
$triple='x86_64-pc-windows-msvc'
$target=[IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($TargetDirectory))
$repoPrefix=[IO.Path]::TrimEndingDirectorySeparator($repo)+[IO.Path]::DirectorySeparatorChar
if($target -eq [IO.Path]::GetPathRoot($target) -or $target -eq $repo -or $target.StartsWith($repoPrefix,[StringComparison]::OrdinalIgnoreCase) -or !(Test-Path -LiteralPath $target -PathType Container)){
    throw 'Use an existing, explicit build cache outside the checkout; no new cache.'
}
Assert-NoReparse $target
# Fail closed BEFORE cargo metadata/build until the actual common native
# acceptance, normal Forest product approval and canonical crate root switch.
# A source-only/codefertig ticket or the release profile itself is not approval.
foreach($ticket in @('E271','E250')){
    $text=[IO.File]::ReadAllText((Join-Path $repo "tickets/$ticket.md"))
    if($text -cnotmatch '(?m)^-\s+\*\*Status\*\*\s+erledigt\s*$'){throw "$ticket actual acceptance is still open; shipping is deliberately blocked."}
}
$approval=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_planet/product_startup.rs'))
if($approval -cnotmatch 'static\s+APPROVED_PRODUCT\s*:\s*Option<ApprovedProduct>\s*=\s*Some\s*\('){throw 'Waldplanet normal product approval is absent; shipping is deliberately blocked.'}
$entry=Join-Path $repo 'examples/forest_planet_global_play.rs'
$source=[IO.File]::ReadAllText($entry)
if($source -cnotmatch 'windows_subsystem\s*=\s*"windows"' -or $source -cnotmatch '(?s)fn\s+main\s*\([^)]*\)[^{]*\{\s*(?:match\s+)?run_approved_product\(' -or
    $source -cnotmatch 'forest_product_entry::run_selected\s*\('){
    throw 'Normal approved GUI product entry and actual typed pre-world selector are not yet selected. Do not ship a legacy or example startup.'
}
# The executable target below must still be the same native crate root; a
# dormant prepare() call or independent second application cannot satisfy it.
$entryAdapter=[IO.File]::ReadAllText((Join-Path $repo 'src/forest_product_entry.rs'))
if($entryAdapter -cnotmatch 'NativeProductSources::prepare_selected\s*\(' -or $entryAdapter -cnotmatch 'run_native\s*\(\s*Some\(sources\)\s*\)'){
    throw 'Typed Forest product adapter does not invoke the shared actual native owner.'
}
$vars=@('RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','RUSTC','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','CARGO_BUILD_TARGET','CARGO_BUILD_RUSTFLAGS','CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER','CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS','CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER')
$overrides=@($vars|Where-Object {[Environment]::GetEnvironmentVariable($_,'Process')})+@(Get-ChildItem Env:|Where-Object {$_.Name -match '^CARGO_PROFILE_(SHIPPING|RELEASE)_' -and $_.Value}|ForEach-Object {$_.Name})
if($overrides.Count){throw "Nonstandard compiler/profile overrides refused: $($overrides -join ', ')"}
$sysroot=(& rustc --print sysroot);if($LASTEXITCODE -ne 0){throw 'Rust sysroot unavailable.'}
$lld=Join-Path $sysroot "lib/rustlib/$triple/bin/rust-lld.exe"
if(!(Test-Path -LiteralPath $lld -PathType Leaf)){throw 'Bundled MSVC Rust LLD is missing for the selected toolchain.'}
$rustVersion=(& rustc -Vv);if($LASTEXITCODE -ne 0){throw 'Rust version unavailable.'}
$cargoVersion=(& cargo -V);if($LASTEXITCODE -ne 0){throw 'Cargo version unavailable.'}
$offline=@();if(!$AllowDependencyFetch){$offline=@('--offline')}
$metadataRaw=(& cargo metadata --format-version 1 --locked @offline --filter-platform $triple);if($LASTEXITCODE -ne 0){throw 'Locked Cargo metadata failed.'}
$metadata=($metadataRaw -join "`n")|ConvertFrom-Json -AsHashtable
$project=@($metadata.packages|Where-Object {$_.name -ceq 'eisplanet' -and !$_.source})
if($project.Count -ne 1){throw 'Unambiguous real product package required.'}
$bin=@($project[0].targets|Where-Object {$_.name -ceq 'eisplanet' -and $_.kind -ccontains 'bin'})
if($bin.Count -ne 1 -or [IO.Path]::GetFullPath($bin[0].src_path) -ne [IO.Path]::GetFullPath($entry)){throw 'Normal eisplanet bin is not the approved canonical Forest crate root.'}
# Only this process and its one child Cargo command receive the explicit
# shipping LLD selection. No global cargo configuration or user env change.
try{
    [Environment]::SetEnvironmentVariable('CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER',$lld,'Process')
    [Environment]::SetEnvironmentVariable('CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS','-C linker-flavor=msvc-lld','Process')
    $lines=@(& cargo build --locked @offline --profile shipping --features shipping --bin eisplanet --target $triple --target-dir $target --jobs $Jobs --message-format=json-render-diagnostics)
    if($LASTEXITCODE -ne 0){throw 'Shipping compiler failed; no artifact declared.'}
}finally{
    [Environment]::SetEnvironmentVariable('CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER',$null,'Process')
    [Environment]::SetEnvironmentVariable('CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS',$null,'Process')
}
$artifacts=@(foreach($line in $lines){$row=$line|ConvertFrom-Json -AsHashtable;if($row.reason -ceq 'compiler-artifact' -and $row.target.name -ceq 'eisplanet' -and $row.target.kind -ccontains 'bin' -and $row.executable){$row}})
if($artifacts.Count -ne 1){throw 'Actual successful shipping executable artifact missing/ambiguous.'}
$exe=[IO.Path]::GetFullPath([string]$artifacts[0].executable)
$expected=[IO.Path]::GetFullPath((Join-Path $target "$triple/shipping"))+[IO.Path]::DirectorySeparatorChar
if(!$exe.StartsWith($expected,[StringComparison]::OrdinalIgnoreCase) -or !(Test-Path -LiteralPath $exe -PathType Leaf)){throw 'Actual shipping artifact path differs.'}
Assert-NoReparse $exe
# Check actual PE subsystem: PE32+ optional header Subsystem is offset 68;
# GUI=2 (no console), CUI=3. This is a real artifact check, not a launch.
$f=[IO.File]::OpenRead($exe);$reader=[IO.BinaryReader]::new($f)
try{
    if($f.Length -lt 256 -or $reader.ReadUInt16() -ne 0x5a4d){throw 'Not a valid DOS/PE binary.'}
    $f.Position=0x3c;$pe=[long]$reader.ReadUInt32()
    if($pe -lt 64 -or $pe+94 -gt $f.Length){throw 'Invalid PE offset.'}
    $f.Position=$pe;if($reader.ReadUInt32() -ne 0x00004550 -or $reader.ReadUInt16() -ne 0x8664){throw 'Not a valid Windows x64 PE binary.'}
    $f.Position=$pe+20;$optionalBytes=$reader.ReadUInt16();if($optionalBytes -lt 70){throw 'PE optional header too short.'}
    $f.Position=$pe+24;if($reader.ReadUInt16() -ne 0x020b){throw 'No PE32+ optional header.'}
    $f.Position=$pe+24+68;if($reader.ReadUInt16() -ne 2){throw 'Shipping binary is not Windows GUI subsystem; console-free gate failed.'}
}finally{$reader.Dispose();$f.Dispose()}
Assert-Source $repo $commit
[ordered]@{source_commit=$commit;target=$triple;profile='shipping';opt_level=3;lto='fat';codegen_units=1;incremental=$false;windows_gui_subsystem=$true;linker='toolchain-rust-lld-msvc';linker_sha256=(Get-Sha $lld);exe_sha256=(Get-Sha $exe);artifact=$exe;rustc=($rustVersion -join "`n");cargo=($cargoVersion -join "`n");native_acceptance=$false;release_published=$false}|ConvertTo-Json -Depth 4
