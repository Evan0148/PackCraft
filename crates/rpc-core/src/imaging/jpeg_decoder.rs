use std::collections::HashMap;
use std::sync::OnceLock;

use super::rgba_image::clamp_byte;
use super::RgbaImage;

const ZIG_ZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27,
    20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58,
    59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

fn cos_table() -> &'static [[f64; 8]; 8] {
    static COS: OnceLock<[[f64; 8]; 8]> = OnceLock::new();
    COS.get_or_init(|| {
        let mut t = [[0.0f64; 8]; 8];
        for u in 0..8 {
            let scale = if u == 0 { 1.0 / 8.0f64.sqrt() } else { 0.5 };
            for x in 0..8 {
                t[x][u] = scale * ((2.0 * x as f64 + 1.0) * u as f64 * std::f64::consts::PI / 16.0).cos();
            }
        }
        t
    })
}

pub fn try_read_dimensions(data: &[u8]) -> Option<(usize, usize)> {
    if !RgbaImage::has_jpeg_signature(data) {
        return None;
    }
    let mut pos = 2usize;
    while pos + 4 < data.len() {
        if data[pos] != 0xFF {
            pos += 1;
            continue;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;
        if marker == 0xD8 || marker == 0xD9 || marker == 0x00 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        if pos + 2 > data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes(data[pos..pos + 2].try_into().ok()?) as usize;
        if matches!(marker, 0xC0..=0xC3) && pos + 7 <= data.len() {
            let height = u16::from_be_bytes(data[pos + 3..pos + 5].try_into().ok()?) as usize;
            let width = u16::from_be_bytes(data[pos + 5..pos + 7].try_into().ok()?) as usize;
            if width > 0 && height > 0 {
                return Some((width, height));
            }
            return None;
        }
        if marker == 0xDA {
            break;
        }
        pos += seg_len;
    }
    None
}

#[derive(Default)]
struct HuffmanTable {
    map: HashMap<(u8, u32), u8>,
    max_bits: u8,
}

impl HuffmanTable {
    fn build(&mut self, counts: &[u8], symbols: &[u8]) {
        self.map.clear();
        let mut code = 0u32;
        let mut sym_idx = 0usize;
        self.max_bits = 0;
        for len in 1..=16u8 {
            let c = counts[(len - 1) as usize];
            if c > 0 {
                self.max_bits = len;
            }
            for _ in 0..c {
                if sym_idx >= symbols.len() {
                    break;
                }
                self.map.insert((len, code), symbols[sym_idx]);
                sym_idx += 1;
                code += 1;
            }
            code <<= 1;
        }
    }
}

struct ComponentInfo {
    id: u8,
    h: usize,
    v: usize,
    quant_id: usize,
    dc_table_id: usize,
    ac_table_id: usize,
    dc_pred: i32,
    stride: usize,
    pixels: Vec<i32>,
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u8,
    bit_count: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8], start_pos: usize) -> Self {
        Self {
            data,
            pos: start_pos,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    fn align_byte(&mut self) {
        self.bit_count = 0;
    }

    fn try_read_bit(&mut self) -> Option<u32> {
        loop {
            if self.bit_count == 0 {
                if self.pos >= self.data.len() {
                    return None;
                }
                let b = self.data[self.pos];
                self.pos += 1;
                if b == 0xFF {
                    if self.pos >= self.data.len() {
                        return None;
                    }
                    let next = self.data[self.pos];
                    if next == 0x00 {
                        self.pos += 1;
                    } else if (0xD0..=0xD7).contains(&next) {
                        self.pos += 1;
                        continue;
                    } else {
                        return None;
                    }
                }
                self.bit_buf = b;
                self.bit_count = 8;
            }
            self.bit_count -= 1;
            return Some(((self.bit_buf >> self.bit_count) & 1) as u32);
        }
    }

    fn try_read_bits(&mut self, count: u8) -> Option<i32> {
        let mut value = 0i32;
        for _ in 0..count {
            let b = self.try_read_bit()?;
            value = (value << 1) | (b as i32);
        }
        Some(value)
    }

    fn skip_restart_marker_if_present(&mut self) {
        self.align_byte();
        if self.pos + 1 < self.data.len()
            && self.data[self.pos] == 0xFF
            && (0xD0..=0xD7).contains(&self.data[self.pos + 1])
        {
            self.pos += 2;
        }
    }

    fn try_decode_huffman(&mut self, table: &HuffmanTable) -> Option<u8> {
        let mut code = 0u32;
        for len in 1..=table.max_bits {
            let b = self.try_read_bit()?;
            code = (code << 1) | b;
            if let Some(&sym) = table.map.get(&(len, code)) {
                return Some(sym);
            }
        }
        None
    }
}

fn receive_extend(br: &mut BitReader<'_>, s: u8) -> i32 {
    if s == 0 {
        return 0;
    }
    let Some(v) = br.try_read_bits(s) else {
        return 0;
    };
    let vt = 1i32 << (s - 1);
    if v < vt { v - (1i32 << s) + 1 } else { v }
}

pub fn try_decode(data: &[u8]) -> Option<RgbaImage> {
    if !RgbaImage::has_jpeg_signature(data) {
        return None;
    }
    let mut quant_tables: [Option<[i32; 64]>; 4] = [None, None, None, None];
    let mut dc_tables: [Option<HuffmanTable>; 4] = [None, None, None, None];
    let mut ac_tables: [Option<HuffmanTable>; 4] = [None, None, None, None];
    let mut components: Option<Vec<ComponentInfo>> = None;
    let (mut width, mut height, mut restart_interval) = (0usize, 0usize, 0usize);

    let mut pos = 2usize;
    while pos + 1 < data.len() {
        if data[pos] != 0xFF {
            pos += 1;
            continue;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;
        if marker == 0xD9 {
            break;
        }
        if marker == 0xD8 || marker == 0x00 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        if pos + 2 > data.len() {
            return None;
        }
        let seg_len = u16::from_be_bytes(data[pos..pos + 2].try_into().ok()?) as usize;
        if seg_len < 2 || pos + seg_len > data.len() {
            return None;
        }
        let payload = &data[pos + 2..pos + seg_len];
        pos += seg_len;

        match marker {
            0xDB => {
                let mut p = 0usize;
                while p < payload.len() {
                    let info = payload[p];
                    p += 1;
                    let prec = info >> 4;
                    let id = (info & 0x0F) as usize;
                    if id >= 4 {
                        return None;
                    }
                    let mut tbl = [0i32; 64];
                    if prec == 0 {
                        if p + 64 > payload.len() {
                            return None;
                        }
                        for i in 0..64 {
                            tbl[ZIG_ZAG[i]] = payload[p] as i32;
                            p += 1;
                        }
                    } else {
                        if p + 128 > payload.len() {
                            return None;
                        }
                        for i in 0..64 {
                            tbl[ZIG_ZAG[i]] =
                                u16::from_be_bytes(payload[p..p + 2].try_into().ok()?) as i32;
                            p += 2;
                        }
                    }
                    quant_tables[id] = Some(tbl);
                }
            }
            0xC4 => {
                let mut p = 0usize;
                while p < payload.len() {
                    let info = payload[p];
                    p += 1;
                    let tc = (info >> 4) & 0x0F;
                    let th = (info & 0x0F) as usize;
                    if th >= 4 || p + 16 > payload.len() {
                        return None;
                    }
                    let counts = &payload[p..p + 16];
                    p += 16;
                    let total: usize = counts.iter().map(|&c| c as usize).sum();
                    if p + total > payload.len() {
                        return None;
                    }
                    let syms = &payload[p..p + total];
                    p += total;
                    let mut h = HuffmanTable::default();
                    h.build(counts, syms);
                    if tc == 0 {
                        dc_tables[th] = Some(h);
                    } else {
                        ac_tables[th] = Some(h);
                    }
                }
            }
            0xC0 | 0xC1 => {
                if payload.len() < 6 || payload[0] != 8 {
                    return None;
                }
                height = u16::from_be_bytes(payload[1..3].try_into().ok()?) as usize;
                width = u16::from_be_bytes(payload[3..5].try_into().ok()?) as usize;
                let num_comp = payload[5] as usize;
                if (num_comp != 1 && num_comp != 3) || payload.len() < 6 + num_comp * 3 {
                    return None;
                }
                let mut comps = Vec::with_capacity(num_comp);
                for i in 0..num_comp {
                    let cid = payload[6 + i * 3];
                    let hv = payload[6 + i * 3 + 1];
                    let qt = payload[6 + i * 3 + 2] as usize;
                    comps.push(ComponentInfo {
                        id: cid,
                        h: ((hv >> 4) & 0x0F) as usize,
                        v: (hv & 0x0F) as usize,
                        quant_id: qt,
                        dc_table_id: 0,
                        ac_table_id: 0,
                        dc_pred: 0,
                        stride: 0,
                        pixels: Vec::new(),
                    });
                }
                components = Some(comps);
            }
            0xC2 => return None, // Progressive JPEG explicitly unsupported
            0xDD => {
                if payload.len() >= 2 {
                    restart_interval = u16::from_be_bytes(payload[0..2].try_into().ok()?) as usize;
                }
            }
            0xDA => {
                let mut comps = components?;
                if width == 0 || height == 0 {
                    return None;
                }
                let ns = payload[0] as usize;
                if ns != comps.len() || payload.len() < 1 + ns * 2 + 3 {
                    return None;
                }
                for i in 0..ns {
                    let cid = payload[1 + i * 2];
                    let tdta = payload[2 + i * 2];
                    let comp = comps.iter_mut().find(|c| c.id == cid)?;
                    comp.dc_table_id = ((tdta >> 4) & 0x0F) as usize;
                    comp.ac_table_id = (tdta & 0x0F) as usize;
                }
                return decode_scan(
                    data,
                    pos,
                    width,
                    height,
                    &mut comps,
                    &quant_tables,
                    &dc_tables,
                    &ac_tables,
                    restart_interval,
                );
            }
            _ => {}
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn decode_scan(
    data: &[u8],
    scan_start: usize,
    width: usize,
    height: usize,
    components: &mut [ComponentInfo],
    quant_tables: &[Option<[i32; 64]>; 4],
    dc_tables: &[Option<HuffmanTable>; 4],
    ac_tables: &[Option<HuffmanTable>; 4],
    restart_interval: usize,
) -> Option<RgbaImage> {
    let max_h = components.iter().map(|c| c.h).max().unwrap_or(0);
    let max_v = components.iter().map(|c| c.v).max().unwrap_or(0);
    if max_h == 0 || max_v == 0 {
        return None;
    }

    let mcu_w = max_h * 8;
    let mcu_h = max_v * 8;
    let mcu_cols = width.div_ceil(mcu_w);
    let mcu_rows = height.div_ceil(mcu_h);

    let buf_w = mcu_cols * max_h * 8;
    let buf_h = mcu_rows * max_v * 8;
    for comp in components.iter_mut() {
        comp.stride = buf_w;
        comp.pixels = vec![0i32; buf_w * buf_h];
    }

    let cos = cos_table();
    let mut reader = BitReader::new(data, scan_start);
    let mut block = [0i32; 64];
    let mut tmp = [0.0f64; 64];
    let mut mcu_count = 0usize;

    for my in 0..mcu_rows {
        for mx in 0..mcu_cols {
            if restart_interval > 0 && mcu_count > 0 && mcu_count % restart_interval == 0 {
                reader.skip_restart_marker_if_present();
                for c in components.iter_mut() {
                    c.dc_pred = 0;
                }
            }
            mcu_count += 1;

            for comp in components.iter_mut() {
                let qt = quant_tables.get(comp.quant_id)?.as_ref()?;
                let dc_tbl = dc_tables.get(comp.dc_table_id)?.as_ref()?;
                let ac_tbl = ac_tables.get(comp.ac_table_id)?.as_ref()?;

                for v in 0..comp.v {
                    for h in 0..comp.h {
                        block.fill(0);
                        let s = reader.try_decode_huffman(dc_tbl)?;
                        comp.dc_pred += receive_extend(&mut reader, s & 0x0F);
                        block[0] = comp.dc_pred;

                        let mut k = 1usize;
                        while k < 64 {
                            let rs = reader.try_decode_huffman(ac_tbl)?;
                            if rs == 0 {
                                break;
                            }
                            let r = ((rs >> 4) & 0x0F) as usize;
                            let s_len = rs & 0x0F;
                            if s_len == 0 {
                                if r == 15 {
                                    k += 16;
                                    continue;
                                }
                                break;
                            }
                            k += r;
                            if k >= 64 {
                                break;
                            }
                            block[ZIG_ZAG[k]] = receive_extend(&mut reader, s_len);
                            k += 1;
                        }

                        for row in 0..8 {
                            let r_off = row * 8;
                            for u in 0..8 {
                                let mut sum = 0.0;
                                for col in 0..8 {
                                    sum += (block[r_off + col] * qt[r_off + col]) as f64
                                        * cos[u][col];
                                }
                                tmp[r_off + u] = sum;
                            }
                        }

                        let bx = (mx * comp.h + h) * 8;
                        let by = (my * comp.V_or_v() + v) * 8;
                        for py in 0..8 {
                            for px in 0..8 {
                                let mut sum = 0.0;
                                for row in 0..8 {
                                    sum += tmp[row * 8 + px] * cos[py][row];
                                }
                                let sample = (sum.round() as i32 + 128).clamp(0, 255);
                                comp.pixels[(by + py) * comp.stride + bx + px] = sample;
                            }
                        }
                    }
                }
            }
        }
    }

    let mut out_img = RgbaImage::new(width, height).ok()?;
    if components.len() == 1 {
        let y_comp = &components[0];
        for y in 0..height {
            for x in 0..width {
                let g = y_comp.pixels[y * y_comp.stride + x] as u8;
                out_img.set_pixel(x, y, g, g, g, 255);
            }
        }
    } else {
        let (cy, ccb, ccr) = (&components[0], &components[1], &components[2]);
        for y in 0..height {
            let y_cb = (y * ccb.v) / max_v;
            let y_cr = (y * ccr.v) / max_v;
            let y_y = (y * cy.v) / max_v;
            for x in 0..width {
                let x_cb = (x * ccb.h) / max_h;
                let x_cr = (x * ccr.h) / max_h;
                let x_y = (x * cy.h) / max_h;
                let yv = cy.pixels[y_y * cy.stride + x_y] as f64;
                let cb = ccb.pixels[y_cb * ccb.stride + x_cb] as f64 - 128.0;
                let cr = ccr.pixels[y_cr * ccr.stride + x_cr] as f64 - 128.0;
                let r = clamp_byte(yv + 1.402 * cr);
                let g = clamp_byte(yv - 0.344136 * cb - 0.714136 * cr);
                let b = clamp_byte(yv + 1.772 * cb);
                out_img.set_pixel(x, y, r, g, b, 255);
            }
        }
    }
    Some(out_img)
}

impl ComponentInfo {
    #[allow(non_snake_case)]
    #[inline]
    fn V_or_v(&self) -> usize {
        self.v
    }
}
