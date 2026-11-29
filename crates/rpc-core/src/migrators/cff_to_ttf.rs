use std::collections::HashMap;

use ttf_parser::{Face, GlyphId, OutlineBuilder};

const SFNT_TRUETYPE: u32 = 0x0001_0000;
const SFNT_CFF: u32 = 0x4F54_544F;

/// 把 CFF/OpenType 字体（OTTO）转换为 TrueType（glyf）字体。
/// 1.21.9+ 的新字体引擎只接受 glyf，CFF 会被拒绝。
pub fn convert_cff_to_ttf(data: &[u8]) -> Result<Vec<u8>, String> {
    let face = Face::parse(data, 0).map_err(|e| format!("字体解析失败: {e}"))?;
    if face.tables().cff.is_none() {
        return Err("不是 CFF/OTF 字体".to_string());
    }
    let num_glyphs = face.number_of_glyphs();
    let tables = read_sfnt_tables(data)?;

    let mut glyf = Vec::new();
    let mut loca: Vec<u32> = Vec::with_capacity(num_glyphs as usize + 1);
    let mut max_points = 0usize;
    let mut max_contours = 0usize;

    for gid in 0..num_glyphs {
        let mut outline = GlyphOutline::new(1.0);
        face.outline_glyph(GlyphId(gid), &mut outline);
        loca.push(glyf.len() as u32);
        if let Some(encoded) = outline.encode() {
            max_points = max_points.max(encoded.points);
            max_contours = max_contours.max(encoded.contours);
            glyf.extend_from_slice(&encoded.data);
            while glyf.len() % 4 != 0 {
                glyf.push(0);
            }
        }
    }
    loca.push(glyf.len() as u32);

    let head = tables
        .get(b"head")
        .ok_or_else(|| "缺少 head 表".to_string())?;
    let mut head_data = data[head.0..head.0 + head.1].to_vec();
    if head_data.len() < 54 {
        return Err("head 表损坏".to_string());
    }
    head_data[8..12].copy_from_slice(&[0, 0, 0, 0]);
    head_data[50..52].copy_from_slice(&1i16.to_be_bytes());
    head_data[52..54].copy_from_slice(&0i16.to_be_bytes());

    let loca_data: Vec<u8> = loca.iter().flat_map(|offset| offset.to_be_bytes()).collect();
    let mut out_tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"head", head_data),
        (*b"maxp", build_maxp(num_glyphs, max_points, max_contours)),
        (*b"glyf", glyf),
        (*b"loca", loca_data),
    ];

    for tag in [
        b"hhea", b"hmtx", b"cmap", b"name", b"OS/2", b"post", b"vhea", b"vmtx", b"GSUB", b"GPOS",
        b"GDEF", b"BASE", b"STAT", b"meta",
    ] {
        if let Some((offset, length)) = tables.get(tag) {
            out_tables.push((*tag, data[*offset..*offset + *length].to_vec()));
        }
    }
    for required in [b"hhea", b"hmtx", b"cmap"] {
        if !out_tables.iter().any(|(tag, _)| tag == required) {
            return Err(format!(
                "缺少必需表 {}",
                String::from_utf8_lossy(required)
            ));
        }
    }

    build_sfnt(out_tables)
}

fn read_sfnt_tables(data: &[u8]) -> Result<HashMap<[u8; 4], (usize, usize)>, String> {
    if data.len() < 12 {
        return Err("字体文件过短".to_string());
    }
    let version = u32::from_be_bytes(data[0..4].try_into().unwrap());
    if version != SFNT_CFF && version != SFNT_TRUETYPE {
        return Err("不是有效的 sfnt 字体".to_string());
    }
    let num_tables = u16::from_be_bytes(data[4..6].try_into().unwrap()) as usize;
    let mut map = HashMap::with_capacity(num_tables);
    for index in 0..num_tables {
        let record = 12 + index * 16;
        if record + 16 > data.len() {
            return Err("表目录越界".to_string());
        }
        let tag: [u8; 4] = data[record..record + 4].try_into().unwrap();
        let offset = u32::from_be_bytes(data[record + 8..record + 12].try_into().unwrap()) as usize;
        let length =
            u32::from_be_bytes(data[record + 12..record + 16].try_into().unwrap()) as usize;
        if offset + length > data.len() {
            return Err("表数据越界".to_string());
        }
        map.insert(tag, (offset, length));
    }
    Ok(map)
}

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    on_curve: bool,
}

struct Contour {
    points: Vec<Point>,
}

struct GlyphOutline {
    tolerance: f32,
    contours: Vec<Contour>,
    current: (f32, f32),
}

impl GlyphOutline {
    fn new(tolerance: f32) -> Self {
        Self {
            tolerance,
            contours: Vec::new(),
            current: (0.0, 0.0),
        }
    }

    fn encode(&self) -> Option<EncodedGlyph> {
        let mut points: Vec<Point> = Vec::new();
        let mut ends: Vec<u16> = Vec::new();
        for contour in &self.contours {
            let mut contour_points = contour.points.clone();
            if contour_points.len() < 2 {
                continue;
            }
            if let (Some(last), first) = (contour_points.last().copied(), contour_points[0])
                && (last.x - first.x).abs() < 0.01
                && (last.y - first.y).abs() < 0.01
            {
                contour_points.pop();
            }
            if contour_points.len() < 2 {
                continue;
            }
            points.extend_from_slice(&contour_points);
            ends.push((points.len() - 1) as u16);
        }
        if ends.is_empty() {
            return None;
        }

        let coords: Vec<(i16, i16, bool)> = points
            .iter()
            .map(|p| (round_coord(p.x), round_coord(p.y), p.on_curve))
            .collect();
        let x_min = coords.iter().map(|p| p.0).min().unwrap();
        let y_min = coords.iter().map(|p| p.1).min().unwrap();
        let x_max = coords.iter().map(|p| p.0).max().unwrap();
        let y_max = coords.iter().map(|p| p.1).max().unwrap();

        let mut data = Vec::new();
        data.extend_from_slice(&(ends.len() as i16).to_be_bytes());
        data.extend_from_slice(&x_min.to_be_bytes());
        data.extend_from_slice(&y_min.to_be_bytes());
        data.extend_from_slice(&x_max.to_be_bytes());
        data.extend_from_slice(&y_max.to_be_bytes());
        for end in &ends {
            data.extend_from_slice(&end.to_be_bytes());
        }
        data.extend_from_slice(&0u16.to_be_bytes());

        let mut flags = Vec::with_capacity(coords.len());
        let mut x_bytes = Vec::new();
        let mut y_bytes = Vec::new();
        let mut prev_x = 0i32;
        let mut prev_y = 0i32;
        for (x, y, on_curve) in &coords {
            let dx = *x as i32 - prev_x;
            let dy = *y as i32 - prev_y;
            prev_x = *x as i32;
            prev_y = *y as i32;
            let mut flag = if *on_curve { 0x01u8 } else { 0 };
            if dx == 0 {
                flag |= 0x10;
            } else if dx.abs() < 256 {
                flag |= 0x02;
                if dx > 0 {
                    flag |= 0x10;
                }
            }
            if dy == 0 {
                flag |= 0x20;
            } else if dy.abs() < 256 {
                flag |= 0x04;
                if dy > 0 {
                    flag |= 0x20;
                }
            }
            flags.push(flag);
            if dx != 0 {
                if dx.abs() < 256 {
                    x_bytes.push(dx.unsigned_abs() as u8);
                } else {
                    x_bytes.extend_from_slice(&(dx as i16).to_be_bytes());
                }
            }
            if dy != 0 {
                if dy.abs() < 256 {
                    y_bytes.push(dy.unsigned_abs() as u8);
                } else {
                    y_bytes.extend_from_slice(&(dy as i16).to_be_bytes());
                }
            }
        }

        let mut index = 0;
        while index < flags.len() {
            let flag = flags[index];
            let mut run = 1usize;
            while index + run < flags.len() && flags[index + run] == flag && run < 256 {
                run += 1;
            }
            if run > 1 {
                data.push(flag | 0x08);
                data.push((run - 1) as u8);
            } else {
                data.push(flag);
            }
            index += run;
        }
        data.extend_from_slice(&x_bytes);
        data.extend_from_slice(&y_bytes);

        Some(EncodedGlyph {
            data,
            points: coords.len(),
            contours: ends.len(),
        })
    }
}

impl OutlineBuilder for GlyphOutline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours.push(Contour {
            points: vec![Point {
                x,
                y,
                on_curve: true,
            }],
        });
        self.current = (x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        if let Some(contour) = self.contours.last_mut() {
            contour.points.push(Point {
                x,
                y,
                on_curve: true,
            });
        }
        self.current = (x, y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        if let Some(contour) = self.contours.last_mut() {
            contour.points.push(Point {
                x: cx,
                y: cy,
                on_curve: false,
            });
            contour.points.push(Point {
                x,
                y,
                on_curve: true,
            });
        }
        self.current = (x, y);
    }

    fn curve_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) {
        let start = self.current;
        let mut quads = Vec::new();
        cubic_to_quads(
            start,
            (c1x, c1y),
            (c2x, c2y),
            (x, y),
            self.tolerance,
            0,
            &mut quads,
        );
        if let Some(contour) = self.contours.last_mut() {
            for (control, end) in quads {
                contour.points.push(Point {
                    x: control.0,
                    y: control.1,
                    on_curve: false,
                });
                contour.points.push(Point {
                    x: end.0,
                    y: end.1,
                    on_curve: true,
                });
            }
        }
        self.current = (x, y);
    }

    fn close(&mut self) {}
}

struct EncodedGlyph {
    data: Vec<u8>,
    points: usize,
    contours: usize,
}

fn round_coord(value: f32) -> i16 {
    value.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

type Pt = (f32, f32);

fn mid(a: Pt, b: Pt) -> Pt {
    ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
}

fn cubic_at(p0: Pt, p1: Pt, p2: Pt, p3: Pt, t: f32) -> Pt {
    let mt = 1.0 - t;
    let a = mt * mt * mt;
    let b = 3.0 * mt * mt * t;
    let c = 3.0 * mt * t * t;
    let d = t * t * t;
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

fn quad_at(p0: Pt, control: Pt, p3: Pt, t: f32) -> Pt {
    let mt = 1.0 - t;
    (
        mt * mt * p0.0 + 2.0 * mt * t * control.0 + t * t * p3.0,
        mt * mt * p0.1 + 2.0 * mt * t * control.1 + t * t * p3.1,
    )
}

fn cubic_to_quads(p0: Pt, p1: Pt, p2: Pt, p3: Pt, tolerance: f32, depth: u32, out: &mut Vec<(Pt, Pt)>) {
    if depth >= 8 {
        out.push((quad_control(p0, p1, p2, p3), p3));
        return;
    }
    let control = quad_control(p0, p1, p2, p3);
    let mut error = 0.0f32;
    for t in [0.25f32, 0.75] {
        let cubic = cubic_at(p0, p1, p2, p3, t);
        let quad = quad_at(p0, control, p3, t);
        error = error.max((cubic.0 - quad.0).abs().max((cubic.1 - quad.1).abs()));
    }
    if error <= tolerance {
        out.push((control, p3));
        return;
    }
    let p01 = mid(p0, p1);
    let p12 = mid(p1, p2);
    let p23 = mid(p2, p3);
    let p012 = mid(p01, p12);
    let p123 = mid(p12, p23);
    let p0123 = mid(p012, p123);
    cubic_to_quads(p0, p01, p012, p0123, tolerance, depth + 1, out);
    cubic_to_quads(p0123, p123, p23, p3, tolerance, depth + 1, out);
}

fn quad_control(p0: Pt, p1: Pt, p2: Pt, p3: Pt) -> Pt {
    (
        (3.0 * p1.0 + 3.0 * p2.0 - p0.0 - p3.0) / 4.0,
        (3.0 * p1.1 + 3.0 * p2.1 - p0.1 - p3.1) / 4.0,
    )
}

fn build_maxp(num_glyphs: u16, max_points: usize, max_contours: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(32);
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&num_glyphs.to_be_bytes());
    out.extend_from_slice(&(max_points as u16).to_be_bytes());
    out.extend_from_slice(&(max_contours as u16).to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out
}

fn checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    for chunk in data.chunks(4) {
        let mut value = 0u32;
        for (index, byte) in chunk.iter().enumerate() {
            value |= (*byte as u32) << (24 - 8 * index);
        }
        sum = sum.wrapping_add(value);
    }
    sum
}

fn build_sfnt(mut tables: Vec<([u8; 4], Vec<u8>)>) -> Result<Vec<u8>, String> {
    tables.sort_by(|a, b| a.0.cmp(&b.0));
    let num_tables = tables.len() as u16;
    let mut entry_selector = 0u16;
    while (1u16 << (entry_selector + 1)) <= num_tables {
        entry_selector += 1;
    }
    let search_range = 16 * (1u16 << entry_selector);
    let range_shift = num_tables * 16 - search_range;

    let mut out = Vec::new();
    out.extend_from_slice(&SFNT_TRUETYPE.to_be_bytes());
    out.extend_from_slice(&num_tables.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());

    let mut offset = 12 + 16 * tables.len();
    let mut records = Vec::with_capacity(tables.len());
    let mut body = Vec::new();
    let mut head_offset = None;
    for (tag, data) in &tables {
        let pad = (4 - (offset % 4)) % 4;
        body.extend(std::iter::repeat_n(0u8, pad));
        offset += pad;
        if tag == b"head" {
            head_offset = Some(offset);
        }
        records.push((*tag, checksum(data), offset as u32, data.len() as u32));
        body.extend_from_slice(data);
        offset += data.len();
    }
    for (tag, table_checksum, table_offset, length) in records {
        out.extend_from_slice(&tag);
        out.extend_from_slice(&table_checksum.to_be_bytes());
        out.extend_from_slice(&table_offset.to_be_bytes());
        out.extend_from_slice(&length.to_be_bytes());
    }
    out.extend_from_slice(&body);

    let head_offset = head_offset.ok_or_else(|| "缺少 head 表".to_string())?;
    let adjustment = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
    out[head_offset + 8..head_offset + 12].copy_from_slice(&adjustment.to_be_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_cff_fixture_to_glyf() {
        let source = include_bytes!("../../tests/TestData/cff-sample.otf");
        let ttf = convert_cff_to_ttf(source).expect("conversion should succeed");
        let face = Face::parse(&ttf, 0).expect("output should parse");
        assert!(face.tables().cff.is_none());
        assert!(face.tables().glyf.is_some());
        let source_face = Face::parse(source, 0).unwrap();
        assert_eq!(face.number_of_glyphs(), source_face.number_of_glyphs());
        assert!(face.units_per_em() > 0);

        let mut outlined = 0;
        for gid in 0..face.number_of_glyphs() {
            let mut counter = CountOutline::default();
            if face.outline_glyph(GlyphId(gid), &mut counter).is_some() {
                outlined += 1;
            }
        }
        assert!(outlined >= 2);
    }

    #[derive(Default)]
    struct CountOutline {
        moves: usize,
    }

    impl OutlineBuilder for CountOutline {
        fn move_to(&mut self, _x: f32, _y: f32) {
            self.moves += 1;
        }
        fn line_to(&mut self, _x: f32, _y: f32) {}
        fn quad_to(&mut self, _x1: f32, _y1: f32, _x: f32, _y: f32) {}
        fn curve_to(&mut self, _x1: f32, _y1: f32, _x2: f32, _y2: f32, _x: f32, _y: f32) {}
        fn close(&mut self) {}
    }
}

