# Vendored, modified

This is the `ca72` crate from https://github.com/idlefoundry/ca-72 (crates/ca72) at commit
bd7f5ad8082c73f67ca5702effa574dd42316102, GPL-3.0-or-later (LICENSE). Its tests, benches and workspace settings
are left out. Things you do changed only this, for its QUALITY LITE voice (2026-12-08):

- `light.rs`: `Light` keeps its filter's oversampling in a field (`os`); `Light::new` is as before (8x, 79-tap
  resampler halfbands); `Light::with_filter_oversample(rate, os)` and `Light::with_filter(rate, os, taps)` build
  a voice with its filter at 2x or 4x and shorter halfbands. Nothing else in the voice changes.
- `resample.rs`: `Interpolator::sparse_with` and `Decimator::sparse_with`, the sparse resamplers with a chosen
  long halfband.

At the defaults the voice is the original's sample for sample (Things you do's FULL quality checks this).
