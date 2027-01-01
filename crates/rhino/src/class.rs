// SPDX-License-Identifier: MIT OR Apache-2.0
//! The class ids of the objects that are read, the older ones current files still use included.

/// A uuid as its bytes stand in a file.
const fn uuid(text: &str) -> [u8; 16] {
    const fn hex(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            _ => (c | 0x20) - b'a' + 10,
        }
    }
    let t = text.as_bytes();
    let mut plain = [0u8; 16];
    let (mut i, mut n) = (0, 0);
    while n < 16 {
        if t[i] == b'-' {
            i += 1;
        }
        plain[n] = hex(t[i]) * 16 + hex(t[i + 1]);
        i += 2;
        n += 1;
    }
    // The first three groups are little-endian numbers.
    [
        plain[3], plain[2], plain[1], plain[0], plain[5], plain[4], plain[7], plain[6], plain[8], plain[9], plain[10], plain[11], plain[12],
        plain[13], plain[14], plain[15],
    ]
}

pub(crate) const BREP: [[u8; 16]; 4] = [
    uuid("60B5DBC5-E660-11D3-BFE4-0010830122F0"),
    uuid("F06FC243-A32A-4608-9DD8-A7D2C4CE2A36"),
    uuid("2D4CFEDB-3E2A-11D4-800E-0010830122F0"),
    uuid("0705FDEF-3E2A-11D4-800E-0010830122F0"),
];
pub(crate) const EXTRUSION: [[u8; 16]; 1] = [uuid("36F53175-72B8-4D47-BF1F-B4E6FC24F4B9")];
pub(crate) const NURBS_CURVE: [[u8; 16]; 3] =
    [uuid("4ED7D4DD-E947-11D3-BFE5-0010830122F0"), uuid("5EAF1119-0B51-11D4-BFFE-0010830122F0"), uuid("76A709D5-1550-11D4-8000-0010830122F0")];
pub(crate) const LINE_CURVE: [[u8; 16]; 1] = [uuid("4ED7D4DB-E947-11D3-BFE5-0010830122F0")];
pub(crate) const ARC_CURVE: [[u8; 16]; 1] = [uuid("CF33BE2A-09B4-11D4-BFFB-0010830122F0")];
pub(crate) const POLYLINE_CURVE: [[u8; 16]; 1] = [uuid("4ED7D4E6-E947-11D3-BFE5-0010830122F0")];
pub(crate) const POLY_CURVE: [[u8; 16]; 2] = [uuid("4ED7D4E0-E947-11D3-BFE5-0010830122F0"), uuid("EF638317-154B-11D4-8000-0010830122F0")];
pub(crate) const NURBS_SURFACE: [[u8; 16]; 3] =
    [uuid("4ED7D4DE-E947-11D3-BFE5-0010830122F0"), uuid("4760C817-0BE3-11D4-BFFE-0010830122F0"), uuid("FA4FD4B5-1613-11D4-8000-0010830122F0")];
pub(crate) const PLANE_SURFACE: [[u8; 16]; 1] = [uuid("4ED7D4DF-E947-11D3-BFE5-0010830122F0")];
pub(crate) const REV_SURFACE: [[u8; 16]; 2] = [uuid("A16220D3-163B-11D4-8000-0010830122F0"), uuid("0A8401B6-4D34-4B99-8615-1B4E723DC4E5")];
pub(crate) const SUM_SURFACE: [[u8; 16]; 2] = [uuid("C4CD5359-446D-4690-9FF5-29059732472B"), uuid("665F6331-2A66-4CCE-81D0-B5EEBD9B5417")];
pub(crate) const INSTANCE_REF: [[u8; 16]; 1] = [uuid("F9CFB638-B9D4-4340-87E3-C56E7865D96A")];
pub(crate) const INSTANCE_DEFINITION: [[u8; 16]; 1] = [uuid("26F8BFF6-2618-417F-A158-153D64A94989")];
pub(crate) const LAYER: [[u8; 16]; 1] = [uuid("95809813-E985-11D3-BFE5-0010830122F0")];
pub(crate) const SUBD: [[u8; 16]; 1] = [uuid("F09BA4D9-455B-42C3-BA3B-E6CCACEF853B")];

#[cfg(test)]
mod tests {
    #[test]
    fn uuid_bytes() {
        assert_eq!(super::uuid("60B5DBC5-E660-11D3-BFE4-0010830122F0")[..8], [0xC5, 0xDB, 0xB5, 0x60, 0x60, 0xE6, 0xD3, 0x11]);
    }
}
