//! Structured events for the four synchronous settings CLI entries.
use super::{BTreeMap, Bytes, settings_store_text};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::ffi::c_void;

thread_local! {
    static EVENTS: RefCell<Option<Vec<Value>>> = const { RefCell::new(None) };
}

#[unsafe(no_mangle)]
extern "C" fn settings_begin_report() {
    EVENTS.with_borrow_mut(|events| *events = Some(Vec::new()));
}

pub(super) fn text(value: &str) -> Value {
    json!({"kind": "string", "value": value})
}

pub(super) fn number(value: u32) -> Value {
    json!({"kind": "u32", "value": value})
}

pub(super) fn map(entries: &BTreeMap<String, String>) -> Value {
    let fields: Vec<_> = entries
        .iter()
        .flat_map(|(k, v)| [text(k), text(v)])
        .collect();
    json!({"kind": "construct", "value": {"name": "map", "ty": "map<String,String>", "fields": fields}})
}

/// Build the fields and arguments while the operation's inputs and result are
/// live. Plain output doesn't allocate a report or invoke this closure.
pub(super) fn primitive(
    operation: &str,
    effects: &[&str],
    outcome: &str,
    values: impl FnOnce() -> (Vec<Value>, Vec<Value>),
) {
    EVENTS.with_borrow_mut(|events| {
        if let Some(events) = events {
            let (args, fields) = values();
            events.push(json!({"kind": "primitive", "operation": operation,
                "arguments": args, "outcome": outcome, "fields": fields, "effects": effects}));
        }
    });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_report_emit(data: *const u8, len: usize) -> bool {
    let bytes = Bytes { data, len };
    let Ok(message) = (unsafe { bytes.as_str() }) else {
        return false;
    };
    EVENTS.with_borrow_mut(|events| {
        if let Some(events) = events {
            events.push(json!({"kind": "emit", "message": message}));
        }
    });
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_end_report(
    outcome: Bytes,
    has_field: bool,
    field: Bytes,
    out: *mut c_void,
) -> bool {
    let (Ok(outcome), Ok(field)) = (unsafe { outcome.as_str() }, unsafe { field.as_str() }) else {
        return false;
    };
    let Some(events) = EVENTS.take() else {
        return false;
    };
    let fields: Vec<_> = has_field.then(|| text(field)).into_iter().collect();
    let result = json!({"events": events, "fields": fields, "outcome": outcome});
    let Ok(record) = serde_json::to_string(&result) else {
        return false;
    };
    unsafe { settings_store_text(out, Bytes::from_str(&record)) };
    true
}
