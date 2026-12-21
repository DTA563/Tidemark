param(
    [string]$ReleaseExe = "target\release\ra-app.exe",
    [string]$OutDir = "target\msix"
)

$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$manifestSrc = Join-Path $repoRoot "packaging\msix\AppxManifest.xml"
$assetsSrc = Join-Path $repoRoot "packaging\msix\Assets"
$exePath = if ([System.IO.Path]::IsPathRooted($ReleaseExe)) { $ReleaseExe } else { Join-Path $repoRoot $ReleaseExe }
$outRoot = if ([System.IO.Path]::IsPathRooted($OutDir)) { $OutDir } else { Join-Path $repoRoot $OutDir }

if (-not (Test-Path $manifestSrc)) {
    throw "Missing manifest: $manifestSrc"
}
if (-not (Test-Path $exePath)) {
    throw "Missing plain release binary: $exePath. Run 'npm --prefix ui run build' and 'cargo build --release -p ra-app --features custom-protocol' first."
}

$exeBytes = [System.IO.File]::ReadAllBytes($exePath)
$exeText = [System.Text.Encoding]::ASCII.GetString($exeBytes)
if (-not ($exeText -match 'assets/index-[A-Za-z0-9_-]+\.js')) {
    throw "Refusing to package dev-mode binary: $exePath does not contain embedded UI assets (missing 'assets/index-*.js'). Run 'npm --prefix ui run build' and 'cargo build --release -p ra-app --features custom-protocol' so the app does not open http://localhost:1420."
}

$requiredAssets = @(
    "StoreLogo.png",
    "Square44x44Logo.png",
    "Square150x150Logo.png",
    "Wide310x150Logo.png"
)
foreach ($asset in $requiredAssets) {
    $assetPath = Join-Path $assetsSrc $asset
    if (-not (Test-Path $assetPath)) {
        throw "Missing Store asset: $assetPath. Run 'node scripts/render-brand-icons.mjs' first."
    }
}

$makeappx = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "makeappx.exe" -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match "\\x64\\makeappx\.exe$" } |
    Sort-Object {
        $parent = Split-Path (Split-Path $_.FullName -Parent) -Leaf
        try { [version]$parent } catch { [version]"0.0.0.0" }
    } -Descending |
    Select-Object -First 1

if (-not $makeappx) {
    throw "Could not find x64 makeappx.exe under 'C:\Program Files (x86)\Windows Kits\10\bin'. Install Windows 10/11 SDK."
}

[xml]$manifestXml = Get-Content $manifestSrc -Raw
$version = $manifestXml.Package.Identity.Version
if ([string]::IsNullOrWhiteSpace($version)) {
    throw "AppxManifest.xml Package/Identity/@Version is empty."
}

$layoutDir = Join-Path $outRoot "layout"
$layoutAssets = Join-Path $layoutDir "Assets"
if (Test-Path $layoutDir) {
    Remove-Item -Recurse -Force $layoutDir
}
New-Item -ItemType Directory -Force -Path $layoutAssets | Out-Null

Copy-Item $exePath -Destination (Join-Path $layoutDir "ra-app.exe")
Copy-Item $manifestSrc -Destination (Join-Path $layoutDir "AppxManifest.xml")
foreach ($asset in $requiredAssets) {
    Copy-Item (Join-Path $assetsSrc $asset) -Destination (Join-Path $layoutAssets $asset)
}

$outMsix = Join-Path $outRoot "TidemarkMemoryAdvisor_${version}_x64.msix"
if (Test-Path $outMsix) {
    Remove-Item -Force $outMsix
}

& $makeappx.FullName pack /v /o /d $layoutDir /p $outMsix
if ($LASTEXITCODE -ne 0) {
    throw "makeappx pack failed with exit code $LASTEXITCODE"
}

$exeHash = (Get-FileHash -Path $exePath -Algorithm SHA256).Hash
$msixHash = (Get-FileHash -Path $outMsix -Algorithm SHA256).Hash
$exeLen = (Get-Item $exePath).Length
$msixLen = (Get-Item $outMsix).Length

Write-Host ""
Write-Host "MSIX package created: $outMsix ($msixLen bytes)"
Write-Host "MSIX SHA-256: $msixHash"
Write-Host "Release EXE: $exePath ($exeLen bytes, SHA-256: $exeHash)"

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($outMsix)
try {
    Write-Host "Archive entries:"
    foreach ($entry in ($zip.Entries | Sort-Object FullName)) {
        Write-Host ("  {0} ({1} bytes)" -f $entry.FullName, $entry.Length)
    }
} finally {
    $zip.Dispose()
}
