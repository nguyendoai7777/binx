# Build bản release của binx — một exe duy nhất (multi-call CLI + TUI), ra
# <gốc>/release/binx/binx_<version>_win_x64.exe + .sha256. Gốc workspace gọi sang đây (`pwsh ./build.ps1 -Project binx`);
# chạy thẳng cũng được:
#   pwsh binx/build.ps1 [-f]     # -Force: biên dịch lại mã của ta, giữ thư viện đã build
# Chỉ x64. macOS / Linux: chuyển sang build.sh.
param([Alias('f')] [switch] $Force)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$repo = $PSScriptRoot
$root = $repo
while (-not (Test-Path (Join-Path $root 'tools/script-lib.ps1'))) {
    $root = Split-Path $root
    if (-not $root) { throw "Không thấy gốc workspace xdesktop (tools/script-lib.ps1) phía trên $repo" }
}
if (-not $IsWindows) {
    bash (Join-Path $repo 'build.sh') @(if ($Force) { '--force' })
    exit $LASTEXITCODE
}
if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw "binx chỉ build win x64 trên Windows (máy này: $env:PROCESSOR_ARCHITECTURE)." }

# Master build ở binx/target; worktree <repo>-w<N> ở binx/target/w<N> (D-18).
if (-not $env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR = Join-Path $root 'binx/target'
    if ((Resolve-Path $repo).Path -ne (Resolve-Path (Join-Path $root 'binx')).Path) {
        $env:CARGO_TARGET_DIR = Join-Path $env:CARGO_TARGET_DIR ((Split-Path $repo -Leaf) -replace '^binx-', '')
    }
}
$manifest = Join-Path $repo 'Cargo.toml'
if ($Force) {
    cargo clean --release --manifest-path $manifest -p binx
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
node (Join-Path $root 'tools/cargo-prune.mjs') build --release --locked --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$meta = cargo metadata --format-version 1 --no-deps --manifest-path $manifest | ConvertFrom-Json
$bin = Join-Path $meta.target_directory 'release/binx.exe'
if (-not (Test-Path -LiteralPath $bin)) { throw "Thiếu $bin sau khi build." }
$version = $meta.packages[0].version
$out = Join-Path $root 'release/binx'
$file = Join-Path $out "binx_${version}_win_x64.exe"
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item -Force -LiteralPath $bin -Destination $file
$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()
Set-Content -Encoding ascii -LiteralPath "$file.sha256" -Value "$sha  $(Split-Path -Leaf $file)"
Write-Host (Get-Content -LiteralPath "$file.sha256")
Write-Host ("`nXong: {0} ({1:N0} KB)" -f $file, ((Get-Item -LiteralPath $file).Length / 1KB))
exit 0
