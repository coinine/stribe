//! `icon`: Apple `CgBI` crushed PNG to standard RGBA PNG normalizer.
//!
//! Single responsibility: detect Apple's proprietary `CgBI` PNG variant found in iOS `.ipa`
//! bundles and convert it to a standards-compliant RGBA PNG while passing normal PNGs unchanged.

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::ZlibEncoder;
use std::io::{Read, Write};
use stribe_core::{DomainError, DomainResult};

const PNG_SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
const MAX_DIMENSION: u32 = 16_384;
const MAX_DECOMPRESSED_BYTES: usize = 64 * 1024 * 1024;

struct RawChunk<'a> {
    chunk_type: [u8; 4],
    data: &'a [u8],
}

/// Normalize an Apple `CgBI` PNG into a standard RGBA PNG; standard PNGs pass through unchanged.
pub fn normalize_apple_png(input: &[u8]) -> DomainResult<Vec<u8>> {
    if input.len() < PNG_SIGNATURE.len() || input[..8] != PNG_SIGNATURE {
        return Ok(input.to_vec());
    }

    let chunks = parse_chunks(input)?;
    let has_cgbi = chunks.iter().any(|c| &c.chunk_type == b"CgBI");
    if !has_cgbi {
        return Ok(input.to_vec());
    }

    let ihdr = chunks
        .iter()
        .find(|c| &c.chunk_type == b"IHDR")
        .ok_or_else(|| {
            DomainError::package_parse(
                "Malformed Apple PNG: missing IHDR chunk.",
                "Ensure the IPA icon asset is a valid PNG file.",
            )
        })?;

    if ihdr.data.len() < 13 {
        return Err(DomainError::package_parse(
            "Malformed Apple PNG: truncated IHDR chunk.",
            "Ensure the IPA icon asset is a valid PNG file.",
        ));
    }

    let width = u32::from_be_bytes([ihdr.data[0], ihdr.data[1], ihdr.data[2], ihdr.data[3]]);
    let height = u32::from_be_bytes([ihdr.data[4], ihdr.data[5], ihdr.data[6], ihdr.data[7]]);
    let bit_depth = ihdr.data[8];
    let color_type = ihdr.data[9];
    let interlace = ihdr.data[12];

    if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(DomainError::package_parse(
            format!("Invalid Apple PNG dimensions: {width}x{height}."),
            "Icon PNG dimensions must be between 1 and 16384 pixels.",
        ));
    }

    let mut compressed_idat = Vec::new();
    for chunk in &chunks {
        if &chunk.chunk_type == b"IDAT" {
            compressed_idat.extend_from_slice(chunk.data);
        }
    }

    if compressed_idat.is_empty() {
        return Err(DomainError::package_parse(
            "Malformed Apple PNG: missing IDAT image data.",
            "Ensure the IPA icon asset is not truncated.",
        ));
    }

    // Apple CgBI compresses IDAT using raw deflate (without zlib header/checksum).
    let mut decoder = DeflateDecoder::new(compressed_idat.as_slice());
    let mut raw_scanlines = Vec::new();
    (&mut decoder)
        .take((MAX_DECOMPRESSED_BYTES + 1) as u64)
        .read_to_end(&mut raw_scanlines)
        .map_err(|e| {
            DomainError::package_parse(
                format!("Failed to inflate Apple CgBI IDAT stream: {e}"),
                "The embedded iOS icon PNG could not be decompressed.",
            )
        })?;

    if raw_scanlines.len() > MAX_DECOMPRESSED_BYTES {
        return Err(DomainError::package_parse(
            "Apple PNG decompressed image exceeds safety limit.",
            "Icon dimensions or payload are unexpectedly large.",
        ));
    }

    let normalized_scanlines =
        if interlace == 0 && bit_depth == 8 && (color_type == 6 || color_type == 2) {
            convert_bgra_scanlines(&raw_scanlines, width as usize, height as usize, color_type)?
        } else {
            raw_scanlines
        };

    // Re-compress with standard zlib framing required by standard PNG decoders.
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&normalized_scanlines).map_err(|e| {
        DomainError::package_parse(
            format!("Failed to re-compress PNG IDAT stream: {e}"),
            "Internal PNG re-encoding error.",
        )
    })?;
    let standard_idat = encoder.finish().map_err(|e| {
        DomainError::package_parse(
            format!("Failed to finalize PNG IDAT stream: {e}"),
            "Internal PNG re-encoding error.",
        )
    })?;

    // Rebuild standard PNG: signature + IHDR + preserved ancillary chunks + IDAT + IEND.
    let mut out = Vec::with_capacity(input.len() + 64);
    out.extend_from_slice(&PNG_SIGNATURE);
    write_chunk(&mut out, b"IHDR", ihdr.data);

    for chunk in &chunks {
        match &chunk.chunk_type {
            // Strip Apple proprietary chunks and re-emitted structural chunks.
            b"CgBI" | b"iDOT" | b"IHDR" | b"IDAT" | b"IEND" => continue,
            ct => write_chunk(&mut out, ct, chunk.data),
        }
    }

    write_chunk(&mut out, b"IDAT", &standard_idat);
    write_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn parse_chunks(data: &[u8]) -> DomainResult<Vec<RawChunk<'_>>> {
    let mut chunks = Vec::new();
    let mut offset = PNG_SIGNATURE.len();

    while offset < data.len() {
        if offset + 12 > data.len() {
            return Err(DomainError::package_parse(
                "Malformed PNG: truncated chunk header.",
                "Ensure the icon PNG is complete.",
            ));
        }

        let length = u32::from_be_bytes([
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ]) as usize;
        let chunk_type = [
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ];
        let payload_start = offset + 8;
        let payload_end = payload_start
            .checked_add(length)
            .and_then(|end| end.checked_add(4))
            .ok_or_else(|| {
                DomainError::package_parse(
                    "Malformed PNG: chunk length overflow.",
                    "Ensure the icon PNG is not corrupted.",
                )
            })?;

        if payload_end > data.len() {
            return Err(DomainError::package_parse(
                "Malformed PNG: chunk payload extends past end of file.",
                "Ensure the icon PNG is complete.",
            ));
        }

        chunks.push(RawChunk {
            chunk_type,
            data: &data[payload_start..payload_start + length],
        });
        offset = payload_end;

        if &chunk_type == b"IEND" {
            break;
        }
    }

    Ok(chunks)
}

/// Unfilter PNG scanlines (filters 0..=4), swap BGRA->RGBA (un-premultiplying alpha), and re-emit filter 0 rows.
fn convert_bgra_scanlines(
    raw: &[u8],
    width: usize,
    height: usize,
    color_type: u8,
) -> DomainResult<Vec<u8>> {
    let bpp = if color_type == 6 { 4 } else { 3 };
    let stride = width.checked_mul(bpp).ok_or_else(|| {
        DomainError::package_parse("PNG row stride overflow.", "Invalid icon width.")
    })?;
    let row_len = stride + 1;
    let expected = row_len.checked_mul(height).ok_or_else(|| {
        DomainError::package_parse("PNG image size overflow.", "Invalid icon size.")
    })?;

    if raw.len() < expected {
        return Err(DomainError::package_parse(
            format!(
                "Malformed Apple PNG: expected {expected} inflated bytes, got {}.",
                raw.len()
            ),
            "The embedded icon data appears truncated.",
        ));
    }

    let mut prev_row = vec![0u8; stride];
    let mut curr_row = vec![0u8; stride];
    let mut out = Vec::with_capacity(expected);

    for y in 0..height {
        let row_start = y * row_len;
        let filter = raw[row_start];
        let src = &raw[row_start + 1..row_start + 1 + stride];

        match filter {
            0 => curr_row.copy_from_slice(src),
            1 => {
                for x in 0..stride {
                    let a = if x >= bpp { curr_row[x - bpp] } else { 0 };
                    curr_row[x] = src[x].wrapping_add(a);
                }
            }
            2 => {
                for x in 0..stride {
                    curr_row[x] = src[x].wrapping_add(prev_row[x]);
                }
            }
            3 => {
                for x in 0..stride {
                    let a = if x >= bpp { curr_row[x - bpp] } else { 0 };
                    let b = prev_row[x];
                    let avg = ((u16::from(a) + u16::from(b)) / 2) as u8;
                    curr_row[x] = src[x].wrapping_add(avg);
                }
            }
            4 => {
                for x in 0..stride {
                    let a = if x >= bpp { curr_row[x - bpp] } else { 0 };
                    let b = prev_row[x];
                    let c = if x >= bpp { prev_row[x - bpp] } else { 0 };
                    curr_row[x] = src[x].wrapping_add(paeth_predictor(a, b, c));
                }
            }
            other => {
                return Err(DomainError::package_parse(
                    format!("Unsupported PNG scanline filter type {other}."),
                    "Ensure the IPA icon PNG uses standard PNG filters 0..=4.",
                ));
            }
        }

        // Write unfiltered scanline (filter type 0) after channel swap & alpha un-premultiplication.
        out.push(0);
        if bpp == 4 {
            for px in curr_row.chunks_exact(4) {
                let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
                match a {
                    0 => out.extend_from_slice(&[0, 0, 0, 0]),
                    255 => out.extend_from_slice(&[r, g, b, 255]),
                    alpha => {
                        out.push(unpremultiply(r, alpha));
                        out.push(unpremultiply(g, alpha));
                        out.push(unpremultiply(b, alpha));
                        out.push(alpha);
                    }
                }
            }
        } else {
            for px in curr_row.chunks_exact(3) {
                out.extend_from_slice(&[px[2], px[1], px[0]]);
            }
        }

        prev_row.copy_from_slice(&curr_row);
    }

    Ok(out)
}

#[inline]
fn unpremultiply(channel: u8, alpha: u8) -> u8 {
    let a = u32::from(alpha);
    let val = (u32::from(channel) * 255 + (a / 2)) / a;
    val.min(255) as u8
}

#[inline]
fn paeth_predictor(a: u8, b: u8, c: u8) -> u8 {
    let ai = i32::from(a);
    let bi = i32::from(b);
    let ci = i32::from(c);
    let p = ai + bi - ci;
    let pa = (p - ai).abs();
    let pb = (p - bi).abs();
    let pc = (p - ci).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Append a valid PNG chunk (length + type + data + CRC32) to `out`.
pub(crate) fn write_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);

    let mut hasher = crc32fast::Hasher::new();
    hasher.update(chunk_type);
    hasher.update(data);
    out.extend_from_slice(&hasher.finalize().to_be_bytes());
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use super::*;
    use flate2::write::DeflateEncoder;

    /// Build a synthetic standard 2x2 RGBA PNG for tests.
    pub fn build_standard_png(rgba_pixels: &[u8], width: u32, height: u32) -> Vec<u8> {
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA, non-interlaced

        let stride = (width as usize) * 4;
        let mut raw = Vec::with_capacity((height as usize) * (stride + 1));
        for y in 0..height as usize {
            raw.push(0);
            raw.extend_from_slice(&rgba_pixels[y * stride..(y + 1) * stride]);
        }

        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&raw).unwrap();
        let idat = enc.finish().unwrap();

        let mut out = Vec::new();
        out.extend_from_slice(&PNG_SIGNATURE);
        write_chunk(&mut out, b"IHDR", &ihdr);
        write_chunk(&mut out, b"IDAT", &idat);
        write_chunk(&mut out, b"IEND", &[]);
        out
    }

    /// Build a synthetic Apple `CgBI` crushed PNG from RGBA pixels, applying specified filter types per row.
    pub fn build_cgbi_png(
        rgba_pixels: &[u8],
        width: u32,
        height: u32,
        row_filters: &[u8],
    ) -> Vec<u8> {
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

        let stride = (width as usize) * 4;
        let mut bgra_rows: Vec<Vec<u8>> = Vec::with_capacity(height as usize);
        for y in 0..height as usize {
            let mut row = Vec::with_capacity(stride);
            for px in rgba_pixels[y * stride..(y + 1) * stride].chunks_exact(4) {
                let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
                let premul =
                    |c: u8, a: u8| -> u8 { ((u16::from(c) * u16::from(a) + 127) / 255) as u8 };
                row.extend_from_slice(&[premul(b, a), premul(g, a), premul(r, a), a]);
            }
            bgra_rows.push(row);
        }

        let bpp = 4usize;
        let zero_row = vec![0u8; stride];
        let mut filtered = Vec::new();
        for (y, row) in bgra_rows.iter().enumerate() {
            let prev = if y == 0 { &zero_row } else { &bgra_rows[y - 1] };
            let filter = row_filters.get(y).copied().unwrap_or(0);
            filtered.push(filter);
            for x in 0..stride {
                let a = if x >= bpp { row[x - bpp] } else { 0 };
                let b = prev[x];
                let c = if x >= bpp { prev[x - bpp] } else { 0 };
                let encoded = match filter {
                    0 => row[x],
                    1 => row[x].wrapping_sub(a),
                    2 => row[x].wrapping_sub(b),
                    3 => row[x].wrapping_sub(((u16::from(a) + u16::from(b)) / 2) as u8),
                    4 => row[x].wrapping_sub(paeth_predictor(a, b, c)),
                    _ => unreachable!(),
                };
                filtered.push(encoded);
            }
        }

        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&filtered).unwrap();
        let raw_idat = enc.finish().unwrap();

        let mut out = Vec::new();
        out.extend_from_slice(&PNG_SIGNATURE);
        write_chunk(&mut out, b"CgBI", &[0x50, 0x00, 0x20, 0x06]);
        write_chunk(&mut out, b"IHDR", &ihdr);
        write_chunk(&mut out, b"iDOT", &[0x00, 0x00, 0x00, 0x02]);
        // Split IDAT across two chunks to verify concatenation works properly.
        let mid = raw_idat.len() / 2;
        write_chunk(&mut out, b"IDAT", &raw_idat[..mid]);
        write_chunk(&mut out, b"IDAT", &raw_idat[mid..]);
        write_chunk(&mut out, b"IEND", &[]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::test_helpers::*;
    use super::*;
    use flate2::read::ZlibDecoder;

    #[test]
    fn passes_standard_png_unchanged() {
        let pixels = [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 128, 255, 255, 0, 0,
        ];
        let std_png = build_standard_png(&pixels, 2, 2);
        let out = normalize_apple_png(&std_png).expect("standard png should succeed");
        assert_eq!(out, std_png);
    }

    #[test]
    fn converts_cgbi_png_across_all_filters_and_verifies_crcs() {
        // 2x5 image testing filter 0, 1, 2, 3, 4 and opaque + semi-transparent + transparent pixels
        let rgba: Vec<u8> = vec![
            // row 0 (filter 0): red opaque, blue 50%
            220, 40, 20, 255, 10, 80, 200, 128,
            // row 1 (filter 1): green opaque, fully transparent
            30, 200, 60, 255, 0, 0, 0, 0,
            // row 2 (filter 2): orange opaque, semi-transparent purple
            240, 120, 20, 255, 160, 40, 200, 200, // row 3 (filter 3): white, gray
            255, 255, 255, 255, 100, 100, 100, 255, // row 4 (filter 4): teal, gold
            20, 180, 170, 255, 250, 210, 30, 255,
        ];
        let cgbi = build_cgbi_png(&rgba, 2, 5, &[0, 1, 2, 3, 4]);
        let normalized = normalize_apple_png(&cgbi).expect("cgbi conversion should succeed");

        let chunks = parse_chunks(&normalized).expect("valid standard png chunks");
        assert!(!chunks.iter().any(|c| &c.chunk_type == b"CgBI"));
        assert!(!chunks.iter().any(|c| &c.chunk_type == b"iDOT"));
        assert_eq!(&chunks[0].chunk_type, b"IHDR");
        assert_eq!(&chunks.last().unwrap().chunk_type, b"IEND");

        // Verify every chunk CRC is valid.
        let mut offset = PNG_SIGNATURE.len();
        while offset < normalized.len() {
            let len =
                u32::from_be_bytes(normalized[offset..offset + 4].try_into().unwrap()) as usize;
            let type_and_data = &normalized[offset + 4..offset + 8 + len];
            let stored_crc = u32::from_be_bytes(
                normalized[offset + 8 + len..offset + 12 + len]
                    .try_into()
                    .unwrap(),
            );
            let mut hasher = crc32fast::Hasher::new();
            hasher.update(type_and_data);
            assert_eq!(stored_crc, hasher.finalize());
            offset += 12 + len;
        }

        // Inflate standard zlib IDAT and verify RGBA pixels match within +-2 rounding tolerance for semi-transparent alpha.
        let idat = chunks.iter().find(|c| &c.chunk_type == b"IDAT").unwrap();
        let mut zdec = ZlibDecoder::new(idat.data);
        let mut inflated = Vec::new();
        zdec.read_to_end(&mut inflated).unwrap();
        assert_eq!(inflated.len(), 5 * (1 + 2 * 4));

        for y in 0..5 {
            assert_eq!(inflated[y * 9], 0);
            let row = &inflated[y * 9 + 1..y * 9 + 9];
            let expected = &rgba[y * 8..(y + 1) * 8];
            for (got, exp) in row.iter().zip(expected.iter()) {
                assert!(
                    got.abs_diff(*exp) <= 2,
                    "pixel mismatch at row {y}: got {got}, expected {exp}"
                );
            }
        }
    }
}
