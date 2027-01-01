// SPDX-License-Identifier: MIT OR Apache-2.0
//! The tables of a file: the versions and units it was written with, its layers, blocks and object records.

use crate::brep::Versions;
use crate::chunk::{ANONYMOUS, CLASS, CLASS_DATA, CLASS_ID, Reader, Result};
use crate::{MAX_DEPTH, ReadError, class};
use std::collections::{HashMap, HashSet};

pub(crate) const MAGIC: &[u8] = b"3D Geometry File Format ";

const COMMENT: u32 = 0x0000_0001;
const END_OF_FILE: u32 = 0x0000_7FFF;
const PROPERTIES: u32 = 0x1000_0014;
const SETTINGS: u32 = 0x1000_0015;
const LAYERS: u32 = 0x1000_0011;
const DEFINITIONS: u32 = 0x1000_0021;
const OBJECTS: u32 = 0x1000_0013;
const END_OF_TABLE: u32 = 0xFFFF_FFFF;
const OPENNURBS_VERSION: u32 = 0xA000_0026;
const UNITS: u32 = 0x2000_8031;
const LAYER_RECORD: u32 = 0x2000_8050;
const DEFINITION_RECORD: u32 = 0x2000_8076;
const OBJECT_RECORD: u32 = 0x2000_8070;
const OBJECT_TYPE: u32 = 0x8200_0071;
const ATTRIBUTES: u32 = 0x0200_8072;
const RECORD_END: u32 = 0x8200_007F;
const COMPONENT: u32 = 0x4000_8002;

/// Object type bits.
pub(crate) mod kind {
    pub const SURFACE: u64 = 0x8;
    pub const BREP: u64 = 0x10;
    pub const MESH: u64 = 0x20;
    pub const INSTANCE: u64 = 0x1000;
    pub const SUBD: u64 = 0x4_0000;
    pub const EXTRUSION: u64 = 0x4000_0000;
}

#[derive(Debug, Default, Clone)]
pub(crate) struct Attributes {
    pub id: [u8; 16],
    pub layer: i32,
    pub name: String,
    pub hidden: bool,
    /// A member of a block definition: it appears only where the block is used.
    pub member: bool,
    /// On a page layout, not in the model.
    pub page: bool,
}

/// One record of the object table.
pub(crate) struct Object<'a> {
    pub kind: u64,
    pub class: [u8; 16],
    pub data: Reader<'a>,
    pub attributes: Attributes,
}

#[derive(Debug, Default)]
pub(crate) struct Layer {
    pub name: String,
    pub hidden: bool,
    id: [u8; 16],
    parent: [u8; 16],
}

#[derive(Debug)]
pub(crate) struct Definition {
    pub name: String,
    pub members: Vec<[u8; 16]>,
    /// Its geometry is in another file only.
    pub linked: bool,
}

pub(crate) struct File<'a> {
    pub versions: Versions,
    /// Millimetres per model unit.
    pub unit: f64,
    /// Of the model, in millimetres.
    pub tolerance: f64,
    pub layers: HashMap<i32, Layer>,
    pub definitions: HashMap<[u8; 16], Definition>,
    pub objects: Vec<Object<'a>>,
    pub warnings: Vec<String>,
}

impl File<'_> {
    pub fn layer_name(&self, index: i32) -> &str {
        self.layers.get(&index).map_or("", |l| l.name.as_str())
    }

    pub fn layer_hidden(&self, index: i32) -> bool {
        self.layers.get(&index).is_some_and(|l| l.hidden)
    }
}

fn damaged(why: impl Into<String>) -> ReadError {
    ReadError::Damaged(why.into())
}

/// The archive version of the header: digits, right justified.
pub(crate) fn archive_version(bytes: &[u8]) -> Result<u32> {
    let field = bytes.get(MAGIC.len()..MAGIC.len() + 8).ok_or("the header is cut short")?;
    if field.last() == Some(&b'X') {
        return Ok(2);
    }
    std::str::from_utf8(field).ok().and_then(|s| s.trim().parse().ok()).ok_or_else(|| "the header has no version".to_owned())
}

/// Millimetres per unit of a unit system code, or `None` for one that says nothing.
fn millimetres(code: i32, metres: f64) -> Option<f64> {
    Some(match code {
        1 => 0.001,
        2 => 1.0,
        3 => 10.0,
        4 => 1000.0,
        5 => 1.0e6,
        6 => 2.54e-5,
        7 => 0.0254,
        8 => 25.4,
        9 => 304.8,
        10 => 1_609_344.0,
        11 => Some(1000.0 * metres).filter(|m| m.is_finite() && *m > 0.0)?,
        12 => 1.0e-7,
        13 => 1.0e-6,
        14 => 100.0,
        15 => 1.0e4,
        16 => 1.0e5,
        17 => 1.0e9,
        18 => 1.0e12,
        19 => 914.4,
        20 => 25.4 / 72.0,
        21 => 25.4 / 6.0,
        22 => 1.852e6,
        23 => 1.495_978_7e14,
        24 => 9.460_730_472_580_8e18,
        25 => 3.085_677_58e19,
        _ => return None,
    })
}

fn units(r: &mut Reader) -> Result<(Option<f64>, f64)> {
    let version = r.i32()?;
    let code = r.i32()?;
    let tolerance = r.f64()?;
    r.skip(16)?;
    if version >= 101 {
        r.skip(8)?;
    }
    let metres = if version >= 102 { r.f64()? } else { 0.0 };
    Ok((millimetres(code, metres), tolerance))
}

fn layer(mut r: Reader, versions: Versions) -> Result<(i32, Layer)> {
    let (id, mut d) = r.object()?.ok_or("an empty layer")?;
    if !class::LAYER.contains(&id) {
        return Err("a layer of an unknown class".to_owned());
    }
    let (_, minor) = d.version()?;
    let mode = d.i32()?;
    let index = d.i32()?;
    d.skip(12 + 4 + 2 + 2 + 8 + 8)?;
    let mut layer = Layer { name: d.string()?, hidden: mode == 1, ..Layer::default() };
    if minor >= 1 {
        layer.hidden |= !d.bool()?;
    }
    if minor >= 2 {
        d.skip(4)?;
    }
    if minor >= 3 {
        d.skip(12)?;
    }
    if minor >= 4 {
        d.skip(1)?;
    }
    if minor >= 5 {
        layer.id = d.uuid()?;
    }
    if minor >= 6 && versions.opennurbs > 200_505_110 {
        layer.parent = d.uuid()?;
    }
    Ok((index, layer))
}

/// A layer under a hidden one is hidden too.
fn inherit(layers: &mut HashMap<i32, Layer>) {
    let by_id: HashMap<[u8; 16], (bool, [u8; 16])> = layers.values().map(|l| (l.id, (l.hidden, l.parent))).collect();
    for l in layers.values_mut() {
        let mut seen = HashSet::new();
        let mut above = l.parent;
        while !l.hidden && above != [0; 16] && seen.insert(above) && seen.len() <= MAX_DEPTH {
            let Some(&(hidden, parent)) = by_id.get(&above) else { break };
            l.hidden |= hidden;
            above = parent;
        }
    }
}

fn definition(mut r: Reader, versions: Versions) -> Result<([u8; 16], Definition)> {
    let (id, mut d) = r.object()?.ok_or("an empty block definition")?;
    if !class::INSTANCE_DEFINITION.contains(&id) {
        return Err("a block definition of an unknown class".to_owned());
    }
    let mut peek = d;
    let anonymous = peek.u32() == Ok(ANONYMOUS);
    let old = versions.archive <= 50 || (versions.archive == 60 && (versions.opennurbs <= 2_348_834_153 || !anonymous));
    let members = |d: &mut Reader| -> Result<Vec<[u8; 16]>> {
        let n = d.count(16)?;
        (0..n).map(|_| d.uuid()).collect()
    };
    if old {
        d.version()?;
        let id = d.uuid()?;
        let members = members(&mut d)?;
        let name = d.string()?;
        for _ in 0..3 {
            d.string()?;
        }
        d.skip(48)?;
        let update = d.u32()?;
        return Ok((id, Definition { name, members, linked: update == 3 }));
    }
    let (major, _, mut a) = d.versioned()?;
    if major != 1 {
        return Err("a block definition of an unknown version".to_owned());
    }
    let mut component = a.expect(COMPONENT)?;
    component.skip(8)?;
    let (mut id, mut name) = (None, String::new());
    for field in 0..5 {
        if component.u8()? != 1 {
            continue;
        }
        match field {
            0 => component.skip(12)?,
            1 => id = Some(component.uuid()?),
            2 | 3 => component.skip(4)?,
            _ => name = component.string()?,
        }
    }
    let update = a.u32()?;
    a.expect(ANONYMOUS)?;
    for _ in 0..3 {
        a.string()?;
    }
    a.skip(48)?;
    let members = if a.bool()? { members(&mut a)? } else { Vec::new() };
    Ok((id.ok_or("a block definition without an id")?, Definition { name, members, linked: update == 3 }))
}

fn attributes(r: &mut Reader, versions: Versions) -> Result<Attributes> {
    let (major, minor) = r.version()?;
    let mut a = Attributes { id: r.uuid()?, layer: r.i32()?, ..Attributes::default() };
    let mode;
    if versions.archive >= 50 && versions.opennurbs >= 200_712_190 {
        if major != 2 {
            return Err("object attributes of an unknown version".to_owned());
        }
        let (mut m, mut visible) = (0, true);
        // Items in ascending order; everything needed comes before the first item whose size is not known.
        while r.left() > 0 {
            match r.u8()? {
                0 => break,
                1 => a.name = r.string()?,
                2 => drop(r.string()?),
                3 | 4 | 6 | 7 | 10 => r.skip(4)?,
                5 => drop(r.chunk()?),
                8 => r.skip(8)?,
                9 | 13..=17 => r.skip(1)?,
                11 => visible = r.bool()?,
                12 => m = r.u8()?,
                18 => drop(r.indices()?),
                19 => a.page = r.u8()? == 1,
                20 => r.skip(16)?,
                21 => {
                    let n = r.count(32)?;
                    r.skip(n * 32)?;
                }
                _ => break,
            }
        }
        mode = m & 15;
        a.hidden = !visible || mode == 1;
    } else {
        if major != 1 {
            return Err("object attributes of an unknown version".to_owned());
        }
        r.skip(4 + 4 + 2 + 2 + 8 + 8 + 4)?;
        mode = r.u8()? & 15;
        r.skip(3)?;
        a.name = r.string()?;
        r.string()?;
        if minor >= 1 {
            r.indices()?;
        }
        let visible = if minor >= 2 { r.bool()? } else { true };
        a.hidden = !visible || mode == 1;
    }
    a.member = mode == 3;
    Ok(a)
}

fn object<'a>(mut r: Reader<'a>, versions: Versions) -> Result<Object<'a>> {
    let mut kind = 0;
    let mut found = None;
    let mut attribute = None;
    while r.left() > 0 {
        let chunk = r.chunk()?;
        match chunk.typecode {
            OBJECT_TYPE => kind = chunk.datum,
            CLASS => {
                let mut wrapper = r.sub(chunk.body);
                let id = wrapper.expect(CLASS_ID)?.uuid()?;
                if id != [0; 16] {
                    found = Some((id, wrapper.expect(CLASS_DATA)?));
                }
            }
            ATTRIBUTES => attribute = Some(r.sub(chunk.body)),
            RECORD_END => break,
            _ => {}
        }
    }
    let (class, data) = found.ok_or("an object without geometry")?;
    let attributes = match attribute {
        Some(mut a) => attributes(&mut a, versions)?,
        None => Attributes::default(),
    };
    Ok(Object { kind, class, data, attributes })
}

/// The records of a table.
fn records<'a>(mut table: Reader<'a>) -> Result<Vec<(u32, u64, Reader<'a>)>> {
    let mut out = Vec::new();
    while table.left() > 0 {
        let chunk = table.chunk()?;
        if chunk.typecode == END_OF_TABLE {
            return Ok(out);
        }
        out.push((chunk.typecode, chunk.datum, table.sub(chunk.body)));
    }
    Err("a table without an end".to_owned())
}

pub(crate) fn parse(bytes: &[u8]) -> std::result::Result<File<'_>, ReadError> {
    let archive = archive_version(bytes).map_err(damaged)?;
    if archive < 2 {
        return Err(ReadError::OldVersion);
    }
    let body = bytes.get(MAGIC.len() + 8..).ok_or_else(|| damaged("the header is cut short"))?;
    let mut r = Reader::new(body, archive >= 50);

    let (mut properties, mut settings, mut layers, mut definitions, mut objects) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut ended = false;
    let mut first = true;
    while r.left() > 0 {
        let chunk = r.chunk().map_err(damaged)?;
        if first && chunk.typecode != COMMENT {
            return Err(damaged("it does not start as a model does"));
        }
        first = false;
        let table = match chunk.typecode {
            PROPERTIES => &mut properties,
            SETTINGS => &mut settings,
            LAYERS => &mut layers,
            DEFINITIONS => &mut definitions,
            OBJECTS => &mut objects,
            END_OF_FILE => {
                let mut size = r.sub(chunk.body);
                let size = if r.wide { size.array().map(u64::from_le_bytes) } else { size.u32().map(u64::from) }.map_err(damaged)?;
                if size > bytes.len() as u64 {
                    return Err(damaged("it is shorter than it says"));
                }
                ended = true;
                break;
            }
            _ => continue,
        };
        table.extend(records(r.sub(chunk.body)).map_err(damaged)?);
    }
    if !ended {
        return Err(damaged("its end is missing"));
    }

    let opennurbs = properties.iter().find(|p| p.0 == OPENNURBS_VERSION).map_or(0, |p| p.1 as u32);
    let versions = Versions { archive, opennurbs };
    let mut warnings = Vec::new();

    let found = settings.iter().find(|s| s.0 == UNITS).and_then(|s| units(&mut s.2.clone()).ok());
    let (unit, tolerance) = match found {
        Some((Some(unit), tolerance)) => (unit, tolerance),
        Some((None, tolerance)) => {
            warnings.push("The model states no unit; its numbers were taken as millimetres.".to_owned());
            (1.0, tolerance)
        }
        None => {
            warnings.push("The model's units could not be read; its numbers were taken as millimetres.".to_owned());
            (1.0, 0.0)
        }
    };
    let tolerance = if tolerance > 0.0 && tolerance.is_finite() { tolerance * unit } else { 0.0 };

    let mut unread = 0usize;
    let mut layer_of = HashMap::new();
    for record in layers.into_iter().filter(|l| l.0 == LAYER_RECORD) {
        match layer(record.2, versions) {
            Ok((index, l)) => {
                layer_of.insert(index, l);
            }
            Err(_) => unread += 1,
        }
    }
    if unread > 0 {
        warnings.push(format!("{unread} layers could not be read; what is on them is shown and has no layer name."));
    }
    inherit(&mut layer_of);

    let mut unread = 0usize;
    let mut definition_of = HashMap::new();
    for record in definitions.into_iter().filter(|d| d.0 == DEFINITION_RECORD) {
        match definition(record.2, versions) {
            Ok((id, d)) => {
                definition_of.insert(id, d);
            }
            Err(_) => unread += 1,
        }
    }
    if unread > 0 {
        warnings.push(format!("{unread} block definitions could not be read."));
    }

    let mut unread = 0usize;
    let mut list = Vec::new();
    for record in objects.into_iter().filter(|o| o.0 == OBJECT_RECORD) {
        match object(record.2, versions) {
            Ok(o) => list.push(o),
            Err(_) => unread += 1,
        }
    }
    if unread > 0 {
        warnings.push(format!("{unread} objects could not be read and were left out."));
    }

    Ok(File { versions, unit, tolerance, layers: layer_of, definitions: definition_of, objects: list, warnings })
}
