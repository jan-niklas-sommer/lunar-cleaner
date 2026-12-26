param([Parameter(Mandatory=$true)][string]$ReviewRoot)
# E77: Resize only genuine captured Bevy GLB overview renders. No model or image substitution.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$root=(Resolve-Path $ReviewRoot).Path
$out=Join-Path $PSScriptRoot '../assets/ui/catalog'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$models=[ordered]@{
    atem='player-host'; jetpack='jetpack-jetpack'; feuerstock='early-feuerstock'; feuerzeug='early-feuerzeug'; sturmfeuerzeug='early-sturmfeuerzeug'; bunsenbrenner='early-bunsenbrenner'; unkrautbrenner='early-unkrautbrenner'; doppel_unkrautbrenner='early-doppel_unkrautbrenner';
    flammenwerfer='heavy-flammenwerfer'; grosser_flammenwerfer='heavy-grosser_flammenwerfer'; lava_gun='heavy-lava_gun'; lavawerfer='heavy-lavawerfer'; plasmapistole='heavy-plasmapistole'; plasmagewehr='heavy-plasmagewehr'; plasmawerfer='heavy-plasmawerfer';
    g_klasse='transport-g_klasse'; cessna='transport-cessna'; unimog='work-unimog'; hovercraft='work-hovercraft'; raumschiff='work-raumschiff';
    gasanschluss='supply-gasanschluss'; pipeline='supply-pipeline'; speicher='supply-speicher'; solarzelle='supply-solarzelle'; kleiner_roboter='bots-kleiner_roboter'; grosser_roboter='bots-grosser_roboter'; fahrzeughelfer='bots-helper';
}
$lines=@('# Katalogbilder – eigene Bevy-Modellrenderings','', 'Generiert ausschließlich aus den echten Projekt-GLB-Importen durch `tools/catalog_thumbnails.ps1` in 260 × 188 Pixel. Keine Fremdbilder. Die Bevy-Übersichtsaufnahmen entstanden bei der E40–E47-Sichtabnahme. Die rekonstruierten Assets und deren Quellen sind in `assets/models` dokumentiert. Atem zeigt den Astronauten, da bewusst kein Werkzeug existiert. Jetpack verwendet, solange kein GPU-Übersichtsrender vorliegt, die echte CPU-Projektion des exportierten E84-GLB.','', '## Ursprungsaufnahmen (letzte vorhandene Revision bevorzugt)','', '| Schlüssel | Render-Quelldatei | SHA-256 PNG |','|---|---|---|')
foreach($entry in $models.GetEnumerator()) {
    $name=$entry.Value+'-overview.png'
    $source=$null
    foreach($d in @('bevy-review-e40-weighted','bevy-review-e40-final','bevy-review-final','bevy-review')) {
        $p=Join-Path (Join-Path $root $d) $name
        if(Test-Path -LiteralPath $p) {$source=$p;break}
    }
    if(-not $source -and $entry.Key -eq 'jetpack') {
        $fallback=Join-Path $PSScriptRoot '../assets/models/jetpack/jetpack_overview.png'
        if(Test-Path -LiteralPath $fallback){$source=(Resolve-Path $fallback).Path}
    }
    if(-not $source) {throw "Missing source $name"}
    $src=[System.Drawing.Bitmap]::new($source)
    try {
        # Crop around the visible real model in its original photograph. Then
        # center with an equal border; never stretch aspect or alter model pixels.
        $bg=$src.GetPixel(0,0)
        $minX=$src.Width;$minY=$src.Height;$maxX=-1;$maxY=-1
        for($y=0;$y -lt $src.Height;$y+=8) {
            for($x=0;$x -lt $src.Width;$x+=8) {
                $c=$src.GetPixel($x,$y)
                if(([Math]::Abs([int]$c.R-[int]$bg.R)+[Math]::Abs([int]$c.G-[int]$bg.G)+[Math]::Abs([int]$c.B-[int]$bg.B)) -gt 32) {
                    $minX=[Math]::Min($minX,$x);$maxX=[Math]::Max($maxX,$x);$minY=[Math]::Min($minY,$y);$maxY=[Math]::Max($maxY,$y)
                }
            }
        }
        if($maxX -lt $minX + 16 -or $maxY -lt $minY + 16) {throw "No model visible: $source"}
        $x0=[Math]::Max(0,$minX-16);$y0=[Math]::Max(0,$minY-16)
        $x1=[Math]::Min($src.Width,$maxX+24);$y1=[Math]::Min($src.Height,$maxY+24)
        $w=$x1-$x0;$h=$y1-$y0
        $scale=[Math]::Min(236.0/$w,164.0/$h)
        $dw=[int]($w*$scale);$dh=[int]($h*$scale)
        $dst=[System.Drawing.Bitmap]::new(260,188)
        $g=[System.Drawing.Graphics]::FromImage($dst)
        try {
            $g.Clear($bg)
            $g.InterpolationMode=[System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $g.DrawImage($src,[System.Drawing.Rectangle]::new([int]((260-$dw)/2),[int]((188-$dh)/2),$dw,$dh),[System.Drawing.Rectangle]::new($x0,$y0,$w,$h),[System.Drawing.GraphicsUnit]::Pixel)
            $dst.Save((Join-Path $out ($entry.Key+'.png')),[System.Drawing.Imaging.ImageFormat]::Png)
        } finally { $g.Dispose();$dst.Dispose() }
    } finally {$src.Dispose()}
    $relative=if($entry.Key -eq 'jetpack' -and (Split-Path $source -Leaf) -eq 'jetpack_overview.png'){'assets/models/jetpack/jetpack_overview.png (CPU)'}else{(Split-Path (Split-Path $source -Parent) -Leaf)+'/'+(Split-Path $source -Leaf)}
    $lines+='| '+$entry.Key+' | '+$relative+' | '+(Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLowerInvariant()+' |'
}
$lines | Set-Content -Encoding utf8 -LiteralPath (Join-Path $out 'QUELLE.md')
"Generated $($models.Count) genuine model thumbnails."
