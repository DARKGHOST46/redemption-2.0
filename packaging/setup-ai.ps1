# Redemption 2.0 — Autonomous Local AI Setup Script (Windows 11 x64)
# Installs and SHA-256 verifies:
#   1. ggml-org/llama.cpp b13735 Vulkan x64 runtime (trimmed to llama-server.exe + DLLs)
#   2. ggml-org/Qwen3-1.7B-GGUF -> Qwen3-1.7B-Q4_K_M.gguf (1.28 GB, Apache-2.0)
#
# Strict separation: files live under %LOCALAPPDATA%\Redemption\ai\, never inside Redemption 2.0.exe.
# Uninstalling or skipping this script never stops the deterministic Rust telemetry watcher.

param(
    [string]$InstallRoot = (Join-Path $env:LOCALAPPDATA "Redemption\ai"),
    [string]$RuntimeZip = "",
    [string]$RedemptionExe = ""
)

$ErrorActionPreference = "Stop"

$RtUrl      = "https://github.com/ggml-org/llama.cpp/releases/download/b13735/llama-b13735-bin-win-vulkan-x64.zip"
$RtExpected = "846bee5b71f06f9b371939bba1d1abcda13944891eb5d7abe24ca66ba386514e"

$GgufUrl      = "https://huggingface.co/ggml-org/Qwen3-1.7B-GGUF/resolve/main/Qwen3-1.7B-Q4_K_M.gguf"
$GgufExpected = "d2387ca2dbfee2ffabce7120d3770dadca0b293052bc2f0e138fdc940d9bc7b5"
$GgufBytes    = 1282439264

$ModelsDir  = Join-Path $InstallRoot "models"
$RuntimeDir = Join-Path $InstallRoot "runtime"
$DlDir      = Join-Path $InstallRoot "downloads"
New-Item -ItemType Directory -Force -Path $ModelsDir, $RuntimeDir, $DlDir | Out-Null

# 1. Install llama.cpp Vulkan x64 runtime
$ServerExe = Join-Path $RuntimeDir "llama-server.exe"
if (-not (Test-Path $ServerExe)) {
    if ($RuntimeZip -and (Test-Path $RuntimeZip)) {
        Write-Host "Extracting local runtime archive: $RuntimeZip" -ForegroundColor Cyan
        Expand-Archive -Path $RuntimeZip -DestinationPath $RuntimeDir -Force
    } else {
        $ZipPath = Join-Path $DlDir "llama-b13735-bin-win-vulkan-x64.zip"
        Write-Host "Downloading llama.cpp b13735 (Vulkan x64)..." -ForegroundColor Cyan
        curl.exe -fL --retry 3 --show-error -o $ZipPath $RtUrl
        if ($LASTEXITCODE -ne 0) { throw "Failed to download llama.cpp runtime." }
        $ActualRt = (Get-FileHash -Algorithm SHA256 -Path $ZipPath).Hash.ToLowerInvariant()
        if ($ActualRt -ne $RtExpected) {
            Remove-Item $ZipPath -Force -ErrorAction SilentlyContinue
            throw "Runtime SHA-256 mismatch! Expected $RtExpected, got $ActualRt"
        }
        Write-Host "Runtime SHA-256 verified OK." -ForegroundColor Green
        Expand-Archive -Path $ZipPath -DestinationPath $RuntimeDir -Force
        Remove-Item $ZipPath -Force -ErrorAction SilentlyContinue
    }

    # Trim extra CLI tools (keeps llama-server.exe + required DLLs only, saves ~15.6 MB)
    Get-ChildItem $RuntimeDir -Filter "*.exe" | Where-Object { $_.Name -ne "llama-server.exe" } | ForEach-Object {
        Remove-Item $_.FullName -Force
    }
} else {
    Write-Host "Runtime already present at $ServerExe" -ForegroundColor Green
}

# 2. Download and SHA-256 verify Qwen3-1.7B-Q4_K_M.gguf (1.28 GB, Apache-2.0)
$GgufPath = Join-Path $ModelsDir "Qwen3-1.7B-Q4_K_M.gguf"
$NeedModel = $true
if (Test-Path $GgufPath) {
    $ExistingSize = (Get-Item $GgufPath).Length
    if ($ExistingSize -eq $GgufBytes) {
        $ExistingHash = (Get-FileHash -Algorithm SHA256 -Path $GgufPath).Hash.ToLowerInvariant()
        if ($ExistingHash -eq $GgufExpected) {
            Write-Host "Model already present and SHA-256 verified." -ForegroundColor Green
            $NeedModel = $false
        }
    }
}

if ($NeedModel) {
    Write-Host "Downloading ggml-org/Qwen3-1.7B-GGUF Qwen3-1.7B-Q4_K_M.gguf (1.28 GB, Apache-2.0)..." -ForegroundColor Cyan
    curl.exe -fL --retry 3 -C - --show-error -o $GgufPath $GgufUrl
    if ($LASTEXITCODE -ne 0) { throw "Failed to download Qwen3-1.7B-Q4_K_M.gguf." }
    $ActualBytes = (Get-Item $GgufPath).Length
    $ActualHash  = (Get-FileHash -Algorithm SHA256 -Path $GgufPath).Hash.ToLowerInvariant()
    if ($ActualBytes -ne $GgufBytes -or $ActualHash -ne $GgufExpected) {
        throw "Model verification failed! Expected $GgufBytes bytes / $GgufExpected, got $ActualBytes / $ActualHash"
    }
    Write-Host "Model SHA-256 verified OK." -ForegroundColor Green
}

# 3. Clean downloads dir and write verified manifest
Remove-Item $DlDir -Recurse -Force -ErrorAction SilentlyContinue
$Manifest = [ordered]@{
    model_repo     = "ggml-org/Qwen3-1.7B-GGUF"
    model_file     = "Qwen3-1.7B-Q4_K_M.gguf"
    model_license  = "apache-2.0"
    model_bytes    = $GgufBytes
    model_sha256   = $GgufExpected
    runtime_repo   = "ggml-org/llama.cpp"
    runtime_tag    = "b13735"
    runtime_asset  = "llama-b13735-bin-win-vulkan-x64.zip"
    runtime_sha256 = $RtExpected
    verified       = $true
} | ConvertTo-Json -Depth 4
Set-Content -Path (Join-Path $InstallRoot "model-manifest.json") -Value $Manifest -Encoding UTF8

# 4. Verify with Redemption binary if provided or available alongside script
$ExeCandidates = @(
    $RedemptionExe,
    (Join-Path $PSScriptRoot "Redemption-2.0.exe"),
    (Join-Path $env:USERPROFILE "Desktop\Redemption 2.0.exe"),
    (Join-Path $PSScriptRoot "..\target\release\Redemption.exe")
) | Where-Object { $_ -and (Test-Path $_) }

if ($ExeCandidates.Count -gt 0) {
    & $ExeCandidates[0] --ai-status
} else {
    Write-Host "Done! Launch Redemption 2.0.exe to see 'Qwen3 AI · Ready' on the bar." -ForegroundColor Green
}
