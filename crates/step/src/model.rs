// SPDX-License-Identifier: MIT OR Apache-2.0
//! Attributes of entity instances by the schema's order, whether the file writes an instance as one record or as several.

use crate::part21::{Exchange, Instance, Value};
use std::cell::Cell;
use std::collections::BTreeMap;

pub type Res<T> = Result<T, String>;

/// How many references may be followed one after the other through entities that wrap others.
pub const MAX_CHAIN: usize = 32;

/// The attributes a list of types adds to an instance, in order: a type and how many explicit attributes it declares.
pub type Chain = &'static [(&'static str, usize)];

/// An exchange file being read, which remembers what has been looked at.
pub struct Model<'a> {
    pub file: &'a Exchange,
    seen: Vec<Cell<bool>>,
}

static UNSET: Value = Value::Unset;

impl<'a> Model<'a> {
    pub fn new(file: &'a Exchange) -> Model<'a> {
        Model { file, seen: vec![Cell::new(false); file.instances.len()] }
    }

    pub fn get(&self, id: u64) -> Res<&'a Instance> {
        let at = self.file.position(id).ok_or_else(|| format!("#{id} is not in the file"))?;
        if let Some(s) = self.seen.get(at) {
            s.set(true);
        }
        self.file.instances.get(at).ok_or_else(|| format!("#{id} is not in the file"))
    }

    /// How many instances of every type were never looked at.
    pub fn unread(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for (i, s) in self.file.instances.iter().zip(&self.seen) {
            if !s.get() {
                *out.entry(kind(i)).or_insert(0) += 1;
            }
        }
        out
    }

    /// The instances that have one of these types, without marking them as read.
    pub fn of_type(&self, names: &'static [&'static str]) -> impl Iterator<Item = &'a Instance> + use<'a> {
        self.file.instances.iter().filter(move |i| names.iter().any(|n| is(i, n)))
    }
}

/// Whether the instance is of this type, by name: subtypes are not known.
pub fn is(i: &Instance, name: &str) -> bool {
    i.records.iter().any(|r| r.name == name)
}

/// The types of an instance for messages: its name, or those of a complex one joined by `+`.
pub fn kind(i: &Instance) -> String {
    i.records.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join("+")
}

/// The attributes of the instance along a chain of types. Those a complex instance leaves out are unset.
pub fn attributes<'a>(i: &'a Instance, chain: Chain) -> Vec<&'a Value> {
    let total: usize = chain.iter().map(|c| c.1).sum();
    let mut out: Vec<&'a Value> = Vec::with_capacity(total);
    if let [one] = i.records.as_slice() {
        out.extend(one.values.iter().take(total));
        out.resize(total, &UNSET);
        return out;
    }
    let mut end = 0;
    for (name, count) in chain {
        end += count;
        if let Some(r) = i.records.iter().find(|r| r.name == *name) {
            out.extend(r.values.iter().take(*count));
        }
        out.resize(end, &UNSET);
    }
    out
}

/// The attributes of one record, if the instance has it.
pub fn record<'a>(i: &'a Instance, name: &str) -> Option<&'a [Value]> {
    i.records.iter().find(|r| r.name == name).map(|r| r.values.as_slice())
}

pub fn reference(v: Option<&Value>) -> Res<u64> {
    match v {
        Some(Value::Ref(id)) => Ok(*id),
        _ => Err("expected a reference to an instance".into()),
    }
}

pub fn number(v: Option<&Value>) -> Res<f64> {
    let x = match v {
        Some(Value::Real(x)) => *x,
        Some(Value::Int(i)) => *i as f64,
        Some(Value::Typed(_, inner)) => match inner.first() {
            Some(Value::Real(x)) => *x,
            Some(Value::Int(i)) => *i as f64,
            _ => return Err("expected a number".into()),
        },
        _ => return Err("expected a number".into()),
    };
    if x.is_finite() { Ok(x) } else { Err("a number beyond the range of f64".into()) }
}

pub fn count(v: Option<&Value>) -> Res<usize> {
    match v {
        Some(Value::Int(i)) => usize::try_from(*i).map_err(|_| format!("{i} is not a count")),
        _ => Err("expected a whole number".into()),
    }
}

/// `.T.` or `.F.`; anything else is `otherwise`.
pub fn logical(v: Option<&Value>, otherwise: bool) -> bool {
    match v {
        Some(Value::Enum(e)) if e == "T" => true,
        Some(Value::Enum(e)) if e == "F" => false,
        _ => otherwise,
    }
}

pub fn list(v: Option<&Value>) -> Res<&[Value]> {
    match v {
        Some(Value::List(l)) => Ok(l),
        _ => Err("expected a list".into()),
    }
}

pub fn text(v: Option<&Value>) -> String {
    if let Some(Value::Str(s)) = v { s.clone() } else { String::new() }
}
