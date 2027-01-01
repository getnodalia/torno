// SPDX-License-Identifier: MIT OR Apache-2.0
//! Documents made in the tests.

use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;

/// The entries of an archive, by name.
pub fn entries(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut file = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            (file.name().unwrap().into_owned(), data)
        })
        .collect()
}

pub fn archive<N: AsRef<str>, D: AsRef<[u8]>>(entries: &[(N, D)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        zip.start_file(name.as_ref(), SimpleFileOptions::default()).unwrap();
        zip.write_all(data.as_ref()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A `Document.xml` of objects given as `(type, name, properties)`.
pub fn description(objects: &[(&str, &str, String)]) -> String {
    let listed: String = objects.iter().map(|(t, n, _)| format!("<Object type=\"{t}\" name=\"{n}\"/>")).collect();
    let data: String = objects.iter().map(|(_, n, p)| format!("<Object name=\"{n}\"><Properties>{p}</Properties></Object>")).collect();
    format!("<?xml version='1.0'?><Document SchemaVersion=\"4\"><Objects>{listed}</Objects><ObjectData>{data}</ObjectData></Document>")
}

pub fn property(name: &str, value: &str) -> String {
    format!("<Property name=\"{name}\">{value}</Property>")
}

/// The stored shape of the box of `places.FCStd`: 10 by 4 by 2, turned a quarter and moved 100 along x.
pub fn box_shape() -> Vec<u8> {
    let all = entries(include_bytes!("../fixtures/places.FCStd"));
    all.into_iter().find(|(name, _)| name == "Box.Shape.brp").unwrap().1
}
