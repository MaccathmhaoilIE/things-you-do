#!/usr/bin/env bash
# Build, pack, check and play the .rfm1 (Linux / macOS). Windows: tools/build.ps1.
#
#   FM1VST=/path/to/FM1VST tools/build.sh            # a checkout of github.com/Quixotic7/FM1VST (no submodules needed)
#
# Needs: Rust stable with the rust-src component (rustup component add rust-src), Python 3, a C compiler and CMake
# (for FM1VST's rfm1_run, built once into build/tools). Nothing in the FM1VST checkout is modified.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${FM1VST:?set FM1VST to a checkout of https://github.com/Quixotic7/FM1VST}"
PY=${PYTHON:-python3}
VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
OUT=build/things-you-do-$VER.rfm1
mkdir -p build

# 1. rfm1_run (wasm3 v0.5.0, as RemoteFM1 runs carts), once
if [ ! -x build/tools/rfm1_run ]; then
    cmake -S tools -B build/tools -DFM1VST="$FM1VST" -DCMAKE_BUILD_TYPE=Release >/dev/null
    cmake --build build/tools --config Release >/dev/null
fi
RUN=build/tools/rfm1_run

# 2. the module: std rebuilt for the MVP feature set (.cargo/config.toml has the flags and the fixed memory)
RUSTC_BOOTSTRAP=1 cargo build --release --target wasm32-unknown-unknown -Zbuild-std=std,panic_abort
cp target/wasm32-unknown-unknown/release/model_dee.wasm build/model_dee.wasm

# 3. the manifest from the module's own descriptor, the credits and the licence, then the format's checks
"$RUN" --describe --out build/describe.json build/model_dee.wasm
COMMIT=$(git rev-parse --short HEAD 2>/dev/null || echo uncommitted)
"$PY" "$FM1VST/tools/rfm1_pack.py" --wasm build/model_dee.wasm --describe build/describe.json --out "$OUT" \
    --author "${RFM1_AUTHOR:-James}" --license-file "GPL-3.0 (Things you do, the CA-72's ca72 crate, FM1VST's ABI)=LICENSE" \
    --source-url "${RFM1_SOURCE_URL:-https://github.com/MaccathmhaoilIE/things-you-do}@$COMMIT" \
    --built-by "rustc $(rustc --version | cut -d' ' -f2), wasm32-unknown-unknown, -Zbuild-std, target-cpu=mvp"
"$PY" "$FM1VST/tools/rfm1_check.py" --run "$RUN" "$OUT"

# 4. play it in wasm3 and against the native engine on the same schedule: the audio must be bit-identical
"$RUN" --wav build/wasm.wav "$OUT"
cargo run --release --quiet --example native_run -- --wav build/native.wav
cmp build/native.wav build/wasm.wav && echo "native and .rfm1 audio: bit-identical"
echo "built $OUT"
