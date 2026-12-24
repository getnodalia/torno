// SPDX-License-Identifier: MIT OR Apache-2.0
//! Records which icon names are asked for, to find the ones a set lacks. Per thread.

use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Requested {
    pub name: String,
    pub master: String,
    pub placeholder: bool,
}

thread_local! {
    static LOG: RefCell<Option<BTreeMap<String, Requested>>> = const { RefCell::new(None) };
}

pub fn start() {
    LOG.with_borrow_mut(|log| *log = Some(BTreeMap::new()));
}

/// What was asked for since [`start`] or the last `take`, sorted by name.
pub fn take() -> Vec<Requested> {
    LOG.with_borrow_mut(|log| log.as_mut().map(|l| std::mem::take(l).into_values().collect()).unwrap_or_default())
}

pub fn stop() {
    LOG.with_borrow_mut(|log| *log = None);
}

pub(super) fn record(name: &str, master: &str, placeholder: bool) {
    LOG.with_borrow_mut(|log| {
        if let Some(log) = log
            && !log.contains_key(name)
        {
            log.insert(name.to_owned(), Requested { name: name.to_owned(), master: master.to_owned(), placeholder });
        }
    });
}
