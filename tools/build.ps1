# Build, pack, check and play the .rfm1 on Windows (PowerShell 5.1 or 7). Linux / macOS: tools/build.sh.
#
#   $env:FM1VST = "C:\src\FM1VST"; .\tools\build.ps1        # a checkout of github.com/Quixotic7/FM1VST, no submodules
#
# Needs: Rust stable + rust-src (rustup component add rust-src), Python 3, CMake 3.22+, Visual Studio 2022 Build
# Tools (Desktop development with C++), Git. Nothing in the FM1VST checkout is modified.
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
if (-not $env:FM1VST) { throw "set `$env:FM1VST to a checkout of https://github.com/Quixotic7/FM1VST" }
$py = if ($env:PYTHON) { $env:PYTHON } else { "python" }
$ver = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$out = "build\model-dee-$ver.rfm1"
New-Item -ItemType Directory -Force build | Out-Null

function Check($what) { if ($LASTEXITCODE -ne 0) { throw "$what failed ($LASTEXITCODE)" } }

# 1. rfm1_run (wasm3 v0.5.0, as RemoteFM1 runs carts), once
$run = "build\tools\rfm1_run.exe"
if (-not (Test-Path $run)) {
    cmake -S tools -B build\tools "-DFM1VST=$env:FM1VST"; Check "cmake configure"
    cmake --build build\tools --config Release; Check "cmake build"
}

# 2. the module: std rebuilt for the MVP feature set (.cargo/config.toml has the flags and the fixed memory)
$env:RUSTC_BOOTSTRAP = "1"
cargo build --release --target wasm32-unknown-unknown "-Zbuild-std=std,panic_abort"; Check "cargo build"
Remove-Item Env:\RUSTC_BOOTSTRAP
Copy-Item target\wasm32-unknown-unknown\release\model_dee.wasm build\model_dee.wasm -Force

# 3. the manifest from the module's own descriptor, the credits and the licence, then the format's checks
& $run --describe --out build\describe.json build\model_dee.wasm; Check "rfm1_run --describe"
$commit = (git rev-parse --short HEAD 2>$null); if (-not $commit) { $commit = "uncommitted" }
$author = if ($env:RFM1_AUTHOR) { $env:RFM1_AUTHOR } else { "James" }
$src = if ($env:RFM1_SOURCE_URL) { $env:RFM1_SOURCE_URL } else { "https://github.com/MaccathmhaoilIE/things-you-do" }
$rustc = (rustc --version).Split(" ")[1]
& $py "$env:FM1VST\tools\rfm1_pack.py" --wasm build\model_dee.wasm --describe build\describe.json --out $out `
    --author $author --license-file "GPL-3.0 (Things you do, the CA-72's ca72 crate, FM1VST's ABI)=LICENSE" `
    --source-url "$src@$commit" --built-by "rustc $rustc, wasm32-unknown-unknown, -Zbuild-std, target-cpu=mvp"
Check "rfm1_pack"
& $py "$env:FM1VST\tools\rfm1_check.py" --run $run $out; Check "rfm1_check"

# 4. play it in wasm3 and against the native engine on the same schedule: the audio must be bit-identical
& $run --wav build\wasm.wav $out; Check "rfm1_run"
cargo run --release --quiet --example native_run -- --wav build\native.wav; Check "native_run"
$a = Get-FileHash build\native.wav; $b = Get-FileHash build\wasm.wav
if ($a.Hash -eq $b.Hash) { "native and .rfm1 audio: bit-identical" } else { throw "native and .rfm1 audio differ" }
"built $out"
