//! Standalone PyO3 Python bindings for `pokerhindsight-hh`.
//!
//! 100% offline post-session parsing, chip-conservation validation, and OHH v1.4 / PHH TOML
//! conversion. No live HUD, scraping, memory reading, or file-watching functionality exists.

use pokerhindsight_hh::{ohh, phh, Hand};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

/// Auto-detects the poker room and parses a UTF-8 hand-history string.
///
/// Returns a JSON-encoded `ParseReport` containing `hands`, `tournament_summaries`,
/// `diagnostics`, and validation summary counts.
#[pyfunction]
fn parse_str(input: &str) -> PyResult<String> {
    let report = pokerhindsight_hh::parse_str(input);
    serde_json::to_string(&report)
        .map_err(|e| PyValueError::new_err(format!("failed to serialize ParseReport: {e}")))
}

/// Streams a `.zip` archive from raw bytes in memory and parses all contained hand files.
///
/// Returns a JSON-encoded `ParseReport`.
#[pyfunction]
fn parse_zip_bytes(data: &[u8]) -> PyResult<String> {
    let report = pokerhindsight_hh::parse_zip_bytes(data)
        .map_err(|e| PyValueError::new_err(format!("failed to parse zip archive: {e}")))?;
    serde_json::to_string(&report)
        .map_err(|e| PyValueError::new_err(format!("failed to serialize ParseReport: {e}")))
}

/// Converts a canonical `pokerhindsight-hh` hand JSON string into Open Hand History (OHH v1.4) JSON.
#[pyfunction]
fn to_ohh_json(hand_json: &str) -> PyResult<String> {
    let hand: Hand = serde_json::from_str(hand_json)
        .map_err(|e| PyValueError::new_err(format!("invalid canonical Hand JSON: {e}")))?;
    ohh::to_ohh_json(&hand)
        .map_err(|e| PyValueError::new_err(format!("failed to encode OHH v1.4 JSON: {e}")))
}

/// Converts a canonical `pokerhindsight-hh` hand JSON string into UofT Poker Hand History (PHH) TOML.
#[pyfunction]
fn to_phh_toml(hand_json: &str) -> PyResult<String> {
    let hand: Hand = serde_json::from_str(hand_json)
        .map_err(|e| PyValueError::new_err(format!("invalid canonical Hand JSON: {e}")))?;
    phh::to_phh_toml(&hand)
        .map_err(|e| PyValueError::new_err(format!("failed to encode PHH TOML: {e}")))
}

/// Offline, exact-integer poker hand history parser bindings backed by `pokerhindsight-hh`.
#[pymodule(name = "pokerhindsight_hh")]
fn pokerhindsight_hh_py(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(parse_str, m)?)?;
    m.add_function(wrap_pyfunction!(parse_zip_bytes, m)?)?;
    m.add_function(wrap_pyfunction!(to_ohh_json, m)?)?;
    m.add_function(wrap_pyfunction!(to_phh_toml, m)?)?;
    Ok(())
}
