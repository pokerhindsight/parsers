# Security & Compliance Policy

## Supported Versions

| Version | Supported |
|---|---|
| `0.1.x` | Yes |

## Reporting a Vulnerability

Please **do not** open public GitHub issues for security vulnerabilities or unsanitized player data disclosures.

Report privately via:
1. GitHub **Private Vulnerability Reporting** (Security tab -> Report a vulnerability), or
2. Email **security@pokerhindsight.com** with a concise reproduction case and impact summary.

Please include:
- Affected crate, CLI subcommand, or Python binding function and version.
- Minimal reproduction input (**with any real player PII redacted**).
- Expected vs. actual behavior (e.g., archive bomb bypass, panic on untrusted input, excessive memory allocation).

We aim to acknowledge reports within **3 business days** and coordinate fixes and disclosure responsibly.

## Parser Safety Boundaries

Because `pokerhindsight-hh` processes untrusted user-supplied `.txt`, `.hh`, `.log`, and `.zip` hand-history exports, the following hardening invariants apply:

- **Archive Bomb Protection:** `.zip` parsing enforces configurable [`ArchiveLimits`](crates/pokerhindsight-hh/src/archive.rs) (max entry count, max single-entry bytes, max total uncompressed bytes, and path-traversal sanitization).
- **No Unchecked Panics on Malformed Hands:** Parsers must emit source-anchored `ParseDiagnostic` entries rather than panicking or silently dropping subsequent valid hands in the same file.
- **Exact Integer Arithmetic:** Monetary and chip totals use checked/exact `AmountUnits(i64)` rather than floating-point math to avoid precision drift or rounding exploits.
- **Lossy UTF-8 Safety:** Invalid UTF-8 sequences are surfaced via `lossy_utf8` warnings rather than crashing.

## Offline Compliance Policy

`pokerhindsight/parsers` enforces a strict **100% offline post-session ingestion** boundary:

- No live HUD overlays, real-time table scraping, screen capture, memory reading, OS process inspection, or background file tailing/watching.
- No outbound network requests, telemetry, or credential handling.
- Permissive-only dependencies (MIT / Apache-2.0 / BSD-3-Clause / ISC / Zlib / CC0-1.0); zero GPL/AGPL dependencies.

If you discover code, a dependency, or a PR that violates this offline compliance or license boundary, please report it using the same private channels above (or tag it in review).
