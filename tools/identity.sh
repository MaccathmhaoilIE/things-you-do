#!/usr/bin/env bash
# The sound unchanged by an optimisation: renders the bank (mono phrase; chords FULL and LITE) and compares with
# the reference renders in ../compare/v8_* bit for bit.
set -e
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/home/claude/work/md-target}
cargo build --release --example compare 2>&1 | grep -E "^error" -A5 || true
B=$CARGO_TARGET_DIR/release/examples/compare
rm -rf /tmp/o_mono /tmp/o_ch /tmp/o_chl
$B ../compare/phrase.json /tmp/o_mono && $B ../compare/chords.json /tmp/o_ch && MD_LITE=1 $B ../compare/chords.json /tmp/o_chl
for d in "v8_mono o_mono" "v8_chords o_ch" "v8_chords_lite o_chl"; do set -- $d
  diff -rq ../compare/$1 /tmp/$2 >/dev/null && echo "$1 identical" || echo "$1 DIFFERS"; done
