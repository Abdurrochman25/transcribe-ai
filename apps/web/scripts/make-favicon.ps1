# Generate aset favicon PNG dari geometri favicon.svg (sumber kebenaran desain).
# Pakai: powershell -File scripts/make-favicon.ps1  (dari apps/web)
# Output: static/favicon-32.png, static/apple-touch-icon.png, static/favicon.ico, static/favicon-192.png
#
# Metode: gambar di 512px (anti-alias penuh) lalu turunkan ukuran bicubic.

Add-Type -AssemblyName System.Drawing

$ErrorActionPreference = 'Stop'

$Ink    = [System.Drawing.Color]::FromArgb(255, 20, 20, 20)    # #141414
$Ground = [System.Drawing.Color]::FromArgb(255, 242, 244, 247) # #f2f4f7

function New-RoundRect([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
	$p = New-Object System.Drawing.Drawing2D.GraphicsPath
	$d = 2 * $r
	$p.AddArc($x, $y, $d, $d, 180, 90)
	$p.AddArc(($x + $w - $d), $y, $d, $d, 270, 90)
	$p.AddArc(($x + $w - $d), ($y + $h - $d), $d, $d, 0, 90)
	$p.AddArc($x, ($y + $h - $d), $d, $d, 90, 90)
	$p.CloseFigure()
	return $p
}

# --- gambar master 512px (grid 32 * skala 16) ---
$S = 512
$k = $S / 32.0
$bmp = New-Object System.Drawing.Bitmap($S, $S)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.Clear([System.Drawing.Color]::Transparent)

$chip = New-RoundRect 0 0 $S $S (7 * $k)
$g.FillPath((New-Object System.Drawing.SolidBrush($Ink)), $chip)

$bars = @(
	@{ x = 6.25;  y = 13.0; h = 9.0 },
	@{ x = 11.125; y = 10.0; h = 15.0 },
	@{ x = 16.0;  y = 7.0;  h = 21.0 },
	@{ x = 20.875; y = 11.5; h = 12.0 },
	@{ x = 25.75; y = 14.5; h = 6.0 }
)
$brushGround = New-Object System.Drawing.SolidBrush($Ground)
foreach ($b in $bars) {
	$w = 3 * $k
	$r = 1.5 * $k
	$path = New-RoundRect ($b.x * $k) ($b.y * $k) $w ($b.h * $k) $r
	$g.FillPath($brushGround, $path)
	$path.Dispose()
}
$chip.Dispose()
$g.Dispose()

function Save-Scaled([System.Drawing.Bitmap]$src, [int]$size, [string]$path) {
	$b = New-Object System.Drawing.Bitmap($size, $size)
	$gg = [System.Drawing.Graphics]::FromImage($b)
	$gg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
	$gg.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
	$gg.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
	$gg.DrawImage($src, 0, 0, $size, $size)
	$gg.Dispose()
	$b.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
	$b.Dispose()
	Write-Output "OK: $path ($size px)"
}

New-Item -ItemType Directory -Force -Path static | Out-Null
Save-Scaled $bmp 512 'static/favicon-512.png'
Save-Scaled $bmp 192 'static/favicon-192.png'
Save-Scaled $bmp 180 'static/apple-touch-icon.png'
Save-Scaled $bmp 32  'static/favicon-32.png'

# --- favicon.ico (32px, PNG-embedded — didukung semua browser modern) ---
$png32 = [System.IO.File]::ReadAllBytes((Join-Path (Get-Location) 'static/favicon-32.png'))
$ms = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter($ms)
$bw.Write([uint16]0)   # reserved
$bw.Write([uint16]1)   # type: icon
$bw.Write([uint16]1)   # jumlah gambar
$bw.Write([byte]32)    # width
$bw.Write([byte]32)    # height
$bw.Write([byte]0)     # palet
$bw.Write([byte]0)     # reserved
$bw.Write([uint16]1)   # color planes
$bw.Write([uint16]32)  # bit depth
$bw.Write([uint32]$png32.Length)
$bw.Write([uint32]22)  # offset data (6 + 16)
$bw.Write($png32)
$bw.Flush()
[System.IO.File]::WriteAllBytes((Join-Path (Get-Location) 'static/favicon.ico'), $ms.ToArray())
$bw.Dispose(); $ms.Dispose()
Write-Output 'OK: static/favicon.ico'

$bmp.Dispose()
