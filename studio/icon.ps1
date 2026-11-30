param([Parameter(Mandatory)][string]$Logo, [Parameter(Mandatory)][string]$Destination)

# Draws the white HOLO mark on a dark rounded tile, so the icon reads on light and dark taskbars and menus.
Add-Type -AssemblyName System.Drawing
$source = [Drawing.Bitmap]::FromFile($Logo)
try {
    $left = $source.Width; $top = $source.Height; $right = -1; $bottom = -1
    $data = $source.LockBits([Drawing.Rectangle]::new(0, 0, $source.Width, $source.Height),
        [Drawing.Imaging.ImageLockMode]::ReadOnly, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    try {
        $bytes = New-Object byte[] ($data.Stride * $source.Height)
        [Runtime.InteropServices.Marshal]::Copy($data.Scan0, $bytes, 0, $bytes.Length)
    } finally { $source.UnlockBits($data) }
    for ($y = 0; $y -lt $source.Height; $y++) {
        $row = $y * $data.Stride
        for ($x = 0; $x -lt $source.Width; $x++) {
            if ($bytes[$row + $x * 4 + 3] -gt 16) {
                if ($x -lt $left) { $left = $x }
                if ($x -gt $right) { $right = $x }
                if ($y -lt $top) { $top = $y }
                if ($y -gt $bottom) { $bottom = $y }
            }
        }
    }
    if ($right -lt $left) { throw 'The logo has no visible pixels.' }
    $mark = [Drawing.Rectangle]::new($left, $top, $right - $left + 1, $bottom - $top + 1)

    $sizes = @(16, 20, 24, 32, 40, 48, 64, 256)
    $frames = [System.Collections.Generic.List[byte[]]]::new()
    foreach ($size in $sizes) {
        $bitmap = [Drawing.Bitmap]::new($size, $size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        $memory = [IO.MemoryStream]::new()
        try {
            $graphics.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
            $graphics.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $graphics.PixelOffsetMode = [Drawing.Drawing2D.PixelOffsetMode]::HighQuality
            $radius = [Math]::Max(3.0, $size * 0.22)
            $tile = [Drawing.Drawing2D.GraphicsPath]::new()
            $edge = $size - 1
            $tile.AddArc(0, 0, 2 * $radius, 2 * $radius, 180, 90)
            $tile.AddArc($edge - 2 * $radius, 0, 2 * $radius, 2 * $radius, 270, 90)
            $tile.AddArc($edge - 2 * $radius, $edge - 2 * $radius, 2 * $radius, 2 * $radius, 0, 90)
            $tile.AddArc(0, $edge - 2 * $radius, 2 * $radius, 2 * $radius, 90, 90)
            $tile.CloseFigure()
            $fill = [Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.PointF]::new(0, 0), [Drawing.PointF]::new(0, $size),
                [Drawing.Color]::FromArgb(255, 38, 44, 51), [Drawing.Color]::FromArgb(255, 16, 18, 21))
            try { $graphics.FillPath($fill, $tile) } finally { $fill.Dispose(); $tile.Dispose() }
            $share = if ($size -le 24) { 0.84 } elseif ($size -le 48) { 0.78 } else { 0.72 }
            $scale = [Math]::Min($size * $share / $mark.Width, $size * $share / $mark.Height)
            $width = $mark.Width * $scale
            $height = $mark.Height * $scale
            $target = [Drawing.RectangleF]::new(($size - $width) / 2, ($size - $height) / 2, $width, $height)
            $graphics.DrawImage($source, $target, [Drawing.RectangleF]::new($mark.X, $mark.Y, $mark.Width, $mark.Height),
                [Drawing.GraphicsUnit]::Pixel)
            $bitmap.Save($memory, [Drawing.Imaging.ImageFormat]::Png)
            $frames.Add($memory.ToArray())
        } finally {
            $memory.Dispose()
            $graphics.Dispose()
            $bitmap.Dispose()
        }
    }
} finally { $source.Dispose() }

$writer = [IO.BinaryWriter]::new([IO.File]::Create($Destination))
try {
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]$sizes.Length)
    $offset = 6 + 16 * $sizes.Length
    for ($i = 0; $i -lt $sizes.Length; $i++) {
        $edge = [byte]($sizes[$i] % 256)
        $writer.Write($edge)
        $writer.Write($edge)
        $writer.Write([uint16]0)
        $writer.Write([uint16]1)
        $writer.Write([uint16]32)
        $writer.Write([uint32]$frames[$i].Length)
        $writer.Write([uint32]$offset)
        $offset += $frames[$i].Length
    }
    foreach ($frame in $frames) { $writer.Write($frame) }
} finally { $writer.Dispose() }
