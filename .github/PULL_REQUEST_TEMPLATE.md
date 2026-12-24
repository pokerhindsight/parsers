## Summary

<!-- Briefly describe what this PR changes and which issue it closes (if any). -->

Closes #

## Change Type

- [ ] New poker room parser (`HandParser`)
- [ ] Parser bug fix / edge case
- [ ] `HandValidator` / `AmountUnits` accounting update
- [ ] OHH v1.4 JSON or PHH TOML codec change
- [ ] CLI (`pokerhindsight-hh-cli`) or Python bindings (`bindings/python/`)
- [ ] Documentation / fixtures / CI

## Non-Negotiable Compliance & Quality Checklist

### Offline & Clean-Room Compliance
- [ ] **100% offline post-session only:** Zero live HUD, table scraping, screen capture, memory reading, process hooking, or background file-tailing/watching code.
- [ ] **Permissive licenses only:** No GPL/AGPL code, copyleft fixtures, or unnecessary dependencies added (strictly MIT / Apache-2.0 / BSD-3-Clause / ISC / Zlib / CC0-1.0).
- [ ] **Zero SaaS/proprietary coupling:** No auth, billing, telemetry, or network calls added to `pokerhindsight-hh` or `pokerhindsight-hh-cli`.
- [ ] **Sanitized fixtures:** All new/updated files under `fixtures/` use synthetic handles with zero real player PII or account IDs.

### Exact-Integer Accounting & Validation
- [ ] All monetary/chip calculations use `AmountUnits(i64)` (no `f32`/`f64` for stacks, blinds, bets, pots, rake, jackpot, cashout fees, bounties, or conservation checks).
- [ ] Clean fixtures finalize as `ValidationStatus::Valid` via `HandValidator::validate_and_finalize`; degraded/malformed fixtures emit source-anchored `ParseDiagnostic` entries (1-based `line`/`column`) without dropping subsequent hands.
- [ ] OHH v1.4 JSON and PHH TOML round-trip tests pass for any new or modified fixtures.

### Local Verification
- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc -p pokerhindsight-hh --no-deps`
- [ ] `cargo package -p pokerhindsight-hh --allow-dirty --list` (if crate files/metadata changed)

## Testing Notes

<!-- Paste relevant CLI output or new test names below. -->
