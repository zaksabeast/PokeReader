// Inspired by https://github.com/44670/ntr_overlay_samples/blob/master/fps/source/ov.h

use super::invalidate_current_process_data_cache;
use num_enum::FromPrimitive;

pub const WIDTH: usize = 400;
pub const HEIGHT: usize = 240;

const BPP_BGR888: usize = 3;
const BPP_565: usize = 2;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, FromPrimitive)]
#[repr(u32)]
pub enum PixelFormat {
    #[default]
    Bgr888 = 1,
    Rgb565 = 2,
    Bgr565 = 3,
}

#[derive(Clone, Copy)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    #[inline(always)]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    #[inline(always)]
    pub const fn from_u32(color: u32) -> Self {
        Self {
            r: (color >> 16) as u8,
            g: (color >> 8) as u8,
            b: color as u8,
        }
    }
}

pub struct Framebuffer {
    addr: *mut u8,
    stride: usize,
    format: PixelFormat,
    bpp: usize,
}

impl Framebuffer {
    #[inline(always)]
    pub const unsafe fn new(addr: *mut u8, stride: usize, format: PixelFormat) -> Self {
        let bpp = match format {
            PixelFormat::Bgr888 => BPP_BGR888,
            PixelFormat::Rgb565 | PixelFormat::Bgr565 => BPP_565,
        };

        Self {
            addr,
            stride,
            format,
            bpp,
        }
    }

    #[inline(always)]
    fn ptr(&self, row: usize, column: usize) -> *mut u8 {
        unsafe {
            self.addr
                .add(column * self.stride + self.bpp * HEIGHT - self.bpp * row)
        }
    }

    /// A color's bytes in this framebuffer's format; the 16-bit formats use the first two.
    #[inline(always)]
    fn pixel_bytes(&self, color: Color) -> [u8; 3] {
        let (r, g, b) = (color.r as u16, color.g as u16, color.b as u16);
        let pixel = match self.format {
            PixelFormat::Bgr888 => return [color.b, color.g, color.r],
            PixelFormat::Rgb565 => ((r & 0x1f) << 11) | ((g & 0x3f) << 5) | (b & 0x1f),
            PixelFormat::Bgr565 => ((r & 0x1f) << 11) | ((g & 0x1f) << 6) | (b & 0x3f),
        };

        [pixel as u8, (pixel >> 8) as u8, 0]
    }

    #[allow(dead_code)]
    #[inline]
    pub fn rect(&mut self, row: usize, column: usize, height: usize, width: usize, color: Color) {
        if row >= HEIGHT || column >= WIDTH || height == 0 || width == 0 {
            return;
        }

        let end_row = row.saturating_add(height).min(HEIGHT);
        let end_column = column.saturating_add(width).min(WIDTH);

        match self.format {
            PixelFormat::Bgr888 => {
                self.rect_bgr888(row, column, end_row, end_column, color);
            }

            PixelFormat::Rgb565 => {
                self.rect_rgb565(row, column, end_row, end_column, color);
            }

            PixelFormat::Bgr565 => {
                self.rect_bgr565(row, column, end_row, end_column, color);
            }
        }
    }

    #[inline(always)]
    fn rect_bgr888(&mut self, row: usize, column: usize, end_row: usize, end_column: usize, color: Color) {
        let pixel_size = [color.b, color.g, color.r];

        unsafe {
            for x in column..end_column {
                let mut ptr = self.ptr(row, x);

                for _ in row..end_row {
                    ptr.write(pixel_size[0]);
                    ptr.add(1).write(pixel_size[1]);
                    ptr.add(2).write(pixel_size[2]);

                    ptr = ptr.sub(3);
                }
            }
        }
    }

    #[inline(always)]
    fn rect_rgb565(&mut self, row: usize, column: usize, end_row: usize, end_column: usize, color: Color) {
        let pixel =
            ((color.r as u16 & 0x1f) << 11) | ((color.g as u16 & 0x3f) << 5) | (color.b as u16 & 0x1f);

        unsafe {
            for x in column..end_column {
                let mut ptr = self.ptr(row, x) as *mut u16;

                for _ in row..end_row {
                    ptr.write_unaligned(pixel);
                    ptr = ptr.sub(1);
                }
            }
        }
    }

    #[inline(always)]
    fn rect_bgr565(&mut self, row: usize, column: usize, end_row: usize, end_column: usize, color: Color) {
        let pixel =
            ((color.r as u16 & 0x1f) << 11) | ((color.g as u16 & 0x1f) << 6) | (color.b as u16 & 0x3f);

        unsafe {
            for x in column..end_column {
                let mut ptr = self.ptr(row, x) as *mut u16;

                for _ in row..end_row {
                    ptr.write_unaligned(pixel);
                    ptr = ptr.sub(1);
                }
            }
        }
    }

    // Columns are stored with rows descending, so a rect starts at its first column's last row.
    #[inline(always)]
    fn span(&self, row: usize, column: usize, height: usize, width: usize) -> Option<(usize, usize)> {
        if row >= HEIGHT || column >= WIDTH || height == 0 || width == 0 {
            return None;
        }

        let end_row = row.saturating_add(height).min(HEIGHT);
        let end_column = column.saturating_add(width).min(WIDTH);

        let start = self.ptr(end_row - 1, column) as usize - self.addr as usize;
        let end = self.ptr(row, end_column - 1) as usize - self.addr as usize + self.bpp;

        Some((start, end - start))
    }

    #[inline]
    pub fn invalidate(&self, row: usize, column: usize, height: usize, width: usize) {
        if let Some((offset, len)) = self.span(row, column, height, width) {
            let _ = invalidate_current_process_data_cache(self.addr as u32 + offset as u32, len as u32);
        }
    }

    // Not inlined: inside `draw_to_screen` the block loop compiles to slower code.
    #[inline(never)]
    pub fn darken(&mut self, row: usize, column: usize, height: usize, width: usize, level: u32) {
        if row >= HEIGHT || column >= WIDTH || height == 0 || width == 0 {
            return;
        }

        if level == 0 {
            return;
        }

        let end_row = row.saturating_add(height).min(HEIGHT);
        let end_column = column.saturating_add(width).min(WIDTH);

        // Whole words are shifted at once, then masked to drop the bits that crossed into the next
        // channel. The mask repeats every pixel (or byte), so it fits any word of the column.
        let level = level.min(8);
        let mask: u32 = match self.format {
            PixelFormat::Bgr888 => (0xff >> level) * 0x0101_0101,
            PixelFormat::Rgb565 => {
                (((0x1f >> level) << 11) | ((0x3f >> level) << 5) | (0x1f >> level)) * 0x0001_0001
            }
            PixelFormat::Bgr565 => {
                (((0x1f >> level) << 11) | ((0x1f >> level) << 6) | (0x3f >> level)) * 0x0001_0001
            }
        };

        for x in column..end_column {
            // A column's pixels are contiguous, the last row at the lowest address.
            let start = self.ptr(end_row - 1, x);
            let pixels = unsafe { core::slice::from_raw_parts_mut(start, (end_row - row) * self.bpp) };
            let (head, blocks, tail) = unsafe { pixels.align_to_mut::<[u32; 4]>() };

            // Four words per step, so they are loaded and stored together.
            for block in blocks {
                // Fetch two cache lines ahead: most of the time goes into waiting for the game's pixels.
                #[cfg(target_os = "horizon")]
                unsafe {
                    core::arch::asm!("pld [{}, #64]", in(reg) block.as_ptr(), options(nostack, preserves_flags))
                };

                *block = block.map(|word| (word >> level) & mask);
            }

            for edge in head.chunks_mut(4).chain(tail.chunks_mut(4)) {
                let mut word = [0; 4];
                word[..edge.len()].copy_from_slice(edge);
                let word = ((u32::from_le_bytes(word) >> level) & mask).to_le_bytes();
                edge.copy_from_slice(&word[..edge.len()]);
            }
        }
    }

    #[inline]
    pub fn character(&mut self, ch: u8, row: usize, column: usize, color: Color) {
        if row >= HEIGHT || column >= WIDTH {
            return;
        }

        let ch = if (32..=126).contains(&ch) { ch } else { b'?' };

        let glyph = unsafe { FONT.get_unchecked((ch as usize - 32) * 8..) };

        let max_y = (HEIGHT - row).min(8);
        let max_x = (WIDTH - column).min(8);

        let pixel = self.pixel_bytes(color);

        for y in 0..max_y {
            // Leftmost pixel in the top bit, without those past the right edge.
            let mut bits = unsafe { *glyph.get_unchecked(y) } as u32 & (0xff00 >> max_x);
            let mut ptr = self.ptr(row + y, column);

            while bits & 0xff != 0 {
                if bits & 0x80 != 0 {
                    unsafe {
                        ptr.write(pixel[0]);
                        ptr.add(1).write(pixel[1]);
                        if self.bpp == BPP_BGR888 {
                            ptr.add(2).write(pixel[2]);
                        }
                    }
                }

                bits <<= 1;
                ptr = ptr.wrapping_add(self.stride);
            }
        }
    }

    #[inline]
    pub fn string(&mut self, row: usize, column: usize, color: Color, text: &[u8]) {
        if row >= HEIGHT || column >= WIDTH {
            return;
        }

        let max_chars = (WIDTH - column) / 8;

        for (i, &ch) in text.iter().take(max_chars).enumerate() {
            if ch == 0 {
                break;
            }

            self.character(ch, row, column + i * 8, color);
        }
    }
}

// Thanks to https://github.com/44670/ntr_overlay_samples/blob/master/fps/source/font.h
static FONT: [u8; 95 * 8] = [
    // 32 ' '
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // 33 '!'
    0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x00, // 34 '"'
    0x6c, 0x6c, 0x6c, 0x00, 0x00, 0x00, 0x00, 0x00, // 35 '#'
    0x6c, 0x6c, 0xfe, 0x6c, 0xfe, 0x6c, 0x6c, 0x00, // 36 '$'
    0x18, 0x7e, 0xc0, 0x7c, 0x06, 0xfc, 0x18, 0x00, // 37 '%'
    0x00, 0xc6, 0xcc, 0x18, 0x30, 0x66, 0xc6, 0x00, // 38 '&'
    0x38, 0x6c, 0x38, 0x76, 0xdc, 0xcc, 0x76, 0x00, // 39 '\''
    0x30, 0x30, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, // 40 '('
    0x0c, 0x18, 0x30, 0x30, 0x30, 0x18, 0x0c, 0x00, // 41 ')'
    0x30, 0x18, 0x0c, 0x0c, 0x0c, 0x18, 0x30, 0x00, // 42 '*'
    0x00, 0x66, 0x3c, 0xff, 0x3c, 0x66, 0x00, 0x00, // 43 '+'
    0x00, 0x18, 0x18, 0x7e, 0x18, 0x18, 0x00, 0x00, // 44 ','
    0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x30, // 45 '-'
    0x00, 0x00, 0x00, 0x7e, 0x00, 0x00, 0x00, 0x00, // 46 '.'
    0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, // 47 '/'
    0x06, 0x0c, 0x18, 0x30, 0x60, 0xc0, 0x80, 0x00, // 48-57 '0'-'9'
    0x7c, 0xce, 0xde, 0xf6, 0xe6, 0xc6, 0x7c, 0x00, 0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7e, 0x00, 0x7c,
    0xc6, 0x06, 0x7c, 0xc0, 0xc0, 0xfe, 0x00, 0xfc, 0x06, 0x06, 0x3c, 0x06, 0x06, 0xfc, 0x00, 0x0c, 0xcc,
    0xcc, 0xcc, 0xfe, 0x0c, 0x0c, 0x00, 0xfe, 0xc0, 0xfc, 0x06, 0x06, 0xc6, 0x7c, 0x00, 0x7c, 0xc0, 0xc0,
    0xfc, 0xc6, 0xc6, 0x7c, 0x00, 0xfe, 0x06, 0x06, 0x0c, 0x18, 0x30, 0x30, 0x00, 0x7c, 0xc6, 0xc6, 0x7c,
    0xc6, 0xc6, 0x7c, 0x00, 0x7c, 0xc6, 0xc6, 0x7e, 0x06, 0x06, 0x7c, 0x00,
    // 58-64 ':', ';', '<', '=', '>', '?', '@'
    0x00, 0x18, 0x18, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x18, 0x18, 0x30, 0x0c,
    0x18, 0x30, 0x60, 0x30, 0x18, 0x0c, 0x00, 0x00, 0x00, 0x7e, 0x00, 0x7e, 0x00, 0x00, 0x00, 0x30, 0x18,
    0x0c, 0x06, 0x0c, 0x18, 0x30, 0x00, 0x3c, 0x66, 0x0c, 0x18, 0x18, 0x00, 0x18, 0x00, 0x7c, 0xc6, 0xde,
    0xde, 0xde, 0xc0, 0x7e, 0x00, // 65-90 'A'-'Z'
    0x38, 0x6c, 0xc6, 0xc6, 0xfe, 0xc6, 0xc6, 0x00, 0xfc, 0xc6, 0xc6, 0xfc, 0xc6, 0xc6, 0xfc, 0x00, 0x7c,
    0xc6, 0xc0, 0xc0, 0xc0, 0xc6, 0x7c, 0x00, 0xf8, 0xcc, 0xc6, 0xc6, 0xc6, 0xcc, 0xf8, 0x00, 0xfe, 0xc0,
    0xc0, 0xf8, 0xc0, 0xc0, 0xfe, 0x00, 0xfe, 0xc0, 0xc0, 0xf8, 0xc0, 0xc0, 0xc0, 0x00, 0x7c, 0xc6, 0xc0,
    0xc0, 0xce, 0xc6, 0x7c, 0x00, 0xc6, 0xc6, 0xc6, 0xfe, 0xc6, 0xc6, 0xc6, 0x00, 0x7e, 0x18, 0x18, 0x18,
    0x18, 0x18, 0x7e, 0x00, 0x06, 0x06, 0x06, 0x06, 0x06, 0xc6, 0x7c, 0x00, 0xc6, 0xcc, 0xd8, 0xf0, 0xd8,
    0xcc, 0xc6, 0x00, 0xc0, 0xc0, 0xc0, 0xc0, 0xc0, 0xc0, 0xfe, 0x00, 0xc6, 0xee, 0xfe, 0xfe, 0xd6, 0xc6,
    0xc6, 0x00, 0xc6, 0xe6, 0xf6, 0xde, 0xce, 0xc6, 0xc6, 0x00, 0x7c, 0xc6, 0xc6, 0xc6, 0xc6, 0xc6, 0x7c,
    0x00, 0xfc, 0xc6, 0xc6, 0xfc, 0xc0, 0xc0, 0xc0, 0x00, 0x7c, 0xc6, 0xc6, 0xc6, 0xd6, 0xde, 0x7c, 0x06,
    0xfc, 0xc6, 0xc6, 0xfc, 0xd8, 0xcc, 0xc6, 0x00, 0x7c, 0xc6, 0xc0, 0x7c, 0x06, 0xc6, 0x7c, 0x00, 0xff,
    0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0xc6, 0xc6, 0xc6, 0xc6, 0xc6, 0xc6, 0xfe, 0x00, 0xc6, 0xc6,
    0xc6, 0xc6, 0xc6, 0x7c, 0x38, 0x00, 0xc6, 0xc6, 0xc6, 0xc6, 0xd6, 0xfe, 0x6c, 0x00, 0xc6, 0xc6, 0x6c,
    0x38, 0x6c, 0xc6, 0xc6, 0x00, 0xc6, 0xc6, 0xc6, 0x7c, 0x18, 0x30, 0xe0, 0x00, 0xfe, 0x06, 0x0c, 0x18,
    0x30, 0x60, 0xfe, 0x00, // 91-96 '[', '\', ']', '^', '_', '`'
    0x3c, 0x30, 0x30, 0x30, 0x30, 0x30, 0x3c, 0x00, 0xc0, 0x60, 0x30, 0x18, 0x0c, 0x06, 0x02, 0x00, 0x3c,
    0x0c, 0x0c, 0x0c, 0x0c, 0x0c, 0x3c, 0x00, 0x10, 0x38, 0x6c, 0xc6, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0x18, 0x18, 0x0c, 0x00, 0x00, 0x00, 0x00, 0x00,
    // 97-122 'a'-'z'
    0x00, 0x00, 0x7c, 0x06, 0x7e, 0xc6, 0x7e, 0x00, 0xc0, 0xc0, 0xc0, 0xfc, 0xc6, 0xc6, 0xfc, 0x00, 0x00,
    0x00, 0x7c, 0xc6, 0xc0, 0xc6, 0x7c, 0x00, 0x06, 0x06, 0x06, 0x7e, 0xc6, 0xc6, 0x7e, 0x00, 0x00, 0x00,
    0x7c, 0xc6, 0xfe, 0xc0, 0x7c, 0x00, 0x1c, 0x36, 0x30, 0x78, 0x30, 0x30, 0x78, 0x00, 0x00, 0x00, 0x7e,
    0xc6, 0xc6, 0x7e, 0x06, 0xfc, 0xc0, 0xc0, 0xfc, 0xc6, 0xc6, 0xc6, 0xc6, 0x00, 0x18, 0x00, 0x38, 0x18,
    0x18, 0x18, 0x3c, 0x00, 0x06, 0x00, 0x06, 0x06, 0x06, 0x06, 0xc6, 0x7c, 0xc0, 0xc0, 0xcc, 0xd8, 0xf8,
    0xcc, 0xc6, 0x00, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3c, 0x00, 0x00, 0x00, 0xcc, 0xfe, 0xfe, 0xd6,
    0xd6, 0x00, 0x00, 0x00, 0xfc, 0xc6, 0xc6, 0xc6, 0xc6, 0x00, 0x00, 0x00, 0x7c, 0xc6, 0xc6, 0xc6, 0x7c,
    0x00, 0x00, 0x00, 0xfc, 0xc6, 0xc6, 0xfc, 0xc0, 0xc0, 0x00, 0x00, 0x7e, 0xc6, 0xc6, 0x7e, 0x06, 0x06,
    0x00, 0x00, 0xfc, 0xc6, 0xc0, 0xc0, 0xc0, 0x00, 0x00, 0x00, 0x7e, 0xc0, 0x7c, 0x06, 0xfc, 0x00, 0x18,
    0x18, 0x7e, 0x18, 0x18, 0x18, 0x0e, 0x00, 0x00, 0x00, 0xc6, 0xc6, 0xc6, 0xc6, 0x7e, 0x00, 0x00, 0x00,
    0xc6, 0xc6, 0xc6, 0x7c, 0x38, 0x00, 0x00, 0x00, 0xc6, 0xc6, 0xd6, 0xfe, 0x6c, 0x00, 0x00, 0x00, 0xc6,
    0x6c, 0x38, 0x6c, 0xc6, 0x00, 0x00, 0x00, 0xc6, 0xc6, 0xc6, 0x7e, 0x06, 0xfc, 0x00, 0x00, 0xfe, 0x0c,
    0x38, 0x60, 0xfe, 0x00, // 123-126 '{', '|', '}', '~'
    0x0e, 0x18, 0x18, 0x70, 0x18, 0x18, 0x0e, 0x00, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x70,
    0x18, 0x18, 0x0e, 0x18, 0x18, 0x70, 0x00, 0x76, 0xdc, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

#[cfg(test)]
mod test {
    use super::*;

    mod span {
        use super::*;

        #[test]
        fn should_cover_rect() {
            let stride = HEIGHT * BPP_BGR888;
            for (row, column, height, width) in [
                (10, 8, 40, 192),
                (0, 0, HEIGHT, 320),
                (239, 319, 1, 1),
                (200, 5, 100, 3),
            ] {
                // Row 0 of the last column is one pixel past the column.
                let mut data = alloc::vec![0u8; stride * WIDTH + BPP_BGR888];
                let mut fb = unsafe { Framebuffer::new(data.as_mut_ptr(), stride, PixelFormat::Bgr888) };
                fb.rect(row, column, height, width, Color::rgb(255, 255, 255));

                let (start, len) = fb.span(row, column, height, width).unwrap();
                assert_eq!(data.iter().position(|&byte| byte != 0), Some(start));
                assert_eq!(data.iter().rposition(|&byte| byte != 0), Some(start + len - 1));
            }
        }
    }

    mod darken {
        use super::*;

        #[test]
        fn should_halve_each_channel_of_rect_only() {
            for (format, bpp, channels) in [
                (PixelFormat::Rgb565, BPP_565, [(11, 0x1f), (5, 0x3f), (0, 0x1f)]),
                (PixelFormat::Bgr565, BPP_565, [(11, 0x1f), (6, 0x1f), (0, 0x3f)]),
                (
                    PixelFormat::Bgr888,
                    BPP_BGR888,
                    [(16, 0xff), (8, 0xff), (0, 0xff)],
                ),
            ] {
                let stride = HEIGHT * bpp;
                // Every start and end within a word.
                for (row, height) in (5..9).flat_map(|row| (1..9).map(move |height| (row, height))) {
                    let mut data: alloc::vec::Vec<u8> = (0..stride * 8).map(|i| (i % 251) as u8).collect();
                    let mut expected = data.clone();
                    for x in 3..6 {
                        for y in row..row + height {
                            let at = x * stride + bpp * (HEIGHT - y);
                            let mut pixel = [0; 4];
                            pixel[..bpp].copy_from_slice(&expected[at..at + bpp]);
                            let pixel = u32::from_le_bytes(pixel);
                            let dark = channels.iter().fold(0, |dark, (shift, max)| {
                                dark | (((pixel >> shift) & max) >> 1) << shift
                            });
                            expected[at..at + bpp].copy_from_slice(&u32::to_le_bytes(dark)[..bpp]);
                        }
                    }

                    let mut fb = unsafe { Framebuffer::new(data.as_mut_ptr(), stride, format) };
                    fb.darken(row, 3, height, 3, 1);
                    assert_eq!(data, expected, "{format:?} {row}+{height}");
                }
            }
        }
    }
}
