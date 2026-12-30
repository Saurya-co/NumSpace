param([string]$CertThumbprint = $env:NUMSPACE_CERT_THUMBPRINT)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$iscc = Get-Command iscc.exe -ErrorAction SilentlyContinue
if (-not $iscc) {
    Write-Host "Inno Setup (iscc.exe) not found; skipping installer build."
    exit 0
}
& $iscc.Path "$PSScriptRoot\numspace.iss"
$setup = Join-Path $PSScriptRoot "Output\NumSpace-Setup-4.3.0.exe"
if ($CertThumbprint -and (Test-Path $setup)) {
    $signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($signtool) {
        & $signtool.Path sign /sha1 $CertThumbprint /tr http://timestamp.digicert.com /td sha256 /fd sha256 $setup
    }
}
Write-Host "Done."
