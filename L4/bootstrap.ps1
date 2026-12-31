$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$dependencyPath = Join-Path (Split-Path $repoRoot -Parent) "rust-sel4"
$revision = "f631577eb7def6fe6fb57fcaf7b8fd61bf144fcc"

if (Test-Path $dependencyPath) {
    $head = (& git -C $dependencyPath rev-parse HEAD 2>$null)
    if ($LASTEXITCODE -ne 0 -or $head.Trim() -ne $revision) {
        throw "'$dependencyPath' already exists and is not the pinned rust-sel4 revision. Move it aside before bootstrapping."
    }
    Write-Host "rust-sel4 is already at $revision"
    exit 0
}

& git clone --filter=blob:none https://github.com/seL4/rust-sel4.git $dependencyPath
if ($LASTEXITCODE -ne 0) { throw "Could not clone seL4/rust-sel4." }
& git -C $dependencyPath checkout --detach $revision
if ($LASTEXITCODE -ne 0) { throw "Could not check out pinned rust-sel4 revision $revision." }
