# `pokerhindsight-hh` v0.1 crates.io Release Checklist

Checklist for publishing the open-core MIT crate [`pokerhindsight-hh`](../crates/pokerhindsight-hh) (and optional [`pokerhindsight-hh-cli`](../crates/pokerhindsight-hh-cli)) to `crates.io`.

## 1. Compliance & Clean-Room Audit

- [x] Confirm **zero** live HUD, table scraping, screen capture, memory reading, process hooking, or background file-tailing code exists in the repo.
- [x] Confirm **zero** SaaS, auth, billing, telemetry, or proprietary references are present in `Cargo.toml` or `crates/`.
- [x] Audit transitive dependency licenses (strictly MIT / Apache-2.0 / BSD-3-Clause / ISC / Zlib / CC0-1.0 / Unlicense — zero GPL/AGPL):
  ```bash
  cargo tree -p pokerhindsight-hh -e normal --format "{p} ({l})"
  # Optional if cargo-deny is installed:
  cargo deny check licenses
  ```
- [x] Confirm all committed fixtures under `fixtures/` are sanitized (no real player PII).

## 2. Crate Metadata & Packaging Preflight

- [x] Verify [`crates/pokerhindsight-hh/Cargo.toml`](../crates/pokerhindsight-hh/Cargo.toml) has:
  - `version = "0.1.0"` (via `workspace.package`)
  - `license = "MIT"`
  - `description`, `repository`, `homepage`, `keywords`, `categories`
  - `rust-version = "1.89"`
  - `readme = "../../README.md"` (verified packaged as `README.md` via `cargo package --list`)
  - `[lints] workspace = true` (inherits `unsafe_code = "forbid"`)
- [x] Confirm `LICENSE-MIT` is included in the crate tarball (verified via `cargo package -p pokerhindsight-hh --allow-dirty --list`).
- [x] Confirm [`bindings/python/`](../bindings/python/) remains **outside** root workspace `members`.

## 3. Quality Gates

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc -p pokerhindsight-hh --no-deps
```

Check for broken intra-doc links or missing doc warnings (`RUSTDOCFLAGS="-D warnings" cargo doc -p pokerhindsight-hh --no-deps`).

## 4. Dry-Run Packaging Verification

```bash
cargo publish -p pokerhindsight-hh --dry-run
cargo package -p pokerhindsight-hh --list
```

Inspect the packaged file list to ensure:
- No large accidental artifacts, temp files, or `.env` files are included.
- All `src/` modules and `LICENSE-MIT` are present.

## 5. Tag & Publish

1. Ensure `main` is green on GitHub Actions CI.
2. Create a signed release tag:
   ```bash
   git tag -s v0.1.0 -m "pokerhindsight-hh v0.1.0"
   git push origin v0.1.0
   ```
3. Publish library crate (requires `CRATES_IO_TOKEN` via `cargo login` or CI trusted publisher):
   ```bash
   cargo publish -p pokerhindsight-hh
   ```
4. *(Optional follow-up)* Publish CLI binary crate once `pokerhindsight-hh` is indexed on crates.io (ensure `pokerhindsight-hh = { version = "0.1.0", path = "../pokerhindsight-hh" }` is specified in `crates/pokerhindsight-hh-cli/Cargo.toml` before publishing the CLI):
   ```bash
   cargo publish -p pokerhindsight-hh-cli --dry-run
   ```

## 6. Post-Publish Verification

- [ ] Confirm https://crates.io/crates/pokerhindsight-hh displays MIT license, description, keywords, and repository link.
- [ ] Confirm https://docs.rs/pokerhindsight-hh/0.1.0 builds cleanly without errors.
- [ ] Smoke-test downstream consumer install:
  ```bash
  cargo add pokerhindsight-hh@0.1.0
  ```
- [ ] Create GitHub Release `v0.1.0` with changelog summarizing supported rooms (PokerStars, GGPoker PokerCraft, Winamax, WPN/ACR, CoinPoker), `AmountUnits` exact-integer validation, OHH v1.4 JSON, and PHH TOML codecs.
- [ ] Build and publish matching `bindings/python/` wheels (`pokerhindsight-hh` v0.1.0) via `maturin` if PyPI release is scheduled for the same tag.
