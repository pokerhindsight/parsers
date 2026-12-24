# `pokerhindsight-hh` Python Bindings (`pokerhindsight-hh-py`)

MIT-licensed **PyO3 / maturin** bindings for the offline, exact-integer [`pokerhindsight-hh`](../../crates/pokerhindsight-hh) Rust crate.

> **Offline-Only Guarantee:** Strictly post-session ingestion of explicit strings and `.zip` byte buffers. Zero live HUD, scraping, memory reading, or file watching.

> **Workspace Note:** This directory defines its own standalone `[workspace]` in [`Cargo.toml`](Cargo.toml) and is intentionally **excluded** from the root `parsers/Cargo.toml` so `cargo test --workspace` requires no Python development headers.

## Local Development Build

```bash
cd bindings/python
pip install maturin
maturin develop --release
```

To build distributable wheels (abi3 Python 3.9+):

```bash
maturin build --release --out dist/
```

## API Usage

All functions return or accept UTF-8 JSON/TOML strings so exact 64-bit integer `AmountUnits` and validation diagnostics cross the FFI boundary losslessly without Python wrapper drift.

```python
import json
from pathlib import Path
import pokerhindsight_hh

# 1. Parse raw UTF-8 hand history text
raw = Path("../../fixtures/pokerstars/mtt_pko_bba_sidepot.txt").read_text(encoding="utf-8")
report = json.loads(pokerhindsight_hh.parse_str(raw))
print(f"valid={report['hands_valid']} warnings={report['hands_with_warnings']}")

# 2. Parse a GGPoker PokerCraft .zip bundle from bytes
zip_bytes = Path("../../fixtures/ggpoker/pokercraft_export_bundle.zip").read_bytes()
zip_report = json.loads(pokerhindsight_hh.parse_zip_bytes(zip_bytes))

# 3. Convert a canonical hand to OHH v1.4 JSON or UofT PHH TOML
hand_json = json.dumps(report["hands"][0])
ohh_str = pokerhindsight_hh.to_ohh_json(hand_json)
phh_str = pokerhindsight_hh.to_phh_toml(hand_json)
```

## License

Licensed under the [MIT License](../../LICENSE-MIT).
