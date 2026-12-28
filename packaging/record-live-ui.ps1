<#
.SYNOPSIS
  Records your live Redemption 2.0 Windows desktop session to MP4 using FFmpeg gdigrab.
.EXAMPLE
  .\packaging\record-live-ui.ps1 -DurationSeconds 20 -OutPath .\redemption-live.mp4
#>
param(
    [int]$DurationSeconds = 20,
    [int]$Fps = 60,
    [string]$OutPath = ".\redemption-live.mp4"
)

$ErrorActionPreference = "Stop"
$ffmpeg = Get-Command ffmpeg -ErrorAction SilentlyContinue
if (-not $ffmpeg) {
    $wingetMatch = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Recurse -Filter "ffmpeg.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($wingetMatch) {
        $ffmpegPath = $wingetMatch.FullName
    } else {
        throw "ffmpeg not found. Install via: winget install --id Gyan.FFmpeg -e"
    }
} else {
    $ffmpegPath = $ffmpeg.Source
}

Write-Host "Recording desktop ($($Fps)fps for $($DurationSeconds)s) -> $OutPath"
& $ffmpegPath -y -f gdigrab -framerate $Fps -t $DurationSeconds -i desktop `
    -c:v libx264 -preset fast -crf 20 -pix_fmt yuv420p -movflags +faststart $OutPath
Write-Host "Saved $OutPath"
