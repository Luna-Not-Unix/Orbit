$ErrorActionPreference = "Stop"
& (Join-Path $PSScriptRoot "bootstrap.ps1")
Push-Location $PSScriptRoot
try {
    & cargo build --release --locked --target aarch64-sel4
    if ($LASTEXITCODE -ne 0) { throw "Orbit seL4 build failed with exit code $LASTEXITCODE." }
} finally {
    Pop-Location
}
