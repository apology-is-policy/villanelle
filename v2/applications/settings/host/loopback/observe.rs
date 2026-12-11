//! Typed inputs and results of completed socket operations for the combined settings host.
#[cfg(feature = "reports")]
use std::{
    cell::Cell,
    sync::atomic::{AtomicU64, Ordering},
};

pub enum Value<'a> {
    Number(u32),
    Text(&'a str),
    StringMap(&'a std::collections::BTreeMap<String, String>),
    Opaque { ty: &'static str, token: u64 },
}

pub type Observer = fn(&'static str, &[&str], &'static str, &[Value<'_>], &[Value<'_>]);

#[cfg(feature = "reports")]
thread_local! {
    static OBSERVER: Cell<Option<Observer>> = const { Cell::new(None) };
}

/// Install for the duration of a structured report on the current scheduler thread.
#[cfg(feature = "reports")]
pub fn set(observer: Option<Observer>) {
    OBSERVER.set(observer);
}

#[inline]
pub(crate) fn when_enabled(record: impl FnOnce(Observer)) {
    #[cfg(feature = "reports")]
    if let Some(observer) = OBSERVER.get() {
        record(observer);
    }
    #[cfg(not(feature = "reports"))]
    drop(record);
}

/// Match the frozen host's process-wide resource numbering. The standalone
/// socket library builds without report identities or an observer.
pub(crate) struct Identity {
    #[cfg(feature = "reports")]
    number: u64,
}

impl Identity {
    pub(crate) fn new() -> Self {
        Self {
            #[cfg(feature = "reports")]
            number: {
                static NEXT: AtomicU64 = AtomicU64::new(0);
                let mut id = NEXT.load(Ordering::Relaxed);
                loop {
                    let next = id.checked_add(1).expect("resource identity exhausted");
                    match NEXT.compare_exchange_weak(id, next, Ordering::Relaxed, Ordering::Relaxed)
                    {
                        Ok(_) => break id,
                        Err(observed) => id = observed,
                    }
                }
            },
        }
    }

    pub(crate) fn value(&self, ty: &'static str) -> Value<'static> {
        #[cfg(feature = "reports")]
        return Value::Opaque {
            ty,
            token: self.number,
        };
        #[cfg(not(feature = "reports"))]
        {
            let _ = ty;
            unreachable!("no observer in a standalone socket host")
        }
    }
}
