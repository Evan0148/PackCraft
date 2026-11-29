use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::io::{Read, Write};
use std::sync::OnceLock;

use super::RgbaImage;

fn crc_table() -> &'static [u32; 256] {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (n, slot) in table.iter_mut().enumerate() {
            let mut c = n as u32;
            for _ in 0..8 {
                c = if (c & 1) != 0 {
                    0xEDB8_8320u32 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *slot = c;
        }
        table
    })
}

fn compute_crc(chunk_type_and_data: &[u8]) -> u32 {
    let table = crc_table();
    let mut crc = 0xFFFF_FFFFu32;
    for &b in chunk_type_and_data {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFFu32
}

pub fn try_decode(data: &[u8]) -> Option<RgbaImage> {
    let (width, height, bit_depth, color_type) = RgbaImage::try_read_png_header(data)?;
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return None;
    }

    let compression = data[26];
    let filter_method = data[27];
    let interlace = data[28];
    if compression != 0 || filter_method != 0 || (interlace != 0 && interlace != 1) {
        return None;
    }

    let bpp_samples: usize = match color_type {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    if !matches!(bit_depth, 1 | 2 | 4 | 8 | 16) {
        return None;
    }

    let mut palette: Option<&[u8]> = None;
    let mut trns: Option<&[u8]> = None;
    let mut idat = Vec::new();

    let mut offset = 8usize;
    while offset + 12 <= data.len() {
        let len_i32 = i32::from_be_bytes(data[offset..offset + 4].try_into().ok()?);
        if len_i32 < 0 {
            return None;
        }
        let len = len_i32 as usize;
        if offset + 12 + len > data.len() {
            return None;
        }
        let chunk_type = &data[offset + 4..offset + 8];
        let payload = &data[offset + 8..offset + 8 + len];
        match chunk_type {
            b"PLTE" => palette = Some(payload),
            b"tRNS" => trns = Some(payload),
            b"IDAT" => idat.extend_from_slice(payload),
            b"IEND" => break,
            _ => {}
        }
        offset += 12 + len;
    }

    if idat.is_empty() || (color_type == 3 && palette.is_none()) {
        return None;
    }

    let mut decoder = ZlibDecoder::new(idat.as_slice());
    let mut raw = Vec::new();
    decoder.read_to_end(&mut raw).ok()?;

    let mut pixels = vec![0u8; width * height * 4];
    let bytes_per_pixel = (bpp_samples * bit_depth as usize).div_ceil(8).max(1);

    if interlace == 0 {
        decode_pass(
            &raw,
            0,
            width,
            height,
            0,
            0,
            1,
            1,
            bit_depth,
            color_type,
            bpp_samples,
            bytes_per_pixel,
            palette,
            trns,
            &mut pixels,
            width,
        )?;
    } else {
        const START_X: [usize; 7] = [0, 4, 0, 2, 0, 1, 0];
        const START_Y: [usize; 7] = [0, 0, 4, 0, 2, 0, 1];
        const STEP_X: [usize; 7] = [8, 8, 4, 4, 2, 2, 1];
        const STEP_Y: [usize; 7] = [8, 8, 8, 4, 4, 2, 2];
        let mut pos = 0usize;
        for p in 0..7 {
            if width <= START_X[p] || height <= START_Y[p] {
                continue;
            }
            let pw = (width - START_X[p] + STEP_X[p] - 1) / STEP_X[p];
            let ph = (height - START_Y[p] + STEP_Y[p] - 1) / STEP_Y[p];
            if pw == 0 || ph == 0 {
                continue;
            }
            pos = decode_pass(
                &raw,
                pos,
                pw,
                ph,
                START_X[p],
                START_Y[p],
                STEP_X[p],
                STEP_Y[p],
                bit_depth,
                color_type,
                bpp_samples,
                bytes_per_pixel,
                palette,
                trns,
                &mut pixels,
                width,
            )?;
        }
    }

    RgbaImage::from_pixels(width, height, pixels).ok()
}

#[allow(clippy::too_many_arguments)]
fn decode_pass(
    raw: &[u8],
    raw_offset: usize,
    pass_w: usize,
    pass_h: usize,
    x0: usize,
    y0: usize,
    step_x: usize,
    step_y: usize,
    bit_depth: u8,
    color_type: u8,
    samples: usize,
    bpp: usize,
    palette: Option<&[u8]>,
    trns: Option<&[u8]>,
    out_pixels: &mut [u8],
    full_width: usize,
) -> Option<usize> {
    let scanline_bytes = (pass_w * samples * bit_depth as usize).div_ceil(8);
    let needed = pass_h.checked_mul(1 + scanline_bytes)?;
    if raw_offset.checked_add(needed)? > raw.len() {
        return None;
    }

    let mut prev_row = vec![0u8; scanline_bytes];
    let mut cur_row = vec![0u8; scanline_bytes];
    let mut pos = raw_offset;

    for py in 0..pass_h {
        let filter = raw[pos];
        pos += 1;
        cur_row.copy_from_slice(&raw[pos..pos + scanline_bytes]);
        pos += scanline_bytes;

        if !unfilter_scanline(filter, &mut cur_row, &prev_row, bpp) {
            return None;
        }

        let fy = y0 + py * step_y;
        write_row_pixels(
            &cur_row,
            fy,
            x0,
            step_x,
            pass_w,
            bit_depth,
            color_type,
            palette,
            trns,
            out_pixels,
            full_width,
        );
        prev_row.copy_from_slice(&cur_row);
    }

    Some(pos)
}

fn unfilter_scanline(filter: u8, cur: &mut [u8], prev: &[u8], bpp: usize) -> bool {
    let len = cur.len();
    match filter {
        0 => true,
        1 => {
            for i in bpp..len {
                cur[i] = cur[i].wrapping_add(cur[i - bpp]);
            }
            true
        }
        2 => {
            for i in 0..len {
                cur[i] = cur[i].wrapping_add(prev[i]);
            }
            true
        }
        3 => {
            for i in 0..len {
                let left = if i >= bpp { cur[i - bpp] as u16 } else { 0 };
                let avg = ((left + prev[i] as u16) >> 1) as u8;
                cur[i] = cur[i].wrapping_add(avg);
            }
            true
        }
        4 => {
            for i in 0..len {
                let a = if i >= bpp { cur[i - bpp] as i32 } else { 0 };
                let b = prev[i] as i32;
                let c = if i >= bpp { prev[i - bpp] as i32 } else { 0 };
                cur[i] = cur[i].wrapping_add(paeth_predictor(a, b, c));
            }
            true
        }
        _ => false,
    }
}

#[inline]
fn paeth_predictor(a: i32, b: i32, c: i32) -> u8 {
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

#[allow(clippy::too_many_arguments)]
fn write_row_pixels(
    row: &[u8],
    py: usize,
    x0: usize,
    step_x: usize,
    pass_w: usize,
    bit_depth: u8,
    color_type: u8,
    palette: Option<&[u8]>,
    trns: Option<&[u8]>,
    out_pixels: &mut [u8],
    full_width: usize,
) {
    for px in 0..pass_w {
        let di = (py * full_width + (x0 + px * step_x)) * 4;
        match (color_type, bit_depth) {
            (6, 8) => {
                let si = px * 4;
                out_pixels[di..di + 4].copy_from_slice(&row[si..si + 4]);
            }
            (6, 16) => {
                let si = px * 8;
                out_pixels[di] = row[si];
                out_pixels[di + 1] = row[si + 2];
                out_pixels[di + 2] = row[si + 4];
                out_pixels[di + 3] = row[si + 6];
            }
            (2, 8) => {
                let si = px * 3;
                let (r, g, b) = (row[si], row[si + 1], row[si + 2]);
                let a = if let Some(t) = trns
                    && t.len() >= 6
                    && t[1] == r
                    && t[3] == g
                    && t[5] == b
                {
                    0
                } else {
                    255
                };
                out_pixels[di] = r;
                out_pixels[di + 1] = g;
                out_pixels[di + 2] = b;
                out_pixels[di + 3] = a;
            }
            (2, 16) => {
                let si = px * 6;
                let a = if let Some(t) = trns
                    && t.len() >= 6
                    && t[0..6] == row[si..si + 6]
                {
                    0
                } else {
                    255
                };
                out_pixels[di] = row[si];
                out_pixels[di + 1] = row[si + 2];
                out_pixels[di + 2] = row[si + 4];
                out_pixels[di + 3] = a;
            }
            (4, 8) => {
                let si = px * 2;
                let g = row[si];
                out_pixels[di] = g;
                out_pixels[di + 1] = g;
                out_pixels[di + 2] = g;
                out_pixels[di + 3] = row[si + 1];
            }
            (4, 16) => {
                let si = px * 4;
                let g = row[si];
                out_pixels[di] = g;
                out_pixels[di + 1] = g;
                out_pixels[di + 2] = g;
                out_pixels[di + 3] = row[si + 2];
            }
            (3, _) => {
                let idx = read_sample(row, px, bit_depth);
                let p_off = idx * 3;
                if let Some(pal) = palette
                    && p_off + 2 < pal.len()
                {
                    out_pixels[di] = pal[p_off];
                    out_pixels[di + 1] = pal[p_off + 1];
                    out_pixels[di + 2] = pal[p_off + 2];
                }
                out_pixels[di + 3] = trns.and_then(|t| t.get(idx).copied()).unwrap_or(255);
            }
            (0, _) => {
                let sample = read_sample(row, px, bit_depth);
                let val = if bit_depth == 16 {
                    row[px * 2]
                } else {
                    scale_gray_sample(sample, bit_depth)
                };
                let a = if let Some(t) = trns
                    && t.len() >= 2
                    && bit_depth <= 8
                    && sample == t[1] as usize
                {
                    0
                } else {
                    255
                };
                out_pixels[di] = val;
                out_pixels[di + 1] = val;
                out_pixels[di + 2] = val;
                out_pixels[di + 3] = a;
            }
            _ => {}
        }
    }
}

fn read_sample(row: &[u8], px: usize, bit_depth: u8) -> usize {
    match bit_depth {
        8 => row[px] as usize,
        4 => ((row[px >> 1] >> ((1 - (px & 1)) * 4)) & 0x0F) as usize,
        2 => ((row[px >> 2] >> ((3 - (px & 3)) * 2)) & 0x03) as usize,
        1 => ((row[px >> 3] >> (7 - (px & 7))) & 0x01) as usize,
        _ => 0,
    }
}

fn scale_gray_sample(v: usize, bit_depth: u8) -> u8 {
    match bit_depth {
        8 => v as u8,
        4 => (v * 17) as u8,
        2 => (v * 85) as u8,
        1 => if v != 0 { 255 } else { 0 },
        _ => v as u8,
    }
}

pub fn encode(img: &RgbaImage, prefer_rgb_if_opaque: bool) -> Vec<u8> {
    let use_rgb = prefer_rgb_if_opaque && img.is_all_opaque();
    let color_type: u8 = if use_rgb { 2 } else { 6 };
    let bpp = if use_rgb { 3 } else { 4 };
    let row_bytes = img.width * bpp;

    let mut out = Vec::with_capacity(64 + row_bytes * img.height);
    out.extend_from_slice(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&(img.width as u32).to_be_bytes());
    ihdr[4..8].copy_from_slice(&(img.height as u32).to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = color_type;
    write_chunk(&mut out, b"IHDR", &ihdr);

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    let mut filtered = vec![0u8; 1 + row_bytes];
    filtered[0] = 1; // Sub filter
    for y in 0..img.height {
        let row_off = y * img.width * 4;
        if use_rgb {
            for x in 0..img.width {
                let si = row_off + x * 4;
                let di = 1 + x * 3;
                for c in 0..3 {
                    let cur = img.pixels[si + c];
                    let left = if x > 0 { img.pixels[si - 4 + c] } else { 0 };
                    filtered[di + c] = cur.wrapping_sub(left);
                }
            }
        } else {
            for i in 0..row_bytes {
                let cur = img.pixels[row_off + i];
                let left = if i >= 4 { img.pixels[row_off + i - 4] } else { 0 };
                filtered[1 + i] = cur.wrapping_sub(left);
            }
        }
        let _ = encoder.write_all(&filtered);
    }
    let idat = encoder.finish().unwrap_or_default();
    write_chunk(&mut out, b"IDAT", &idat);
    write_chunk(&mut out, b"IEND", &[]);
    out
}

fn write_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let crc = compute_crc(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}
