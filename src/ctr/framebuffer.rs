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

    #[inline(always)]
    pub fn pixel(&mut self, row: usize, column: usize, color: Color) {
        if row >= HEIGHT || column >= WIDTH {
            return;
        }

        unsafe {
            let ptr = self.ptr(row, column);

            match self.format {
                PixelFormat::Bgr888 => {
                    ptr.write(color.b);
                    ptr.add(1).write(color.g);
                    ptr.add(2).write(color.r);
                }

                PixelFormat::Rgb565 => {
                    let pixel = ((color.r as u16 & 0x1f) << 11)
                        | ((color.g as u16 & 0x3f) << 5)
                        | (color.b as u16 & 0x1f);

                    (ptr as *mut u16).write_unaligned(pixel);
                }

                PixelFormat::Bgr565 => {
                    let pixel = ((color.r as u16 & 0x1f) << 11)
                        | ((color.g as u16 & 0x1f) << 6)
                        | (color.b as u16 & 0x3f);

                    (ptr as *mut u16).write_unaligned(pixel);
                }
            }
        }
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

    #[inline]
    pub fn darken(&mut self, row: usize, column: usize, height: usize, width: usize, level: u32) {
        if row >= HEIGHT || column >= WIDTH || height == 0 || width == 0 {
            return;
        }

        if level == 0 {
            return;
        }

        let end_row = row.saturating_add(height).min(HEIGHT);
        let end_column = column.saturating_add(width).min(WIDTH);

        match self.format {
            PixelFormat::Bgr888 => {
                self.darken_bgr888(row, column, end_row, end_column, level);
            }

            PixelFormat::Rgb565 => {
                self.darken_rgb565(row, column, end_row, end_column, level);
            }

            PixelFormat::Bgr565 => {
                self.darken_bgr565(row, column, end_row, end_column, level);
            }
        }
    }

    #[inline(always)]
    fn darken_bgr888(&mut self, row: usize, column: usize, end_row: usize, end_column: usize, level: u32) {
        if level >= 8 {
            self.rect(
                row,
                column,
                end_row - row,
                end_column - column,
                Color::rgb(0, 0, 0),
            );
            return;
        }

        unsafe {
            for x in column..end_column {
                let mut ptr = self.ptr(row, x);

                for _ in row..end_row {
                    ptr.write(ptr.read() >> level);
                    ptr.add(1).write(ptr.add(1).read() >> level);
                    ptr.add(2).write(ptr.add(2).read() >> level);

                    ptr = ptr.sub(3);
                }
            }
        }
    }

    #[inline(always)]
    fn darken_rgb565(&mut self, row: usize, column: usize, end_row: usize, end_column: usize, level: u32) {
        if level >= 6 {
            self.rect(
                row,
                column,
                end_row - row,
                end_column - column,
                Color::rgb(0, 0, 0),
            );
            return;
        }

        unsafe {
            for x in column..end_column {
                let mut ptr = self.ptr(row, x) as *mut u16;

                for _ in row..end_row {
                    let pixel = ptr.read_unaligned();

                    let r = (pixel >> 11) & 0x1f;
                    let g = (pixel >> 5) & 0x3f;
                    let b = pixel & 0x1f;

                    let pixel = ((r >> level) << 11) | ((g >> level) << 5) | (b >> level);

                    ptr.write_unaligned(pixel);
                    ptr = ptr.sub(1);
                }
            }
        }
    }

    #[inline(always)]
    fn darken_bgr565(&mut self, row: usize, column: usize, end_row: usize, end_column: usize, level: u32) {
        if level >= 6 {
            self.rect(
                row,
                column,
                end_row - row,
                end_column - column,
                Color::rgb(0, 0, 0),
            );
            return;
        }

        unsafe {
            for x in column..end_column {
                let mut ptr = self.ptr(row, x) as *mut u16;

                for _ in row..end_row {
                    let pixel = ptr.read_unaligned();

                    let r = (pixel >> 11) & 0x1f;
                    let b = (pixel >> 6) & 0x1f;
                    let g = pixel & 0x3f;

                    let pixel = ((r >> level) << 11) | ((b >> level) << 6) | (g >> level);

                    ptr.write_unaligned(pixel);
                    ptr = ptr.sub(1);
                }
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

        for y in 0..max_y {
            let bits = unsafe { *glyph.get_unchecked(y) };
            let mut mask = 0x80u8;

            for x in 0..max_x {
                if bits & mask != 0 {
                    self.pixel(row + y, column + x, color);
                }

                mask >>= 1;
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
}
