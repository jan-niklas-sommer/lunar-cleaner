# Shared core review/sandbox launcher contract. This function only marks a
# caller-created empty directory; it never creates/removes a personal profile.
function New-EisplanetTestWorld {
 [CmdletBinding()]
 param([Parameter(Mandatory=$true)][string]$Root,
       [ValidateSet('review','demo','sandbox')][string]$Kind='review')
 $full=[IO.Path]::GetFullPath($Root)
 if($IsWindows -and $full -notmatch '^[A-Za-z]:\\'){throw 'Test world must have an absolute local disk path.'}
 $dir=Get-Item -LiteralPath $full -ErrorAction Stop
 if(!$dir.PSIsContainer){throw 'Test world root must be a directory.'}
 for($p=$dir;$null-ne$p;$p=$p.Parent){if($p.Attributes-band [IO.FileAttributes]::ReparsePoint){throw 'Test world root may not redirect through a link/reparse point.'}}
 if(@(Get-ChildItem -LiteralPath $full -Force).Count){throw 'Test world root must be new and empty.'}
 # Native bootstrap validates containment, mode, fresh profile and file links
 # again before any preferences or saves can be opened.
 $id=[Guid]::NewGuid().ToString('N')
 $bytes=[Text.UTF8Encoding]::new($false).GetBytes("EISPLANET_TEST_WORLD_V1`nkind=$Kind`nid=$id`n")
 $f=[IO.File]::Open((Join-Path $full '.eisplanet-test-world'),[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
 try{$f.Write($bytes,0,$bytes.Length);$f.Flush()}finally{$f.Dispose()}
}
