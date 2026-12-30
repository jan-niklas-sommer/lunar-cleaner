# Windows-only QA for native, centered, unobstructed grass-on-snow heart shots.
# No image output or writes. Compare frames of the same aspect ratio and exposure.
param(
    [Parameter(Mandatory = $true)]
    [string] $Bild
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$path = (Resolve-Path -LiteralPath $Bild).Path
$bitmap = [System.Drawing.Bitmap]::new($path)
try {
    $width = $bitmap.Width
    $height = $bitmap.Height
    $step = [math]::Max(1, [int][math]::Ceiling($width / 540.0))
    $tops = [int[]]::new([int][math]::Ceiling($width / $step))
    $rows = [System.Collections.Generic.List[int[]]]::new()
    $minX = $tops.Length
    $maxX = -1
    $minY = $height
    $maxY = -1
    $length = 0

    for ($y = 0; $y -lt $height; $y += $step) {
        $edges = [System.Collections.Generic.List[int]]::new()
        $inside = $false
        for ($x = 0; $x -lt $width; $x += $step) {
            $p = $bitmap.GetPixel($x, $y)
            $green = $p.G -gt $p.R -and ([int]$p.G - [int]$p.B) -gt 11
            if ($inside -ne $green) {
                $edges.Add($x)
                $inside = $green
            }
            if ($green) {
                $column = [int]($x / $step)
                $minX = [math]::Min($minX, $column)
                $maxX = [math]::Max($maxX, $column)
                if ($tops[$column] -eq 0) { $tops[$column] = $y + 1 }
            }
        }
        if ($inside) { $edges.Add($width) }
        if ($edges.Count -gt 0) {
            $minY = [math]::Min($y, $minY)
            $maxY = $y
            $rows.Add($edges.ToArray())
            for ($i = 0; $i -lt $edges.Count; $i += 2) {
                $length += $edges[$i+1] - $edges[$i]
            }
        }
    }
} finally {
    $bitmap.Dispose()
}

if ($maxX -lt 0) { throw 'No measurable green surface in this frame.' }
$span = $maxY - $minY + $step
$mid = ($minX + $maxX + 1) * $step / 2.0
$best = -1
$axis = 0.0
for ($offset = -15; $offset -le 15; $offset++) {
    $at = $mid + $step * $offset / 2.0
    $common = 0.0
    foreach ($row in $rows) {
        for ($i = 0; $i -lt $row.Length; $i += 2) {
            for ($j = 0; $j -lt $row.Length; $j += 2) {
                $end = [math]::Min([double]$row[$i+1], 2.0*$at - $row[$j])
                $begin = [math]::Max([double]$row[$i], 2.0*$at - $row[$j+1])
                $common += [math]::Max(0.0, $end - $begin)
            }
        }
    }
    if ($common -gt $best) {
        $best = $common
        $axis = $at
    }
}
$split = [int][math]::Floor($axis / $step + 0.5)
$topLeft = $height
$topRight = $height
$cleft = 0
for ($i = $minX; $i -le $maxX; $i++) {
    if ($tops[$i] -eq 0) { continue }
    $y = $tops[$i] - 1
    if ($i -lt $split) { $topLeft = [math]::Min($topLeft, $y) }
    else { $topRight = [math]::Min($topRight, $y) }
    if ([math]::Abs($i-$split) -le 0.13*($maxX-$minX)) {
        $cleft = [math]::Max($cleft, $y)
    }
}
[pscustomobject]@{
    Frame = [System.IO.Path]::GetFileName($path)
    Width = $width
    Height = $height
    SampleStep = $step
    AxisPx = $axis
    HeartSpanPx = $span
    VerticalMirrorPercent = [math]::Round(100.0*$best/$length, 1)
    LobeDifferencePercent = [math]::Round(100.0*[math]::Abs($topLeft-$topRight)/$span, 1)
    CleftDepthPercent = [math]::Round(100.0*($cleft-[math]::Max($topLeft, $topRight))/$span, 1)
}