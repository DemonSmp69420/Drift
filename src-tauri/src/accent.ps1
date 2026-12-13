$ErrorActionPreference = 'Stop'
$backup = $env:DRIFT_BACKUP
$path = $env:DRIFT_THUMB
$root = [Microsoft.Win32.Registry]::CurrentUser
$keys = @(
    @('Software\Microsoft\Windows\CurrentVersion\Explorer\Accent','AccentColorMenu'),
    @('Software\Microsoft\Windows\CurrentVersion\Explorer\Accent','StartColorMenu'),
    @('Software\Microsoft\Windows\CurrentVersion\Themes\Personalize','ColorPrevalence'),
    @('Software\Microsoft\Windows\DWM','AccentColor')
)
$restore = [string]::IsNullOrEmpty($path)
if (!$restore) {
    Add-Type -AssemblyName System.Drawing
    $pic = [System.Drawing.Bitmap]::new($path)
    try {
        $small = [System.Drawing.Bitmap]::new($pic,32,18)
        $score = -1
        for ($x=0;$x -lt 32;$x++) {
            for ($y=0;$y -lt 18;$y++) {
                $pixel=$small.GetPixel($x,$y)
                $value=$pixel.GetSaturation()-[Math]::Abs($pixel.GetBrightness()-0.45)
                if ($value -gt $score) { $score=$value; $chosen=$pixel }
            }
        }
        $color = [int](-16777216 + $chosen.R + 256*$chosen.G + 65536*$chosen.B)
    } finally { $pic.Dispose(); if ($small) { $small.Dispose() } }
}
if (Test-Path -LiteralPath $backup) {
    $previous = Get-Content -Raw -LiteralPath $backup | ConvertFrom-Json
} elseif (!$restore) {
    $previous = @{}
    foreach ($pair in $keys) {
        $key=$root.OpenSubKey($pair[0])
        if ($key) { $previous[$pair[1]]=$key.GetValue($pair[1]); $key.Dispose() }
    }
    $previous | ConvertTo-Json | Set-Content -Encoding UTF8 -LiteralPath $backup
} else { exit 0 }
foreach ($pair in $keys) {
    $key=$root.CreateSubKey($pair[0])
    $name=$pair[1]
    try {
        if ($restore) {
            if ($null -eq $previous.$name) { $key.DeleteValue($name,$false) }
            else { $key.SetValue($name,[int]$previous.$name,[Microsoft.Win32.RegistryValueKind]::DWord) }
        } else {
            $v=if ($name -eq 'ColorPrevalence') { 1 } else { $color }
            $key.SetValue($name,[int]$v,[Microsoft.Win32.RegistryValueKind]::DWord)
        }
    } finally { $key.Dispose() }
}
if ($restore) { Remove-Item -LiteralPath $backup }
