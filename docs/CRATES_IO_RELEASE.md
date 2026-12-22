# `rivermark-hh` v0.1 crates.io Release Checklist

Checklist for publishing the open-core MIT crate [`rivermark-hh`](../crates/rivermark-hh) (and optional [`rivermark-hh-cli`](../crates/rivermark-hh-cli)) to `crates.io`.

## 1. Compliance & Clean-Room Audit

- [ ] Confirm **zero** live HUD, table scraping, screen capture, memory reading, process hooking, or background file-tailing code exists in the repo.
- [ ] Confirm **zero** SaaS, auth, billing, telemetry, or proprietary references are present in `Cargo.toml` or `crates/`.
- [ ] Audit transitive dependency licenses (strictly MIT / Apache-2.0 / BSD-3-Clause / ISC / Zlib / CC0-1.0 — zero GPL/AGPL):
  ```bash
  cargo tree -p rivermark-hh -e normal --format "{p} ({l})"
  # Optional if cargo-deny is installed:
  cargo deny check licenses
  ```
- [ ] Confirm all committed fixtures under `fixtures/` are sanitized (no real player PII).

## 2. Crate Metadata & Packaging Preflight

- [ ] Verify [`crates/rivermark-hh/Cargo.toml`](../crates/rivermark-hh/Cargo.toml) has:
  - `version = "0.1.0"` (via `workspace.package`)
  - `license = "MIT"`
  - `description`, `repository`, `homepage`, `keywords`, `categories`
  - `rust-version = "1.89"`
  - `readme` (copy or reference `../../README.md` if desired before packaging; note crates.io verifies relative paths exist inside the packaged tarball)
- [ ] Confirm `LICENSE-MIT` is included in the crate tarball (check output of `--list`).
- [ ] Confirm [`bindings/python/`](../bindings/python/) remains **outside** root workspace `members`.

## 3. Quality Gates

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc -p rivermark-hh --no-deps
```

Check for broken intra-doc links or missing doc warnings (`RUSTDOCFLAGS="-D warnings" cargo doc -p rivermark-hh --no-deps`).

## 4. Dry-Run Packaging Verification

```bash
cargo publish -p rivermark-hh --dry-run
cargo package -p rivermark-hh --list
```

Inspect the packaged file list to ensure:
- No large accidental artifacts, temp files, or `.env` files are included.
- All `src/` modules and `LICENSE-MIT` are present.

## 5. Tag & Publish

1. Ensure `main` is green on GitHub Actions CI.
2. Create a signed release tag:
   ```bash
   git tag -s v0.1.0 -m "rivermark-hh v0.1.0"
   git push origin v0.1.0
   ```
3. Publish library crate (requires `CRATES_IO_TOKEN` via `cargo login` or CI trusted publisher):
   ```bash
   cargo publish -p rivermark-hh
   ```
4. *(Optional follow-up)* Publish CLI binary crate once `rivermark-hh` is indexed on crates.io (ensure `rivermark-hh = { version = "0.1.0", path = "../rivermark-hh" }` is specified in `crates/rivermark-hh-cli/Cargo.toml` before publishing the CLI):
   ```bash
   cargo publish -p rivermark-hh-cli --dry-run
   ```

## 6. Post-Publish Verification

- [ ] Confirm https://crates.io/crates/rivermark-hh displays MIT license, description, keywords, and repository link.
- [ ] Confirm https://docs.rs/rivermark-hh/0.1.0 builds cleanly without errors.
- [ ] Smoke-test downstream consumer install:
  ```bash
  cargo add rivermark-hh@0.1.0
  ```
- [ ] Create GitHub Release `v0.1.0` with changelog summarizing supported rooms (PokerStars, GGPoker PokerCraft, Winamax, WPN/ACR, CoinPoker), `AmountUnits` exact-integer validation, OHH v1.4 JSON, and PHH TOML codecs.
- [ ] Build and publish matching `bindings/python/` wheels (`rivermark-hh` v0.1.0) via `maturin` if PyPI release is scheduled for the same tag.
