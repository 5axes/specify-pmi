//! How closely an answered hole group is located (`hole.location`): the ± choices and the
//! reading of an answer. The locations themselves are the planner's: an answer is a location
//! contract (`crate::dimensioning`), basic for a position, ± from the selected datum planes
//! otherwise.
//!
//! Python's `mark_basic` is not ported: it edits the written file because OpenCascade cannot
//! mark a dimension basic, and haecceity writes a basic dimension as such.

use serde_json::Value;

use crate::pyfmt;
use crate::rules::{Error, Result, str_of};

/// The ± a hole group may be located to; general leaves it to the general tolerance.
pub const TOLERANCES: [&str; 5] = ["general", "±0.2", "±0.1", "±0.05", "±0.02"];

/// A location answer as its ±: `±0.1` (or `0.1`, `+-0.1`) is 0.1; `general` (or nothing) is
/// None. Text that is neither is refused with Python's `float()` message.
pub fn parse(value: &Value) -> Result<Option<f64>> {
    let text = str_of(value);
    let text = pyfmt::strip(&text).to_lowercase().replace("+-", "±");
    let text = pyfmt::strip(text.trim_start_matches('±'));
    if text.is_empty() || text == "general" {
        return Ok(None);
    }
    pyfmt::parse_float(text).map(Some).ok_or_else(|| {
        Error::Invalid(format!(
            "could not convert string to float: {}",
            pyfmt::repr_str(text)
        ))
    })
}
