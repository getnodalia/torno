// SPDX-License-Identifier: MIT OR Apache-2.0
//! The container of a `.3dm` file: little-endian chunks that hold chunks, and the plain values in them.

use nodalia_brep::Vec3;

/// Why the bytes cannot be taken for what they claim to be, in a few words.
pub(crate) type Result<T> = std::result::Result<T, String>;

/// Typecode bit of a chunk whose value is its datum and which has no body.
const SHORT: u32 = 0x8000_0000;
/// Typecode bit of a chunk whose last four bytes are a check sum.
const CRC: u32 = 0x0000_8000;

pub(crate) const ANONYMOUS: u32 = 0x4000_8000;
pub(crate) const CLASS: u32 = 0x0002_7FFA;
pub(crate) const CLASS_ID: u32 = 0x0002_FFFB;
pub(crate) const CLASS_DATA: u32 = 0x0002_FFFC;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Chunk<'a> {
    pub typecode: u32,
    /// The value of a short chunk.
    pub datum: u64,
    /// The body of a long chunk, without its check sum.
    pub body: &'a [u8],
}

/// A position in one chunk's body. It cannot leave it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    /// Chunk values have eight bytes (archive version 50 and later), not four.
    pub wide: bool,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8], wide: bool) -> Reader<'a> {
        Reader { data, at: 0, wide }
    }

    pub fn sub(&self, data: &'a [u8]) -> Reader<'a> {
        Reader::new(data, self.wide)
    }

    pub fn left(&self) -> usize {
        self.data.len() - self.at
    }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let out = self.data.get(self.at..).and_then(|d| d.get(..n)).ok_or("data ends early")?;
        self.at += n;
        Ok(out)
    }

    pub fn skip(&mut self, n: usize) -> Result<()> {
        self.bytes(n).map(|_| ())
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.bytes(N)?);
        Ok(out)
    }

    pub fn u8(&mut self) -> Result<u8> {
        self.array::<1>().map(|b| b[0])
    }

    pub fn bool(&mut self) -> Result<bool> {
        self.u8().map(|b| b != 0)
    }

    pub fn i32(&mut self) -> Result<i32> {
        self.array().map(i32::from_le_bytes)
    }

    pub fn u32(&mut self) -> Result<u32> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn f64(&mut self) -> Result<f64> {
        self.array().map(f64::from_le_bytes)
    }

    /// A number that has to be one: openNURBS marks "no value" with about -1.23432101234321e308.
    pub fn number(&mut self) -> Result<f64> {
        let x = self.f64()?;
        if x.is_finite() && x.abs() < 1.0e300 { Ok(x) } else { Err("a number that is not set".to_owned()) }
    }

    pub fn uuid(&mut self) -> Result<[u8; 16]> {
        self.array()
    }

    pub fn point(&mut self) -> Result<Vec3> {
        Ok(Vec3::new(self.number()?, self.number()?, self.number()?))
    }

    pub fn interval(&mut self) -> Result<[f64; 2]> {
        Ok([self.number()?, self.number()?])
    }

    /// Origin, x, y and z axes of a plane; its equation is left out.
    pub fn plane(&mut self) -> Result<[Vec3; 4]> {
        let out = [self.point()?, self.point()?, self.point()?, self.point()?];
        self.skip(32)?;
        Ok(out)
    }

    /// The number of elements of an array whose elements take `size` bytes at least.
    pub fn count(&mut self, size: usize) -> Result<usize> {
        let n = usize::try_from(self.i32()?).map_err(|_| "a negative count")?;
        if n > self.left() / size.max(1) {
            return Err("a count larger than the data".to_owned());
        }
        Ok(n)
    }

    pub fn indices(&mut self) -> Result<Vec<i32>> {
        let n = self.count(4)?;
        (0..n).map(|_| self.i32()).collect()
    }

    pub fn string(&mut self) -> Result<String> {
        let n = self.u32()? as usize;
        if n > self.left() / 2 {
            return Err("a text longer than the data".to_owned());
        }
        let units = self.bytes(2 * n)?.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c));
        let units: Vec<u16> = units.take_while(|&u| u != 0).collect();
        Ok(String::from_utf16_lossy(&units))
    }

    /// The next chunk, which has to fit in what is left.
    pub fn chunk(&mut self) -> Result<Chunk<'a>> {
        let typecode = self.u32()?;
        let value = if self.wide { u64::from_le_bytes(self.array()?) } else { u64::from(self.u32()?) };
        if typecode & SHORT != 0 {
            return Ok(Chunk { typecode, datum: value, body: &[] });
        }
        let n = usize::try_from(value).ok().filter(|&n| n <= self.left()).ok_or("a chunk is longer than the data around it")?;
        let mut body = self.bytes(n)?;
        if typecode & CRC != 0 {
            body = body.get(..n.saturating_sub(4)).filter(|_| n >= 4).ok_or("a chunk too short for its check sum")?;
        }
        Ok(Chunk { typecode, datum: value, body })
    }

    /// The next chunk, which has to be of this type.
    pub fn expect(&mut self, typecode: u32) -> Result<Reader<'a>> {
        let chunk = self.chunk()?;
        if chunk.typecode != typecode {
            return Err(format!("a chunk of type {:08X} where {typecode:08X} belongs", chunk.typecode));
        }
        Ok(self.sub(chunk.body))
    }

    /// An anonymous chunk with a long version: its major number and what follows the minor one.
    pub fn versioned(&mut self) -> Result<(i32, i32, Reader<'a>)> {
        let mut inner = self.expect(ANONYMOUS)?;
        let major = inner.i32()?;
        let minor = inner.i32()?;
        Ok((major, minor, inner))
    }

    /// The byte version that starts most class data: major and minor.
    pub fn version(&mut self) -> Result<(u8, u8)> {
        let b = self.u8()?;
        Ok((b >> 4, b & 15))
    }

    /// A serialized object: its class id and its data. `None` for no object.
    pub fn object(&mut self) -> Result<Option<([u8; 16], Reader<'a>)>> {
        let mut class = self.expect(CLASS)?;
        let id = class.expect(CLASS_ID)?.uuid()?;
        if id == [0; 16] {
            return Ok(None);
        }
        let data = class.expect(CLASS_DATA)?;
        Ok(Some((id, data)))
    }
}
