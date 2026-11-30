//! Shared support for the browser crate's tests: comparing computed numbers (#320).
//!
//! Each test that uses it says `mod common;`.

// Each test crate uses a different part of this module.
#![allow(dead_code)]

use serde_json::Value;

/// How near a computed number must be to the number a test expects (#320): within
/// `1e-9` absolute (mm, degrees or whatever the number measures) or `1e-9` relative to the
/// larger magnitude, whichever is wider. Computed values differ in their last digits between
/// platforms (CI Linux planned `4.8999999999999995` where macOS planned `4.9`), so a test never
/// compares a computed number exactly or as text; ids, names, kinds and counts still compare
/// exactly. The root crate's `tests/common` states the same tolerance.
pub const NEAR: f64 = 1e-9;

/// Whether two computed numbers are equal within `NEAR`.
pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= (NEAR * a.abs().max(b.abs())).max(NEAR)
}

/// Every difference between `actual` and `expected`, by path: objects by key, arrays by
/// index, numbers within `NEAR` (integers exactly), everything else exactly.
pub fn differences(actual: &Value, expected: &Value) -> Vec<String> {
    let mut out = Vec::new();
    walk("", actual, expected, &mut out);
    out
}

/// Asserts `actual` matches `expected` structurally: numbers within `NEAR`, everything else
/// exactly. A failure lists each difference by its path (e.g. `record.height`).
#[track_caller]
pub fn assert_near(actual: &Value, expected: &Value) {
    let found = differences(actual, expected);
    assert!(
        found.is_empty(),
        "not equal within {NEAR}:\n  {}\n  expected: {expected}\n  actual: {actual}",
        found.join("\n  ")
    );
}

fn walk(path: &str, actual: &Value, expected: &Value, out: &mut Vec<String>) {
    let at = |key: &str| {
        if path.is_empty() {
            key.to_owned()
        } else {
            format!("{path}.{key}")
        }
    };
    let here = if path.is_empty() { "(the value)" } else { path };
    match (actual, expected) {
        (Value::Object(a), Value::Object(e)) => {
            for (key, ev) in e {
                match a.get(key) {
                    Some(av) => walk(&at(key), av, ev, out),
                    None => out.push(format!("{}: missing, expected {ev}", at(key))),
                }
            }
            for key in a.keys().filter(|k| !e.contains_key(*k)) {
                out.push(format!("{}: not expected, actual {}", at(key), a[key]));
            }
        }
        (Value::Array(a), Value::Array(e)) if a.len() == e.len() => {
            for (i, (av, ev)) in a.iter().zip(e).enumerate() {
                walk(&format!("{path}[{i}]"), av, ev, out);
            }
        }
        (Value::Number(a), Value::Number(e)) => {
            let equal = match (a.as_i64(), e.as_i64(), a.as_u64(), e.as_u64()) {
                (Some(x), Some(y), _, _) => x == y,
                (_, _, Some(x), Some(y)) => x == y,
                _ => near(
                    a.as_f64().unwrap_or(f64::NAN),
                    e.as_f64().unwrap_or(f64::NAN),
                ),
            };
            if !equal {
                out.push(format!("{here}: expected {e} actual {a}"));
            }
        }
        _ if actual == expected => {}
        _ => out.push(format!("{here}: expected {expected} actual {actual}")),
    }
}
