use crate::error::{RpcError, RpcResult};
use super::{jpeg_decoder, png_codec};

/// 内存 RGBA 位图及其像素与几何编辑原语。所有像素按行主序 (R, G, B, A) 紧密排列。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    pub fn new(width: usize, height: usize) -> RpcResult<Self> {
        if width == 0 || height == 0 {
            return Err(RpcError::InvalidOperation(format!(
                "非法图像尺寸 {width}x{height}"
            )));
        }
        Ok(Self {
            width,
            height,
            pixels: vec![0u8; width * height * 4],
        })
    }

    pub fn from_pixels(width: usize, height: usize, pixels: Vec<u8>) -> RpcResult<Self> {
        if width == 0 || height == 0 || pixels.len() != width * height * 4 {
            return Err(RpcError::InvalidOperation(
                "像素缓冲区长度与图像尺寸不匹配。".to_string(),
            ));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn has_png_signature(data: &[u8]) -> bool {
        data.len() >= 8 && data[..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]
    }

    pub fn has_jpeg_signature(data: &[u8]) -> bool {
        data.len() >= 3 && data[..3] == [0xFF, 0xD8, 0xFF]
    }

    pub fn try_read_png_header(data: &[u8]) -> Option<(usize, usize, u8, u8)> {
        if !Self::has_png_signature(data) || data.len() < 33 {
            return None;
        }
        if &data[12..16] != b"IHDR" {
            return None;
        }
        let width = i32::from_be_bytes(data[16..20].try_into().ok()?);
        let height = i32::from_be_bytes(data[20..24].try_into().ok()?);
        if width <= 0 || height <= 0 {
            return None;
        }
        Some((width as usize, height as usize, data[24], data[25]))
    }

    pub fn try_read_image_size(data: &[u8]) -> Option<(usize, usize)> {
        if let Some((w, h, _, _)) = Self::try_read_png_header(data) {
            return Some((w, h));
        }
        jpeg_decoder::try_read_dimensions(data)
    }

    /// 返回 (image, was_jpeg, png_color_type)
    pub fn try_decode(data: &[u8]) -> Option<(Self, bool, u8)> {
        if Self::has_png_signature(data) {
            let ct = Self::try_read_png_header(data).map(|x| x.3).unwrap_or(0);
            return png_codec::try_decode(data).map(|img| (img, false, ct));
        }
        if Self::has_jpeg_signature(data) {
            return jpeg_decoder::try_decode(data).map(|img| (img, true, 0));
        }
        None
    }

    pub fn to_png_bytes(&self, prefer_rgb_if_opaque: bool) -> Vec<u8> {
        png_codec::encode(self, prefer_rgb_if_opaque)
    }

    #[inline]
    pub fn get_pixel(&self, x: usize, y: usize) -> (u8, u8, u8, u8) {
        if x >= self.width || y >= self.height {
            return (0, 0, 0, 0);
        }
        let idx = (y * self.width + x) * 4;
        (
            self.pixels[idx],
            self.pixels[idx + 1],
            self.pixels[idx + 2],
            self.pixels[idx + 3],
        )
    }

    #[inline]
    pub fn set_pixel(&mut self, x: usize, y: usize, r: u8, g: u8, b: u8, a: u8) {
        if x >= self.width || y >= self.height {
            return;
        }
        let idx = (y * self.width + x) * 4;
        self.pixels[idx] = r;
        self.pixels[idx + 1] = g;
        self.pixels[idx + 2] = b;
        self.pixels[idx + 3] = a;
    }

    #[inline]
    pub fn set_pixel_rgba(&mut self, x: usize, y: usize, c: (u8, u8, u8, u8)) {
        self.set_pixel(x, y, c.0, c.1, c.2, c.3);
    }

    pub fn is_all_opaque(&self) -> bool {
        self.pixels.chunks_exact(4).all(|p| p[3] == 255)
    }

    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Self {
        let mut dst = Self::new(w.max(1), h.max(1)).expect("non-zero crop");
        for row in 0..h {
            let sy = y + row;
            if sy >= self.height {
                continue;
            }
            for col in 0..w {
                let sx = x + col;
                if sx >= self.width {
                    continue;
                }
                let si = (sy * self.width + sx) * 4;
                let di = (row * w + col) * 4;
                dst.pixels[di..di + 4].copy_from_slice(&self.pixels[si..si + 4]);
            }
        }
        dst
    }

    pub fn paste(&mut self, src: &Self, dx: usize, dy: usize, alpha_blend: bool) {
        for row in 0..src.height {
            let ty = dy + row;
            if ty >= self.height {
                continue;
            }
            for col in 0..src.width {
                let tx = dx + col;
                if tx >= self.width {
                    continue;
                }
                let si = (row * src.width + col) * 4;
                let di = (ty * self.width + tx) * 4;
                let sa = src.pixels[si + 3];
                if !alpha_blend {
                    self.pixels[di..di + 4].copy_from_slice(&src.pixels[si..si + 4]);
                    continue;
                }
                if sa == 0 {
                    continue;
                }
                if sa == 255 || self.pixels[di + 3] == 0 {
                    self.pixels[di..di + 4].copy_from_slice(&src.pixels[si..si + 4]);
                    continue;
                }
                let a_src = sa as f64 / 255.0;
                let a_dst = self.pixels[di + 3] as f64 / 255.0;
                let a_out = a_src + a_dst * (1.0 - a_src);
                for c in 0..3 {
                    let s_c = src.pixels[si + c] as f64;
                    let d_c = self.pixels[di + c] as f64;
                    self.pixels[di + c] =
                        clamp_byte((s_c * a_src + d_c * a_dst * (1.0 - a_src)) / a_out);
                }
                self.pixels[di + 3] = clamp_byte(a_out * 255.0);
            }
        }
    }

    pub fn flip_horizontal(&self) -> Self {
        let mut dst = Self::new(self.width, self.height).unwrap();
        for y in 0..self.height {
            for x in 0..self.width {
                let si = (y * self.width + x) * 4;
                let di = (y * self.width + (self.width - 1 - x)) * 4;
                dst.pixels[di..di + 4].copy_from_slice(&self.pixels[si..si + 4]);
            }
        }
        dst
    }

    pub fn flip_vertical(&self) -> Self {
        let mut dst = Self::new(self.width, self.height).unwrap();
        let stride = self.width * 4;
        for y in 0..self.height {
            let s0 = y * stride;
            let d0 = (self.height - 1 - y) * stride;
            dst.pixels[d0..d0 + stride].copy_from_slice(&self.pixels[s0..s0 + stride]);
        }
        dst
    }

    pub fn rotate_90_ccw(&self) -> Self {
        let mut dst = Self::new(self.height, self.width).unwrap();
        for y in 0..self.height {
            for x in 0..self.width {
                let si = (y * self.width + x) * 4;
                let nx = y;
                let ny = self.width - 1 - x;
                let di = (ny * dst.width + nx) * 4;
                dst.pixels[di..di + 4].copy_from_slice(&self.pixels[si..si + 4]);
            }
        }
        dst
    }

    pub fn rotate_90_cw(&self) -> Self {
        let mut dst = Self::new(self.height, self.width).unwrap();
        for y in 0..self.height {
            for x in 0..self.width {
                let si = (y * self.width + x) * 4;
                let nx = self.height - 1 - y;
                let ny = x;
                let di = (ny * dst.width + nx) * 4;
                dst.pixels[di..di + 4].copy_from_slice(&self.pixels[si..si + 4]);
            }
        }
        dst
    }

    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, col: (u8, u8, u8, u8)) {
        for row in 0..h {
            for col_idx in 0..w {
                self.set_pixel_rgba(x + col_idx, y + row, col);
            }
        }
    }

    pub fn draw_horizontal_line(&mut self, x0: usize, x1: usize, y: usize, col: (u8, u8, u8, u8)) {
        let (a, b) = (x0.min(x1), x0.max(x1));
        for x in a..=b {
            self.set_pixel_rgba(x, y, col);
        }
    }

    pub fn draw_vertical_line(&mut self, x: usize, y0: usize, y1: usize, col: (u8, u8, u8, u8)) {
        let (a, b) = (y0.min(y1), y0.max(y1));
        for y in a..=b {
            self.set_pixel_rgba(x, y, col);
        }
    }

    pub fn draw_outline_rect(
        &mut self,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        col: (u8, u8, u8, u8),
    ) {
        if w == 0 || h == 0 {
            return;
        }
        self.draw_horizontal_line(x, x + w - 1, y, col);
        self.draw_horizontal_line(x, x + w - 1, y + h - 1, col);
        self.draw_vertical_line(x, y, y + h - 1, col);
        self.draw_vertical_line(x + w - 1, y, y + h - 1, col);
    }

    pub fn replace_exact_color(
        &mut self,
        target: (u8, u8, u8, u8),
        replacement: (u8, u8, u8, u8),
    ) {
        for p in self.pixels.chunks_exact_mut(4) {
            if p[0] == target.0 && p[1] == target.1 && p[2] == target.2 && p[3] == target.3 {
                p[0] = replacement.0;
                p[1] = replacement.1;
                p[2] = replacement.2;
                p[3] = replacement.3;
            }
        }
    }

    pub fn region_mean_luminance(&self, x: usize, y: usize, w: usize, h: usize) -> f64 {
        let mut sum = 0.0;
        let mut count = 0usize;
        for ry in y..(y + h).min(self.height) {
            for rx in x..(x + w).min(self.width) {
                let (r, g, b, a) = self.get_pixel(rx, ry);
                if a == 0 {
                    continue;
                }
                sum += 0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64;
                count += 1;
            }
        }
        if count == 0 { 0.0 } else { sum / count as f64 }
    }

    pub fn region_has_visible_alpha(&self, x: usize, y: usize, w: usize, h: usize) -> bool {
        for ry in y..(y + h).min(self.height) {
            for rx in x..(x + w).min(self.width) {
                if self.get_pixel(rx, ry).3 > 0 {
                    return true;
                }
            }
        }
        false
    }

    pub fn resize_bicubic(&self, new_width: usize, new_height: usize) -> Self {
        if new_width == self.width && new_height == self.height {
            return self.clone();
        }
        let mut dst = Self::new(new_width, new_height).unwrap();
        let scale_x = self.width as f64 / new_width as f64;
        let scale_y = self.height as f64 / new_height as f64;

        fn cubic_weight(t: f64) -> f64 {
            const A: f64 = -0.5;
            let t = t.abs();
            if t <= 1.0 {
                (A + 2.0) * t * t * t - (A + 3.0) * t * t + 1.0
            } else if t < 2.0 {
                A * t * t * t - 5.0 * A * t * t + 8.0 * A * t - 4.0 * A
            } else {
                0.0
            }
        }

        for dy in 0..new_height {
            let sy = (dy as f64 + 0.5) * scale_y - 0.5;
            let y_int = sy.floor() as isize;
            let y_frac = sy - y_int as f64;

            for dx in 0..new_width {
                let sx = (dx as f64 + 0.5) * scale_x - 0.5;
                let x_int = sx.floor() as isize;
                let x_frac = sx - x_int as f64;

                let (mut r, mut g, mut b, mut a, mut w_sum) = (0.0, 0.0, 0.0, 0.0, 0.0);
                for ky in -1..=2 {
                    let py = (y_int + ky).clamp(0, self.height as isize - 1) as usize;
                    let wy = cubic_weight(ky as f64 - y_frac);
                    for kx in -1..=2 {
                        let px = (x_int + kx).clamp(0, self.width as isize - 1) as usize;
                        let w = wy * cubic_weight(kx as f64 - x_frac);
                        let si = (py * self.width + px) * 4;
                        let pa = self.pixels[si + 3] as f64 / 255.0;
                        r += self.pixels[si] as f64 * pa * w;
                        g += self.pixels[si + 1] as f64 * pa * w;
                        b += self.pixels[si + 2] as f64 * pa * w;
                        a += self.pixels[si + 3] as f64 * w;
                        w_sum += w;
                    }
                }
                if w_sum != 0.0 {
                    r /= w_sum;
                    g /= w_sum;
                    b /= w_sum;
                    a /= w_sum;
                }
                let out_a = clamp_byte(a);
                let di = (dy * new_width + dx) * 4;
                if out_a == 0 {
                    dst.pixels[di..di + 4].fill(0);
                } else {
                    let norm = out_a as f64 / 255.0;
                    dst.pixels[di] = clamp_byte(r / norm);
                    dst.pixels[di + 1] = clamp_byte(g / norm);
                    dst.pixels[di + 2] = clamp_byte(b / norm);
                    dst.pixels[di + 3] = out_a;
                }
            }
        }
        dst
    }

    pub fn resize_nearest(&self, new_width: usize, new_height: usize) -> Self {
        let new_width = new_width.max(1);
        let new_height = new_height.max(1);
        if new_width == self.width && new_height == self.height {
            return self.clone();
        }
        let mut dst = Self::new(new_width, new_height).unwrap();
        for dy in 0..new_height {
            let sy = (dy * self.height / new_height).min(self.height - 1);
            for dx in 0..new_width {
                let sx = (dx * self.width / new_width).min(self.width - 1);
                let si = (sy * self.width + sx) * 4;
                let di = (dy * new_width + dx) * 4;
                dst.pixels[di..di + 4].copy_from_slice(&self.pixels[si..si + 4]);
            }
        }
        dst
    }

    pub fn resize_bilinear(&self, new_width: usize, new_height: usize) -> Self {
        let new_width = new_width.max(1);
        let new_height = new_height.max(1);
        if new_width == self.width && new_height == self.height {
            return self.clone();
        }
        let mut dst = Self::new(new_width, new_height).unwrap();
        let scale_x = self.width as f64 / new_width as f64;
        let scale_y = self.height as f64 / new_height as f64;

        for dy in 0..new_height {
            let fy = (dy as f64 + 0.5) * scale_y - 0.5;
            let y0 = (fy.floor() as isize).clamp(0, self.height as isize - 1) as usize;
            let y1 = (y0 + 1).min(self.height - 1);
            let wy = if fy < 0.0 { 0.0 } else { fy - fy.floor() };

            for dx in 0..new_width {
                let fx = (dx as f64 + 0.5) * scale_x - 0.5;
                let x0 = (fx.floor() as isize).clamp(0, self.width as isize - 1) as usize;
                let x1 = (x0 + 1).min(self.width - 1);
                let wx = if fx < 0.0 { 0.0 } else { fx - fx.floor() };

                let w00 = (1.0 - wx) * (1.0 - wy);
                let w10 = wx * (1.0 - wy);
                let w01 = (1.0 - wx) * wy;
                let w11 = wx * wy;

                let i00 = (y0 * self.width + x0) * 4;
                let i10 = (y0 * self.width + x1) * 4;
                let i01 = (y1 * self.width + x0) * 4;
                let i11 = (y1 * self.width + x1) * 4;

                let a = self.pixels[i00 + 3] as f64 * w00
                    + self.pixels[i10 + 3] as f64 * w10
                    + self.pixels[i01 + 3] as f64 * w01
                    + self.pixels[i11 + 3] as f64 * w11;
                let out_a = clamp_byte(a);
                let di = (dy * new_width + dx) * 4;
                if out_a == 0 {
                    dst.pixels[di..di + 4].fill(0);
                } else {
                    let a00 = self.pixels[i00 + 3] as f64 / 255.0;
                    let a10 = self.pixels[i10 + 3] as f64 / 255.0;
                    let a01 = self.pixels[i01 + 3] as f64 / 255.0;
                    let a11 = self.pixels[i11 + 3] as f64 / 255.0;
                    let norm = out_a as f64 / 255.0;
                    for c in 0..3 {
                        let premul = self.pixels[i00 + c] as f64 * a00 * w00
                            + self.pixels[i10 + c] as f64 * a10 * w10
                            + self.pixels[i01 + c] as f64 * a01 * w01
                            + self.pixels[i11 + c] as f64 * a11 * w11;
                        dst.pixels[di + c] = clamp_byte(premul / norm);
                    }
                    dst.pixels[di + 3] = out_a;
                }
            }
        }
        dst
    }

    pub fn nine_slice(&self, new_width: usize, new_height: usize, border: usize) -> Self {
        if border == 0
            || self.width <= 2 * border
            || self.height <= 2 * border
            || new_width <= 2 * border
            || new_height <= 2 * border
        {
            return self.resize_nearest(new_width, new_height);
        }
        let mut dst = Self::new(new_width, new_height).unwrap();
        let inner_src_w = self.width - 2 * border;
        let inner_dst_w = new_width - 2 * border;
        let inner_src_h = self.height - 2 * border;
        let inner_dst_h = new_height - 2 * border;

        for y in 0..new_height {
            let sy = if y < border {
                y
            } else if y >= new_height - border {
                self.height - (new_height - y)
            } else {
                border + (y - border) * inner_src_h / inner_dst_h
            };
            for x in 0..new_width {
                let sx = if x < border {
                    x
                } else if x >= new_width - border {
                    self.width - (new_width - x)
                } else {
                    border + (x - border) * inner_src_w / inner_dst_w
                };
                let si = (sy * self.width + sx) * 4;
                let di = (y * new_width + x) * 4;
                dst.pixels[di..di + 4].copy_from_slice(&self.pixels[si..si + 4]);
            }
        }
        dst
    }
}

#[inline]
pub(crate) fn clamp_byte(v: f64) -> u8 {
    if v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v.round() as u8
    }
}
