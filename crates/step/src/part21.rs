// SPDX-License-Identifier: MIT OR Apache-2.0
//! The exchange structure (ISO 10303-21): header, data sections, entity instances and their values.
//!
//! Reading does not stop at an instance that is malformed: it is recorded as a [`Problem`] and reading goes on behind the next
//! semicolon. Only a file that is no exchange file at all is an error. What is read is at most proportional to the size of the
//! file, and lists nest at most [`MAX_DEPTH`] deep.

use crate::text;
use std::collections::HashMap;
use std::fmt;

/// How deep lists and typed values may nest.
pub const MAX_DEPTH: usize = 64;
/// The largest file read, in bytes.
pub const MAX_FILE: usize = 1 << 31;
/// Problems kept with their text; more are only counted.
pub const MAX_PROBLEMS: usize = 200;

/// The value of an attribute.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `$`: no value.
    Unset,
    /// `*`: derived by a subtype.
    Derived,
    Int(i64),
    /// Not finite when the number in the file is beyond the range of `f64`.
    Real(f64),
    Str(String),
    /// `.NAME.`
    Enum(String),
    /// The hexadecimal digits of a binary value, the first of which is the number of unused bits.
    Binary(String),
    /// `#12`
    Ref(u64),
    List(Vec<Value>),
    /// `LENGTH_MEASURE(2.0)`: a value with its type.
    Typed(String, Vec<Value>),
    /// `@12`, `#NAME`, `@NAME`, `<URI>`: names of edition 3 that this reader does not resolve.
    Name(String),
}

/// One entity of an instance: its type and explicit attributes.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub name: String,
    pub values: Vec<Value>,
}

/// An entity instance. A simple one has one record with the attributes of all its supertypes; a complex one has a record for every
/// type, each with its own attributes.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    pub id: u64,
    pub records: Vec<Record>,
}

/// Something in the file that could not be read, and the line where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// An exchange file.
#[derive(Debug, Clone, Default)]
pub struct Exchange {
    pub header: Vec<Record>,
    pub instances: Vec<Instance>,
    index: HashMap<u64, usize>,
    pub problems: Vec<Problem>,
    /// How many problems there are, those not kept included.
    pub problem_count: usize,
}

impl Exchange {
    /// The position in `instances` of the one with this name.
    pub fn position(&self, id: u64) -> Option<usize> {
        self.index.get(&id).copied()
    }

    pub fn get(&self, id: u64) -> Option<&Instance> {
        self.instances.get(self.position(id)?)
    }

    /// The names in `FILE_SCHEMA`.
    pub fn schemas(&self) -> Vec<String> {
        let mut out = Vec::new();
        for r in self.header.iter().filter(|r| r.name == "FILE_SCHEMA") {
            if let Some(Value::List(l)) = r.values.first() {
                out.extend(l.iter().filter_map(|v| if let Value::Str(s) = v { Some(s.clone()) } else { None }));
            }
        }
        out
    }

    /// Read an exchange file.
    pub fn parse(data: &[u8]) -> Result<Exchange, String> {
        if data.len() > MAX_FILE {
            return Err(format!("the file has {} bytes; at most {MAX_FILE} are read", data.len()));
        }
        let mut p = Parser { data, at: 0, line: 1, out: Exchange::default() };
        if data.starts_with(&[0xEF, 0xBB, 0xBF]) {
            p.at = 3;
        }
        p.file()?;
        Ok(p.out)
    }
}

struct Parser<'a> {
    data: &'a [u8],
    at: usize,
    line: usize,
    out: Exchange,
}

type Parsed<T> = Result<T, String>;

fn is_name(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.data.get(self.at).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.at += 1;
        if b == b'\n' {
            self.line += 1;
        }
        Some(b)
    }

    /// Skip white space, comments and the print control directives `\N\` and `\F\`.
    fn space(&mut self) {
        while let Some(b) = self.peek() {
            let rest = self.data.get(self.at..).unwrap_or_default();
            if b.is_ascii_whitespace() || b == 0 {
                self.bump();
            } else if rest.starts_with(b"/*") {
                self.at += 2;
                while let Some(b) = self.bump() {
                    if b == b'*' && self.peek() == Some(b'/') {
                        self.at += 1;
                        break;
                    }
                }
            } else if rest.starts_with(b"\\N\\") || rest.starts_with(b"\\F\\") {
                self.at += 3;
            } else {
                break;
            }
        }
    }

    fn shown(&self) -> String {
        match self.peek() {
            None => "the end of the file".into(),
            Some(b) if b.is_ascii_graphic() => format!("'{}'", b as char),
            Some(b) => format!("byte {b:#04x}"),
        }
    }

    fn expect(&mut self, b: u8) -> Parsed<()> {
        self.space();
        if self.peek() == Some(b) {
            self.at += 1;
            return Ok(());
        }
        Err(format!("expected '{}', found {}", b as char, self.shown()))
    }

    fn word(&mut self) -> String {
        self.space();
        let from = self.at;
        while self.peek().is_some_and(is_name) {
            self.at += 1;
        }
        String::from_utf8_lossy(self.data.get(from..self.at).unwrap_or_default()).to_ascii_uppercase()
    }

    fn problem(&mut self, line: usize, message: String) {
        self.out.problem_count += 1;
        if self.out.problems.len() < MAX_PROBLEMS {
            self.out.problems.push(Problem { line, message });
        }
    }

    /// Go on behind the next semicolon that is not in a string or a comment.
    fn resume(&mut self) {
        while let Some(b) = self.peek() {
            match b {
                b';' => {
                    self.at += 1;
                    return;
                }
                b'\'' => {
                    self.at += 1;
                    let _ = self.string_body();
                }
                b'/' => {
                    let before = self.at;
                    self.space();
                    if self.at == before {
                        self.at += 1;
                    }
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn file(&mut self) -> Parsed<()> {
        if self.word() != "ISO-10303-21" {
            return Err("this is not a STEP exchange file: it does not start with ISO-10303-21".into());
        }
        self.expect(b';')?;
        let mut data_sections = 0;
        loop {
            self.space();
            let line = self.line;
            let word = self.word();
            match word.as_str() {
                "HEADER" => {
                    self.resume();
                    self.header();
                }
                "DATA" => {
                    // A name and schemas may follow in parentheses.
                    self.resume();
                    data_sections += 1;
                    self.instances();
                }
                "END-ISO-10303-21" => break,
                "ANCHOR" | "REFERENCE" | "SIGNATURE" => {
                    self.problem(line, format!("a {word} section, which is not read"));
                    self.skip_section();
                }
                "" if self.peek().is_none() => {
                    self.problem(line, "the file ends without END-ISO-10303-21: it may be cut short".into());
                    break;
                }
                _ => {
                    self.problem(line, format!("expected a section, found {}", if word.is_empty() { self.shown() } else { word }));
                    self.resume();
                }
            }
        }
        if data_sections == 0 {
            return Err("the file has no DATA section".into());
        }
        Ok(())
    }

    fn skip_section(&mut self) {
        loop {
            self.resume();
            self.space();
            if self.peek().is_none() || self.word() == "ENDSEC" {
                self.resume();
                return;
            }
        }
    }

    fn header(&mut self) {
        loop {
            self.space();
            let line = self.line;
            if self.peek().is_none() {
                return;
            }
            let from = self.at;
            let name = self.word();
            if name == "ENDSEC" {
                self.resume();
                return;
            }
            if name == "DATA" {
                // The end of the header is missing.
                self.at = from;
                return;
            }
            match self.record(name).and_then(|r| self.expect(b';').map(|()| r)) {
                Ok(r) => self.out.header.push(r),
                Err(e) => {
                    self.problem(line, format!("in the header: {e}"));
                    self.resume();
                }
            }
        }
    }

    fn instances(&mut self) {
        loop {
            self.space();
            let (line, from) = (self.line, self.at);
            match self.peek() {
                None => return,
                Some(b'#') => match self.instance() {
                    Ok(instance) => self.keep(line, instance),
                    Err(e) => {
                        self.problem(line, e);
                        // Whatever stood before the failure may hold the semicolon that ends the instance: an
                        // instance that is cut short must not take the next one with it.
                        self.after_failure();
                    }
                },
                Some(_) => {
                    let word = self.word();
                    if word == "ENDSEC" {
                        self.resume();
                        return;
                    }
                    if word == "END-ISO-10303-21" {
                        self.at = from;
                        return;
                    }
                    self.problem(line, format!("expected an entity instance, found {}", if word.is_empty() { self.shown() } else { word }));
                    self.resume();
                }
            }
        }
    }

    /// After an instance that failed at the present position: if the failure is at a new instance, start there.
    fn after_failure(&mut self) {
        let mut ahead = self.at;
        if self.data.get(ahead) == Some(&b'#') {
            ahead += 1;
            while self.data.get(ahead).is_some_and(u8::is_ascii_digit) {
                ahead += 1;
            }
            while self.data.get(ahead).is_some_and(|b| b.is_ascii_whitespace()) {
                ahead += 1;
            }
            if self.data.get(ahead) == Some(&b'=') {
                return;
            }
        }
        self.resume();
    }

    fn keep(&mut self, line: usize, instance: Instance) {
        let at = self.out.instances.len();
        if self.out.index.contains_key(&instance.id) {
            self.problem(line, format!("#{} is defined twice; the first is used", instance.id));
            return;
        }
        self.out.index.insert(instance.id, at);
        self.out.instances.push(instance);
    }

    fn number(&mut self) -> Parsed<u64> {
        let from = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.at += 1;
        }
        let digits = std::str::from_utf8(self.data.get(from..self.at).unwrap_or_default()).unwrap_or_default();
        digits.parse().map_err(|_| "an instance name without a usable number".to_string())
    }

    fn instance(&mut self) -> Parsed<Instance> {
        self.expect(b'#')?;
        let id = self.number()?;
        let named = |e: String| format!("#{id}: {e}");
        self.expect(b'=').map_err(named)?;
        self.space();
        if self.peek() == Some(b'&') {
            return Err(named("a scope, which is not read".into()));
        }
        let mut records = Vec::new();
        if self.peek() == Some(b'(') {
            self.at += 1;
            loop {
                self.space();
                if self.peek() == Some(b')') {
                    self.at += 1;
                    break;
                }
                let name = self.word();
                records.push(self.record(name).map_err(named)?);
            }
            if records.is_empty() {
                return Err(named("a complex instance without a type".into()));
            }
        } else {
            let name = self.word();
            records.push(self.record(name).map_err(named)?);
        }
        self.expect(b';').map_err(named)?;
        Ok(Instance { id, records })
    }

    fn record(&mut self, name: String) -> Parsed<Record> {
        if name.is_empty() {
            // User-defined types start with an exclamation mark.
            self.space();
            if self.peek() == Some(b'!') {
                self.at += 1;
                let name = format!("!{}", self.word());
                self.expect(b'(')?;
                return Ok(Record { name, values: self.list(0)? });
            }
            return Err(format!("expected the name of a type, found {}", self.shown()));
        }
        self.expect(b'(').map_err(|e| format!("{name}: {e}"))?;
        let values = self.list(0).map_err(|e| format!("{name}: {e}"))?;
        Ok(Record { name, values })
    }

    /// The values up to the closing parenthesis; the opening one is behind.
    fn list(&mut self, depth: usize) -> Parsed<Vec<Value>> {
        if depth >= MAX_DEPTH {
            return Err(format!("lists nested more than {MAX_DEPTH} deep"));
        }
        let mut out = Vec::new();
        self.space();
        if self.peek() == Some(b')') {
            self.at += 1;
            return Ok(out);
        }
        loop {
            out.push(self.value(depth)?);
            self.space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b')') => {
                    self.at += 1;
                    return Ok(out);
                }
                _ => return Err(format!("expected ',' or ')', found {}", self.shown())),
            }
        }
    }

    fn string_body(&mut self) -> Parsed<String> {
        let from = self.at;
        while let Some(b) = self.bump() {
            if b == b'\'' {
                if self.peek() == Some(b'\'') {
                    self.at += 1;
                    continue;
                }
                return Ok(text::decode(self.data.get(from..self.at - 1).unwrap_or_default()));
            }
        }
        Err("a string without an end".into())
    }

    fn value(&mut self, depth: usize) -> Parsed<Value> {
        self.space();
        let Some(b) = self.peek() else { return Err("the file ends inside a list".into()) };
        match b {
            b'$' => {
                self.at += 1;
                Ok(Value::Unset)
            }
            b'*' => {
                self.at += 1;
                Ok(Value::Derived)
            }
            b'\'' => {
                self.at += 1;
                Ok(Value::Str(self.string_body()?))
            }
            b'"' => {
                self.at += 1;
                let from = self.at;
                while self.peek().is_some_and(|b| b.is_ascii_hexdigit() || b.is_ascii_whitespace()) {
                    self.bump();
                }
                let digits = self.data.get(from..self.at).unwrap_or_default().iter().filter(|b| b.is_ascii_hexdigit()).map(|&b| b as char).collect();
                if self.peek() != Some(b'"') {
                    return Err("a binary value without an end".into());
                }
                self.at += 1;
                Ok(Value::Binary(digits))
            }
            b'#' => {
                self.at += 1;
                if self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    return Ok(Value::Ref(self.number()?));
                }
                Ok(Value::Name(self.word()))
            }
            b'@' => {
                self.at += 1;
                Ok(Value::Name(self.word()))
            }
            b'<' => {
                let from = self.at + 1;
                while self.peek().is_some_and(|b| b != b'>') {
                    self.bump();
                }
                let name = String::from_utf8_lossy(self.data.get(from..self.at).unwrap_or_default()).into_owned();
                self.at = (self.at + 1).min(self.data.len());
                Ok(Value::Name(name))
            }
            b'(' => {
                self.at += 1;
                Ok(Value::List(self.list(depth + 1)?))
            }
            b'.' if self.data.get(self.at + 1).is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_') => {
                self.at += 1;
                let name = self.word();
                if self.peek() != Some(b'.') {
                    return Err(format!("the enumeration value .{name} has no closing point"));
                }
                self.at += 1;
                Ok(Value::Enum(name))
            }
            b'0'..=b'9' | b'+' | b'-' | b'.' => self.numeric(),
            _ if b.is_ascii_alphabetic() || b == b'!' => {
                let user = b == b'!';
                self.at += usize::from(user);
                let name = self.word();
                self.expect(b'(')?;
                Ok(Value::Typed(if user { format!("!{name}") } else { name }, self.list(depth + 1)?))
            }
            _ => Err(format!("expected a value, found {}", self.shown())),
        }
    }

    fn numeric(&mut self) -> Parsed<Value> {
        let from = self.at;
        let mut last = 0u8;
        while let Some(b) = self.peek() {
            let part = b.is_ascii_digit()
                || b == b'.'
                || matches!(b, b'E' | b'e')
                || (matches!(b, b'+' | b'-') && (self.at == from || matches!(last, b'E' | b'e')));
            if !part {
                break;
            }
            last = b;
            self.at += 1;
        }
        let digits = std::str::from_utf8(self.data.get(from..self.at).unwrap_or_default()).unwrap_or_default();
        let bad = || format!("'{digits}' is not a number");
        if digits.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-')) {
            // An integer beyond 64 bits is only of use as a real one.
            return digits.parse().map(Value::Int).or_else(|_| digits.parse().map(Value::Real)).map_err(|_| bad());
        }
        digits.parse().map(Value::Real).map_err(|_| bad())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrap(data: &str) -> String {
        format!("ISO-10303-21;HEADER;FILE_SCHEMA(('CONFIG_CONTROL_DESIGN'));ENDSEC;DATA;{data}ENDSEC;END-ISO-10303-21;")
    }
    fn one(data: &str) -> Instance {
        let x = Exchange::parse(wrap(data).as_bytes()).unwrap();
        assert!(x.problems.is_empty(), "{:?}", x.problems);
        x.instances[0].clone()
    }

    #[test]
    fn every_kind_of_value() {
        let i = one("#7 = A($,*,-3,+4,1.,-2.5E-3,1.E+2,'it''s',.T.,.MILLI.,\"0AF\",#9,(1,(2,()),#3),LENGTH_MEASURE(2.0),@x,!MINE(1));");
        let v = &i.records[0].values;
        assert_eq!((i.id, i.records[0].name.as_str()), (7, "A"));
        let expected = vec![
            Value::Unset,
            Value::Derived,
            Value::Int(-3),
            Value::Int(4),
            Value::Real(1.0),
            Value::Real(-2.5e-3),
            Value::Real(100.0),
            Value::Str("it's".into()),
            Value::Enum("T".into()),
            Value::Enum("MILLI".into()),
            Value::Binary("0AF".into()),
            Value::Ref(9),
            Value::List(vec![Value::Int(1), Value::List(vec![Value::Int(2), Value::List(vec![])]), Value::Ref(3)]),
            Value::Typed("LENGTH_MEASURE".into(), vec![Value::Real(2.0)]),
            Value::Name("X".into()),
            Value::Typed("!MINE".into(), vec![Value::Int(1)]),
        ];
        assert_eq!(v, &expected);
    }

    #[test]
    fn complex_instances_comments_and_line_ends() {
        let i = one("/* a ; comment */ #1\r\n=\n( LENGTH_UNIT ( ) NAMED_UNIT(*)\nSI_UNIT(.MILLI.,/* in ' between */.METRE.) ) ;");
        assert_eq!(i.records.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["LENGTH_UNIT", "NAMED_UNIT", "SI_UNIT"]);
        assert_eq!(i.records[2].values.len(), 2);
    }

    #[test]
    fn a_broken_instance_costs_only_itself() {
        let x = Exchange::parse(wrap("#1=A(1);#2=B(1,;#3=C('x;y');#4=D(1#5=E(2);#6=F('a);#7=G(1.2.3);").as_bytes()).unwrap();
        let ids: Vec<u64> = x.instances.iter().map(|i| i.id).collect();
        assert_eq!(ids, [1, 3, 5]);
        assert!(x.problem_count >= 3, "{:?}", x.problems);
        let x = Exchange::parse(wrap("#1=A(1);#1=B(2);#2=C(1.2.3);#3=D();").as_bytes()).unwrap();
        assert_eq!(x.get(1).unwrap().records[0].name, "A");
        assert_eq!((x.instances.len(), x.problem_count), (2, 2));
    }

    #[test]
    fn header_and_ends() {
        let x = Exchange::parse(wrap("#1=A();").as_bytes()).unwrap();
        assert_eq!(x.schemas(), ["CONFIG_CONTROL_DESIGN"]);
        assert!(Exchange::parse(b"").is_err());
        assert!(Exchange::parse(b"solid cube").is_err());
        assert!(Exchange::parse(b"ISO-10303-21;HEADER;ENDSEC;END-ISO-10303-21;").is_err());
        let x = Exchange::parse(b"ISO-10303-21;DATA;#1=A(1);#2=B(").unwrap();
        assert_eq!((x.instances.len(), x.problem_count), (1, 2));
        // Two data sections with names.
        let x =
            Exchange::parse(b"ISO-10303-21;HEADER;ENDSEC;DATA('a',('S'));#1=A();ENDSEC;DATA('b',('S'));#2=A(#1);ENDSEC;END-ISO-10303-21;").unwrap();
        assert_eq!(x.instances.len(), 2);
    }

    #[test]
    fn nesting_is_bounded_and_numbers_do_not_overflow() {
        let deep = format!("#1=A({}{});#2=B(99999999999999999999,1.E999);", "(".repeat(100_000), ")".repeat(100_000));
        let x = Exchange::parse(wrap(&deep).as_bytes()).unwrap();
        assert_eq!(x.instances.len(), 1);
        assert_eq!(x.instances[0].records[0].values, [Value::Real(1e20), Value::Real(f64::INFINITY)]);
        assert!(Exchange::parse(wrap("#99999999999999999999999=A();").as_bytes()).unwrap().instances.is_empty());
    }
}
