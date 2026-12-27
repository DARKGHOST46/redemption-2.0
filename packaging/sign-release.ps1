<#
.SYNOPSIS
    Builds and Authenticode-signs Redemption 2.0 (portable Redemption.exe and optional Redemption-2.0-Setup.exe).
.DESCRIPTION
    Run with your OV/EV code-signing certificate thumbprint or Azure Trusted Signing setup.
    No unsigned release binary should ever be distributed publicly.
#>
param(
    [Parameter(Mandatory = $false)]
    [string]$CertThumbprint = "",
    [Parameter(Mandatory = $false)]
    [string]$TimestampUrl = "http://timestamp.digicert.com"
)

$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)

Write-Host "Building release binary Redemption.exe..."
cargo build --release -p velvet-shell-host --bin Redemption
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$exe = "target\release\Redemption.exe"
if (-not (Test-Path $exe)) { throw "Missing $exe" }

if ($CertThumbprint) {
    Write-Host "Signing $exe with Authenticode certificate $CertThumbprint..."
    & signtool.exe sign /sha1 $CertThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $exe
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    & signtool.exe verify /pa /v $exe
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} else {
    Write-Warning "No -CertThumbprint provided; binary left UNSIGNED (local testing only)."
}
Write-Host "SHA-256: $((Get-FileHash $exe -Algorithm SHA256).Hash)"
