// SPDX-License-Identifier: MIT OR Apache-2.0
//! Encodes the Torno application icon into a multi-size uncompressed 32-bpp Windows ICO container.

use std::error::Error;

const ICON_SIZES: [usize; 7] = [16, 24, 32, 48, 64, 128, 256];
const BITMAP_INFO_HEADER_LEN: u32 = 40;
const ICON_DIR_HEADER_LEN: usize = 6;
const ICON_DIR_ENTRY_LEN: usize = 16;

fn build_dib(size: usize, rgba: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let row_bytes = size * 4;
    let expected = row_bytes * size;
    if rgba.len() != expected {
        return Err(format!("expected {expected} RGBA bytes for {size}x{size} icon, got {}", rgba.len()).into());
    }

    let mask_stride = size.div_ceil(32) * 4;
    let mut dib = Vec::with_capacity(BITMAP_INFO_HEADER_LEN as usize + expected + size * mask_stride);

    // BITMAPINFOHEADER (40 bytes, uncompressed BI_RGB 32-bpp)
    dib.extend_from_slice(&BITMAP_INFO_HEADER_LEN.to_le_bytes());
    dib.extend_from_slice(&(size as i32).to_le_bytes());
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&[0u8; 24]);

    // XOR colour image: bottom-to-top BGRA scanlines
    for row in rgba.chunks_exact(row_bytes).rev() {
        for &[r, g, b, a] in row.as_chunks::<4>().0 {
            dib.extend_from_slice(&[b, g, r, a]);
        }
    }

    // AND 1-bpp transparency mask: bottom-to-top, 32-bit aligned, MSB-first
    let mut mask_row = vec![0u8; mask_stride];
    for row in rgba.chunks_exact(row_bytes).rev() {
        mask_row.fill(0);
        for (x, &[_, _, _, a]) in row.as_chunks::<4>().0.iter().enumerate() {
            if a == 0
                && let Some(slot) = mask_row.get_mut(x / 8)
            {
                *slot |= 0x80u8 >> (x % 8);
            }
        }
        dib.extend_from_slice(&mask_row);
    }

    Ok(dib)
}

/// Generates a Windows `.ico` payload containing 32-bpp DIBs for every standard desktop size.
pub fn encode() -> Result<Vec<u8>, Box<dyn Error>> {
    let mut entries = Vec::with_capacity(ICON_SIZES.len());
    for size in ICON_SIZES {
        let rgba = super::app_icon::rgba(size)?;
        let dib = build_dib(size, &rgba)?;
        entries.push((size, dib));
    }

    let directory_end = ICON_DIR_HEADER_LEN + ICON_DIR_ENTRY_LEN * entries.len();
    let payload_len: usize = entries.iter().map(|(_, dib)| dib.len()).sum();
    let mut ico = Vec::with_capacity(directory_end + payload_len);

    // ICONDIR
    ico.extend_from_slice(&[0u8, 0, 1, 0]);
    ico.extend_from_slice(&(entries.len() as u16).to_le_bytes());

    // ICONDIRENTRY table
    let mut offset = directory_end;
    for (size, dib) in &entries {
        let dim = if *size == 256 { 0u8 } else { *size as u8 };
        ico.extend_from_slice(&[dim, dim, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += dib.len();
    }

    for (_, dib) in &entries {
        ico.extend_from_slice(dib);
    }

    Ok(ico)
}
