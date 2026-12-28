pub mod overlay;
pub mod settings;

use std::{cell::{Cell, RefCell}, f32::consts::FRAC_1_SQRT_2, ops::Range, ptr::null_mut, slice::from_raw_parts_mut};

use windows::{
    Win32::{
        Foundation::{COLORREF, RECT, SIZE},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::{HTCAPTION, HTCLOSE, HTMENU, HTMINBUTTON, HTNOWHERE},
    },
    core::{PCWSTR, Result, w},
};

use crate::sensors::{Memory, Part, Reading};

/// Size at 96 dpi (222×346 card + soft drop-shadow margin). All coordinates below are in the same unit.
pub const WIDTH: i32 = 238;
pub const HEIGHT: i32 = 362;

const OX: f32 = 8.0;
const OY: f32 = 6.0;
const CW: f32 = 222.0;
const CH: f32 = 346.0;
const CR: f32 = 20.0;

const CARD_ALPHA: f32 = 0.96;
const GLASS: u32 = (CARD_ALPHA * 255.0 + 0.5) as u32;

/// Left, top, right and bottom
type Area = [f32; 4];
/// CPU and RTX 5060
const HERO_CARDS: [(Area, &str); 2] = [
    ([OX + 12.0, OY + 36.0, OX + 210.0, OY + 120.0], "CPU"),
    ([OX + 12.0, OY + 128.0, OX + 210.0, OY + 212.0], "RTX 5060"),
];
const MEMORY_CARD: Area = [OX + 12.0, OY + 220.0, OX + 210.0, OY + 284.0];
const VRAM_ROW: Area = [OX + 22.0, OY + 226.0, OX + 200.0, OY + 250.0];
const RAM_ROW: Area = [OX + 22.0, OY + 253.5, OX + 200.0, OY + 277.5];
const IGPU_CARD: Area = [OX + 12.0, OY + 292.0, OX + 210.0, OY + 334.0];

const BG_TOP: u32 = 0x121821;
const BG_BOTTOM: u32 = 0x0b0f15;
const TILE_HERO: u32 = 0x151c25;
const TILE_SUB: u32 = 0x131922;
const TILE_BORDER: u32 = 0x262e39;
const TRACK: u32 = 0x262e38;

const INK: u32 = 0xf4f7fa;
const WHITE: u32 = 0xffffff;
const SILVER: u32 = 0xd4e0ea;
const MUTED: u32 = 0x8d9eae;
const DIM: u32 = 0x6e8092;
const BTN_HOVER: u32 = 0x2e3b49;
const RED: u32 = 0xe53945;
const MISSING: &str = "–";

/// The buttons by their Windows names, each with its place in the header bar. The first one opens the settings.
/// Odd dimensions (23×19) center the `–` and `×` glyphs cleanly on pixel centers at 96 dpi.
const BUTTONS: [(u32, Area); 3] = [
    (HTMENU, [OX + 132.0, OY + 8.0, OX + 155.0, OY + 27.0]),
    (HTMINBUTTON, [OX + 158.0, OY + 8.0, OX + 181.0, OY + 27.0]),
    (HTCLOSE, [OX + 184.0, OY + 8.0, OX + 207.0, OY + 27.0]),
];
const ALL_BUTTONS: Area = [OX + 132.0, OY + 8.0, OX + 207.0, OY + 27.0];

type Font = (f32, PCWSTR);
const HEADER_FONT: Font = (11.5, w!("Bahnschrift SemiBold"));
const LABEL_FONT: Font = (12.0, w!("Bahnschrift SemiBold"));
const SUB_FONT: Font = (13.0, w!("Bahnschrift"));
const VALUE_FONT: Font = (13.5, w!("Bahnschrift SemiBold"));
const WATTS_FONT: Font = (14.5, w!("Bahnschrift"));
const USAGE_FONT: Font = (23.0, w!("Bahnschrift SemiBold"));
const USAGE_UNIT_FONT: Font = (14.0, w!("Bahnschrift SemiBold"));
const TEMP_FONT: Font = (40.0, w!("Bahnschrift SemiBold"));
const TEMP_DEG_FONT: Font = (22.0, w!("Bahnschrift"));

/// What is at a point of the widget, as Windows calls it: a button, or a caption to drag the widget by.
pub fn hit(x: f32, y: f32) -> u32 {
    let here = |&(_, [left, top, right, bottom]): &(u32, Area)| (left..right).contains(&x) && (top..bottom).contains(&y);
    BUTTONS.into_iter().find(here).map_or(HTCAPTION, |(button, _)| button)
}

thread_local!(static KEPT: Cell<Option<Canvas>> = const { Cell::new(None) });

/// Draws what is new since the last call into a bitmap with transparency, and passes that to `show` with the area to
/// copy from it. Nothing new, no `show`. `mouse` is what the mouse is on, see `hit`.
pub fn paint(dpi: u32, reading: &Reading, mouse: u32, show: impl FnOnce(HDC, SIZE, RECT) -> Result<()>) -> Result<()> {
    // Taken out while in use, because `show` may make Windows ask for another size, which paints again.
    let mut canvas = match KEPT.take() {
        Some(canvas) if canvas.dpi == dpi => canvas,
        _ => Canvas::new(dpi)?,
    };
    if let Some(changed) = canvas.draw(rounded(reading), mouse) {
        show(canvas.bitmap.dc, canvas.bitmap.size, changed)?;
    }
    KEPT.set(Some(canvas));
    Ok(())
}

/// Frees the bitmap, so that the next `paint` draws everything.
pub fn forget() {
    KEPT.take();
}

/// The reading as the widget writes it. As long as that stays the same, there is nothing to draw.
fn rounded(reading: &Reading) -> Reading {
    let whole = |value: Option<f32>| value.filter(|v| v.is_finite()).map(f32::round_ties_even);
    let part = |p: Part| Part { usage: whole(p.usage), temp: whole(p.temp), watts: whole(p.watts) };
    let memory = |memory: Option<Memory>| {
        let valid = memory.filter(|m| m.used.is_finite() && m.total.is_finite() && m.total > 0.0);
        valid.map(|m| Memory { used: (m.used * 10.0).round_ties_even() / 10.0, ..m })
    };
    Reading { cpu: part(reading.cpu), gpu: part(reading.gpu), igpu: part(reading.igpu), vram: memory(reading.vram), ram: memory(reading.ram), ..*reading }
}

/// 0xAARRGGBB pixels that Windows can read from and write to
struct Bitmap {
    dc: HDC,
    handle: HBITMAP,
    bits: *mut u32,
    size: SIZE,
}

impl Bitmap {
    fn new(size: SIZE) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy, // top-down
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = null_mut();
            let handle = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, handle.into());
            Ok(Self { dc, handle, bits: bits.cast(), size })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { from_raw_parts_mut(self.bits, (self.size.cx * self.size.cy) as usize) }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.handle.into());
        }
    }
}

/// A letter as Windows draws it
struct Glyph {
    font: Font,
    letter: char,
    /// How far it moves the pen
    advance: i32,
    /// Its place, seen from the pen on the baseline
    area: RECT,
    /// How much of each pixel in there it covers
    cover: Vec<u8>,
    /// The same for its dark edge, which only the overlay has, see `Canvas::draw_cells`
    edge: Vec<u8>,
}

/// Everything is drawn here, pixel by pixel, because Direct2D would cost 5 MB and a dozen threads. Windows only draws
/// each letter once.
struct Canvas {
    bitmap: Bitmap,
    dpi: u32,
    scale: f32,
    /// The same without the numbers, the light of the hero cards and the transparency
    still: Vec<u32>,
    /// How much of the colour of its temperature each pixel of a hero card takes on
    glow: [Vec<u8>; 2],
    /// What the bitmap shows, see `draw`
    shown: Option<(Reading, u32)>,
    glyphs: Vec<Glyph>,
    /// Where Windows draws a new letter, and with which font
    letter: Bitmap,
    pen: Option<(Font, HFONT)>,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        self.pen_for(None);
    }
}

impl Canvas {
    fn new(dpi: u32) -> Result<Self> {
        let mut canvas = Self::blank(dpi, WIDTH, HEIGHT, TEMP_FONT)?;
        canvas.still = vec![0; canvas.bitmap.pixels().len()];
        canvas.draw_still();
        Ok(canvas)
    }

    /// `largest` is the largest font that it will need.
    fn blank(dpi: u32, width: i32, height: i32, largest: Font) -> Result<Self> {
        let scale = dpi as f32 / 96.0;
        let bitmap = Bitmap::new(pixel_size(dpi, width, height))?;
        let side = (2.0 * largest.0 * scale) as i32;
        let letter = Bitmap::new(SIZE { cx: side, cy: side })?;
        unsafe {
            SetBkMode(letter.dc, TRANSPARENT);
            SetTextColor(letter.dc, COLORREF(WHITE));
            SetTextAlign(letter.dc, TA_BASELINE);
        }
        Ok(Self { bitmap, dpi, scale, still: Vec::new(), glow: Default::default(), shown: None, glyphs: Vec::new(), letter, pen: None })
    }

    /// Draws what never changes.
    fn draw_still(&mut self) {
        let whole = self.whole();
        self.fill_background(whole);

        // Outer specular border (top-lit rim)
        self.fill_box([OX, OY, OX + CW, OY + CH], CR, outer_rim, |d| (d + 0.6).abs() - 0.65);

        // Header bar: chip icon + HARDWARE label
        self.header();

        // Hero cards: CPU & RTX 5060, once in white light and once without
        for (at, (card, name)) in HERO_CARDS.into_iter().enumerate() {
            let rect = self.rect(card);
            self.hero_still(card, name, WHITE);
            self.keep(rect);
            self.fill_background(rect);
            self.hero_still(card, name, 0);
            for row in self.rows(rect) {
                let light = self.still[row.clone()].iter().zip(&self.bitmap.pixels()[row]).map(|(lit, dark)| (lit - dark) as u8);
                self.glow[at].extend(light);
            }
        }

        // Memory card: VRAM + RAM
        self.tile_box(MEMORY_CARD, 12.0, TILE_SUB);
        for ([x, y, ..], label) in [(VRAM_ROW, "VRAM"), (RAM_ROW, "RAM")] {
            self.text(label, x + 2.0, y + 12.5, LABEL_FONT, TA_LEFT, MUTED);
            self.track(x + 2.0, y + 18.5, 174.0, 4.5);
        }

        // Compact iGPU card
        let [x, y, ..] = IGPU_CARD;
        self.tile_box(IGPU_CARD, 11.0, TILE_SUB);
        self.text("iGPU", x + 21.0, y + 19.5, LABEL_FONT, TA_LEFT, MUTED);
        self.track(x + 12.0, y + 29.0, 174.0, 4.0);
        self.keep(whole);

        // Cut out outer silhouette with smooth anti-aliased drop shadow & smoked-glass alpha
        self.cut_out_with_shadow();
    }

    /// Draws the parts that have changed since the last call, or all of them, and returns the area around them.
    fn draw(&mut self, reading: Reading, mouse: u32) -> Option<RECT> {
        let Reading { cpu, gpu, igpu, vram, ram, .. } = reading;
        let before = self.shown.replace((reading, mouse));
        let all = before.is_none();
        let (old, old_mouse) = before.unwrap_or_default();

        let parts: [(bool, Area, &dyn Fn(&mut Self)); 6] = [
            (mouse != old_mouse, ALL_BUTTONS, &|canvas| canvas.buttons(mouse)),
            (cpu != old.cpu, HERO_CARDS[0].0, &|canvas| canvas.hero_values(0, cpu)),
            (gpu != old.gpu, HERO_CARDS[1].0, &|canvas| canvas.hero_values(1, gpu)),
            (vram != old.vram, VRAM_ROW, &|canvas| canvas.memory_values(VRAM_ROW, vram, true)),
            (ram != old.ram, RAM_ROW, &|canvas| canvas.memory_values(RAM_ROW, ram, false)),
            (igpu != old.igpu, IGPU_CARD, &|canvas| canvas.igpu_values(igpu)),
        ];
        let mut changed = RECT::default();
        for (is_new, area, draw) in parts {
            if all || is_new {
                let rect = self.rect(area);
                self.restore(rect);
                draw(self);
                self.glaze(rect);
                let so_far = changed;
                let _ = unsafe { UnionRect(&mut changed, &so_far, &rect) };
            }
        }
        if all {
            return Some(self.whole());
        }
        (changed != RECT::default()).then_some(changed)
    }

    fn whole(&self) -> RECT {
        RECT { left: 0, top: 0, right: self.bitmap.size.cx, bottom: self.bitmap.size.cy }
    }

    /// The pixels of an area and its soft edge
    fn rect(&self, area: Area) -> RECT {
        let [left, top, right, bottom] = area.map(|edge| edge * self.scale);
        let soft = self.scale;
        RECT { left: (left - soft).floor() as i32, top: (top - soft).floor() as i32, right: (right + soft).ceil() as i32, bottom: (bottom + soft).ceil() as i32 }
    }

    /// Where the rows of `rect` are in the bitmap
    fn rows(&self, rect: RECT) -> impl Iterator<Item = Range<usize>> + use<> {
        let width = self.bitmap.size.cx;
        (rect.top..rect.bottom).map(move |row| (row * width + rect.left) as usize..(row * width + rect.right) as usize)
    }

    /// Makes what is drawn now part of `still`.
    fn keep(&mut self, rect: RECT) {
        for row in self.rows(rect) {
            self.still[row.clone()].copy_from_slice(&self.bitmap.pixels()[row]);
        }
    }

    /// Takes the numbers away again.
    fn restore(&mut self, rect: RECT) {
        for row in self.rows(rect) {
            self.bitmap.pixels()[row.clone()].copy_from_slice(&self.still[row]);
        }
    }

    /// Makes an area as transparent as the rest of the smoked glass.
    fn glaze(&mut self, rect: RECT) {
        for row in self.rows(rect) {
            self.bitmap.pixels()[row].iter_mut().for_each(|pixel| *pixel = premul(*pixel, GLASS) | GLASS << 24);
        }
    }

    /// Base vertical obsidian gradient
    fn fill_background(&mut self, rect: RECT) {
        let scale = self.scale;
        for (y, row) in (rect.top..).zip(self.rows(rect)) {
            let ly = (y as f32 + 0.5) / scale - OY;
            self.bitmap.pixels()[row].fill(mix(BG_TOP, BG_BOTTOM, (ly / CH).clamp(0.0, 1.0)));
        }
    }

    fn header(&mut self) {
        // Minimal chip icon at local (16..26, 13..23)
        let (x, y) = (OX + 16.0, OY + 13.0);
        self.fill_box([x, y, x + 10.0, y + 10.0], 2.5, |_| DIM, |d| d.abs() - 0.7);
        self.fill_box([x + 3.0, y + 3.0, x + 7.0, y + 7.0], 1.0, |_| DIM, |d| d);

        self.text("HARDWARE", OX + 33.0, OY + 22.0, HEADER_FONT, TA_LEFT, DIM);
    }

    /// A hero card without its numbers, in the light of a colour
    fn hero_still(&mut self, card: Area, name: &str, color: u32) {
        let [x, y, ..] = card;
        // Recessed tile fill with soft radial thermal wash clipped cleanly to the rounded tile
        self.shade_box(card, 12.0, TILE_HERO, color, |px, py| {
            let (dx, dy) = ((px - (x + 34.0)) / 88.0, (py - (y + 42.0)) / 54.0);
            let t = (1.0 - (dx * dx + dy * dy).sqrt()).max(0.0);
            0.17 * t * t
        });
        self.fill_box(card, 12.0, |_| TILE_BORDER, |d| (d + 0.5).abs() - 0.5);
        self.text(name, x + 14.0, y + 21.0, LABEL_FONT, TA_LEFT, MUTED);
        self.track(x + 14.0, y + 69.0, 171.0, 5.0);
    }

    fn hero_values(&mut self, at: usize, Part { usage, temp, watts }: Part) {
        let card = HERO_CARDS[at].0;
        let [x, y, ..] = card;
        let color = temp.map_or(INK, heat);

        // The light of the temperature, and its glowing accent spine at the left (3.5 × 60, rx = 1.75)
        let rect = self.rect(card);
        let light = temp.map_or(TILE_HERO, heat);
        for (row, glow) in self.rows(rect).zip(self.glow[at].chunks((rect.right - rect.left) as usize)) {
            for (pixel, &glow) in self.bitmap.pixels()[row].iter_mut().zip(glow) {
                *pixel += weigh(0, light, glow as u32, 128);
            }
        }
        self.fill_box([x, y + 12.0, x + 3.5, y + 72.0], 1.75, |_| color, |d| d);

        // Header row: watts, next to the component name
        self.text(&whole(watts, " W"), x + 185.0, y + 21.0, WATTS_FONT, TA_RIGHT, SILVER);

        // Main row: hero temperature (with crisp superscript °) + usage %
        if let Some(temp) = temp {
            let num = format!("{temp:.0}");
            let num_w = self.measure(&num, TEMP_FONT) as f32 / self.scale;
            self.text(&num, x + 14.0, y + 60.0, TEMP_FONT, TA_LEFT, WHITE);
            self.text("°", x + 14.0 + num_w + 1.0, y + 45.5, TEMP_DEG_FONT, TA_LEFT, MUTED);
        } else {
            self.text(MISSING, x + 14.0, y + 60.0, TEMP_FONT, TA_LEFT, WHITE);
        }

        if let Some(usage) = usage {
            let num = format!("{usage:.0}");
            let pct_w = self.measure("%", USAGE_UNIT_FONT) as f32 / self.scale;
            self.text("%", x + 185.0, y + 58.0, USAGE_UNIT_FONT, TA_RIGHT, color);
            self.text(&num, x + 185.0 - pct_w - 0.5, y + 58.0, USAGE_FONT, TA_RIGHT, color);
        } else {
            self.text(MISSING, x + 185.0, y + 58.0, USAGE_FONT, TA_RIGHT, color);
        }

        // Sleek horizontal gradient usage bar (171 × 5)
        let start = mix(TILE_HERO, color, 0.55);
        self.gradient_bar(x + 14.0, y + 69.0, 171.0, 5.0, usage.unwrap_or(0.0), start, color);
    }

    fn memory_values(&mut self, [x, y, ..]: Area, memory: Option<Memory>, is_vram: bool) {
        let pct = memory.map_or(0.0, |m| (100.0 * m.used / m.total).clamp(0.0, 100.0));
        let (from, to) = mem_gradient(pct, is_vram);
        self.text(&memory.map_or(MISSING.into(), gigabytes), x + 176.0, y + 12.5, VALUE_FONT, TA_RIGHT, INK);
        self.gradient_bar(x + 2.0, y + 18.5, 174.0, 4.5, pct, from, to);
    }

    fn igpu_values(&mut self, Part { usage, temp, watts }: Part) {
        let [x, y, ..] = IGPU_CARD;
        let color = temp.map_or(INK, heat);

        // Thermal live dot
        let (dx, dy) = (x + 13.0, y + 15.5);
        self.fill([dx - 3.0, dy - 3.0, dx + 3.0, dy + 3.0], color, |px, py| length(px - dx, py - dy) - 2.8);

        // Left: %, after the label
        self.text(&whole(usage, "%"), x + 53.0, y + 19.5, VALUE_FONT, TA_LEFT, color);

        // Right: temp° ~wattsW
        let temp_str = whole(temp, "°");
        let watts_str = watts.map_or(MISSING.into(), |w| format!("~{w:.0}W"));
        let right_text = format!("{temp_str}  {watts_str}");
        self.text(&right_text, x + 186.0, y + 19.5, SUB_FONT, TA_RIGHT, SILVER);

        // Sleek bottom bar
        let start = mix(TILE_SUB, color, 0.55);
        self.gradient_bar(x + 12.0, y + 29.0, 174.0, 4.0, usage.unwrap_or(0.0), start, color);
    }

    fn tile_box(&mut self, area: Area, r: f32, color: u32) {
        self.fill_box(area, r, |_| color, |d| d);
        self.fill_box(area, r, |_| TILE_BORDER, |d| (d + 0.5).abs() - 0.5);
    }

    /// The dark background of a bar
    fn track(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.fill_box([x, y, x + w, y + h], h / 2.0, |_| TRACK, |d| d);
    }

    /// The lit part of a bar, with a horizontal gradient
    fn gradient_bar(&mut self, x: f32, y: f32, w: f32, h: f32, percent: f32, from: u32, to: u32) {
        let pct = percent.clamp(0.0, 100.0);
        if pct > 0.0 {
            let fill_w = (w * pct / 100.0).max(h);
            self.shade_box([x, y, x + fill_w, y + h], h / 2.0, from, to, |px, _| ((px - x) / fill_w).clamp(0.0, 1.0));
        }
    }

    /// Without the mouse on the widget, only the one for the settings shows.
    fn buttons(&mut self, mouse: u32) {
        for (button, area) in BUTTONS {
            if mouse == HTNOWHERE && button != HTMENU {
                continue;
            }
            let [left, top, right, bottom] = area;
            let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
            let mut color = if mouse == HTNOWHERE { DIM } else { MUTED };
            if button == mouse {
                color = WHITE;
                let back = if button == HTCLOSE { RED } else { BTN_HOVER };
                self.fill_box(area, 6.0, |_| back, |d| d);
            }
            let line = |along: f32, across: f32, half: f32| (along.abs() - half).max(across.abs() - 0.8);
            if button == HTMENU {
                self.fill(area, color, |px, py| gear(px - x, py - y));
            } else if button == HTMINBUTTON {
                self.fill(area, color, |px, py| line(px - x, py - y, 4.0));
            } else {
                let cross = |px: f32, py: f32| {
                    let (down, up) = ((px - x + py - y) * FRAC_1_SQRT_2, (px - x - py + y) * FRAC_1_SQRT_2);
                    line(down, up, 4.6).min(line(up, down, 4.6))
                };
                self.fill(area, color, cross);
            }
        }
    }

    /// Gets a font ready for new letters. Making one takes Windows longer than drawing with it.
    fn pen_for(&mut self, font: Option<Font>) {
        if self.pen.map(|pen| pen.0) == font {
            return;
        }
        unsafe {
            if let Some((_, old)) = self.pen.take() {
                SelectObject(self.letter.dc, GetStockObject(SYSTEM_FONT));
                let _ = DeleteObject(old.into());
            }
            if let Some(font) = font {
                let height = -(font.0 * self.scale).round() as i32;
                let made = CreateFontW(
                    height, 0, 0, 0, 0, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, font.1,
                );
                SelectObject(self.letter.dc, made.into());
                self.pen = Some((font, made));
            }
        }
    }

    /// Where a letter is in `glyphs`, after drawing it if it is new
    fn glyph(&mut self, font: Font, letter: char) -> usize {
        if let Some(at) = self.glyphs.iter().position(|glyph| glyph.letter == letter && glyph.font == font) {
            return at;
        }
        self.pen_for(Some(font));
        let (dc, side) = (self.letter.dc, self.letter.size.cx);
        let (pen, baseline) = (side / 4, side * 3 / 4);
        let (mut utf16, mut extent) = ([0; 2], SIZE::default());
        let text = letter.encode_utf16(&mut utf16);
        self.letter.pixels().fill(0);
        unsafe {
            let _ = TextOutW(dc, pen, baseline, text);
            let _ = GetTextExtentPoint32W(dc, text, &mut extent);
            let _ = GdiFlush();
        }

        let mut area = RECT { left: side, top: side, right: 0, bottom: 0 };
        for (at, _) in self.letter.pixels().iter().enumerate().filter(|(_, pixel)| **pixel != 0) {
            let (x, y) = (at as i32 % side, at as i32 / side);
            area = RECT { left: area.left.min(x), top: area.top.min(y), right: area.right.max(x + 1), bottom: area.bottom.max(y + 1) };
        }
        let mut cover = Vec::new();
        for y in area.top..area.bottom {
            let row = &self.letter.pixels()[(y * side) as usize..][area.left as usize..area.right as usize];
            cover.extend(row.iter().map(|&white| white as u8));
        }
        let _ = unsafe { OffsetRect(&mut area, -pen, -baseline) };
        self.glyphs.push(Glyph { font, letter, advance: extent.cx, area, cover, edge: Vec::new() });
        self.glyphs.len() - 1
    }

    /// The width of a text in pixels
    fn measure(&mut self, text: &str, font: Font) -> i32 {
        let advance = |letter| {
            let at = self.glyph(font, letter);
            self.glyphs[at].advance
        };
        text.chars().map(advance).sum()
    }

    /// `align` says where `x` is on the text: at its left or its right.
    fn text(&mut self, text: &str, x: f32, baseline: f32, font: Font, align: TEXT_ALIGN_OPTIONS, color: u32) {
        // rounded down, as Windows does it
        self.letters(text, x, baseline, font, align, |glyph| (glyph.area, &glyph.cover), |pixel, cover| *pixel = weigh(*pixel, color, cover as u32 + 1, 0));
    }

    /// Goes through the pixels of a text. `shape` says what to take from each letter: an area, and a value for each pixel
    /// in there.
    fn letters(&mut self, text: &str, x: f32, baseline: f32, font: Font, align: TEXT_ALIGN_OPTIONS, shape: impl Fn(&Glyph) -> (RECT, &[u8]), draw: impl Fn(&mut u32, u8)) {
        let (mut pen, baseline) = ((x * self.scale).round() as i32, (baseline * self.scale).round() as i32);
        if align == TA_RIGHT {
            pen -= self.measure(text, font);
        }
        let SIZE { cx, cy } = self.bitmap.size;
        for letter in text.chars() {
            let at = self.glyph(font, letter);
            let (area, values) = shape(&self.glyphs[at]);
            let (left, width) = (pen + area.left, (area.right - area.left).max(1) as usize);
            for (row, values) in (baseline + area.top..).zip(values.chunks(width)) {
                // A name that the user has typed may hold letters of any height and width.
                if !(0..cy).contains(&row) || left >= cx {
                    continue;
                }
                let pixels = &mut self.bitmap.pixels()[(row * cx + left.max(0)) as usize..((row + 1) * cx) as usize];
                let shown = values.iter().skip(left.min(0).unsigned_abs() as usize);
                pixels.iter_mut().zip(shown).filter(|(_, value)| **value > 0).for_each(|(pixel, &value)| draw(pixel, value));
            }
            pen += self.glyphs[at].advance;
        }
    }

    /// Fills a shape with smooth edges.
    fn fill(&mut self, area: Area, color: u32, distance: impl Fn(f32, f32) -> f32) {
        let rect = self.rect(area);
        for row in rect.top..rect.bottom {
            self.cover(row, rect, 0..0, &distance, |_, pixels, coverage| blend(pixels, color, coverage));
        }
    }

    /// Fills a rounded box, or a line along its edge: `shape` turns the distance from the box into that from the shape.
    fn fill_box(&mut self, area: Area, r: f32, color: impl Fn(f32) -> u32, shape: impl Fn(f32) -> f32) {
        let (rect, flat, scale) = (self.rect(area), self.flat(area, r), self.scale);
        for row in rect.top..rect.bottom {
            let color = color((row as f32 + 0.5) / scale);
            self.cover(row, rect, flat.clone(), |px, py| shape(box_distance(px, py, area, r)), |_, pixels, coverage| blend(pixels, color, coverage));
        }
    }

    /// Fills a rounded box with a blend of two colours, `share` being the part of the second one at each point.
    fn shade_box(&mut self, area: Area, r: f32, from: u32, to: u32, share: impl Fn(f32, f32) -> f32) {
        let (rect, flat, scale) = (self.rect(area), self.flat(area, r), self.scale);
        let mut colors = vec![0; (rect.right - rect.left) as usize];
        for row in rect.top..rect.bottom {
            let py = (row as f32 + 0.5) / scale;
            for (column, color) in (rect.left..).zip(&mut colors) {
                let weight = share((column as f32 + 0.5) / scale, py) * 256.0 + 0.5;
                // Unchecked, because only then the compiler does four pixels at once. A share is from 0 to 1.
                *color = weigh(from, to, unsafe { weight.to_int_unchecked::<i32>() } as u32, 128);
            }
            self.cover(row, rect, flat.clone(), |px, py| box_distance(px, py, area, r), |at, pixels, coverage| {
                let colors = &colors[at..at + pixels.len()];
                if coverage == 1.0 {
                    pixels.copy_from_slice(colors);
                } else {
                    pixels.iter_mut().zip(colors).for_each(|(pixel, &color)| *pixel = mix(*pixel, color, coverage));
                }
            });
        }
    }

    /// The columns between the round corners of a box. In each row they are all covered alike.
    fn flat(&self, [left, _, right, _]: Area, r: f32) -> Range<i32> {
        ((left + r) * self.scale).ceil() as i32..((right - r) * self.scale).floor() as i32
    }

    /// Cuts out the rounded card silhouette with smoked-glass alpha inside and a smooth Porter-Duff drop shadow outside.
    fn cut_out_with_shadow(&mut self) {
        let (w, h, scale) = (self.bitmap.size.cx as usize, self.bitmap.size.cy as usize, self.scale);
        let pixels = self.bitmap.pixels();

        for row in 0..h {
            let py = (row as f32 + 0.5) / scale;
            let base = row * w;
            let in_mid_y = py >= OY + CR && py <= OY + CH - CR;
            let in_inner_y = py >= OY + 1.0 && py <= OY + CH - 1.0;
            // Fast path: pixels strictly inside the rounded rect's two inner axis-aligned rectangles need no SDF sqrt.
            let inside = |col: &usize| {
                let px = (*col as f32 + 0.5) / scale;
                (in_mid_y && px >= OX + 1.0 && px <= OX + CW - 1.0) || (in_inner_y && px >= OX + CR && px <= OX + CW - CR)
            };
            let start = (0..w).find(inside).unwrap_or(w);
            let end = (start..w).rfind(inside).map_or(start, |last| last + 1);
            for pixel in &mut pixels[base + start..base + end] {
                *pixel = premul(*pixel, GLASS) | (GLASS << 24);
            }
            for col in (0..start).chain(end..w) {
                let px = (col as f32 + 0.5) / scale;
                let d = rounded_rect(px - OX, py - OY, CW, CH, CR);
                let cov = (0.5 - d * scale).clamp(0.0, 1.0);
                if cov == 1.0 {
                    pixels[base + col] = premul(pixels[base + col], GLASS) | (GLASS << 24);
                } else {
                    // Soft downward-offset ambient drop shadow outside the card (fades to 0 before bitmap edges at all DPIs)
                    let ds = rounded_rect(px - OX, py - (OY + 3.0), CW, CH, CR).max(0.0);
                    let shadow = if ds < 6.0 {
                        let t = 1.0 - ds / 6.0;
                        0.46 * t * t * t
                    } else {
                        0.0
                    };
                    if cov == 0.0 {
                        let a = (shadow * 255.0 + 0.5) as u32;
                        pixels[base + col] = a << 24; // premultiplied black shadow (0 when a == 0)
                    } else {
                        // Smooth anti-aliased edge of card composited OVER black drop shadow
                        let src_a = cov * CARD_ALPHA;
                        let out_a = ((src_a + (1.0 - src_a) * shadow) * 255.0 + 0.5) as u32;
                        let src_a_u32 = (src_a * 255.0 + 0.5) as u32;
                        pixels[base + col] = premul(pixels[base + col], src_a_u32) | (out_a << 24);
                    }
                }
            }
        }
    }

    /// Tells `draw` how much of the pixels in a row of `rect` a shape covers, from 0 to 1, run by run: as many pixels at
    /// once as the distance to its edge allows. The first number is where in the row the run starts.
    fn cover(&mut self, row: i32, rect: RECT, flat: Range<i32>, distance: impl Fn(f32, f32) -> f32, mut draw: impl FnMut(usize, &mut [u32], f32)) {
        let (scale, start) = (self.scale, row * self.bitmap.size.cx);
        let y = (row as f32 + 0.5) / scale;
        let mut column = rect.left;
        while column < rect.right {
            let outside = distance((column as f32 + 0.5) / scale, y) * scale;
            let run = if flat.contains(&column) { flat.end - column } else { (outside.abs() + 0.5) as i32 };
            let run = run.clamp(1, rect.right - column);
            let pixels = &mut self.bitmap.pixels()[(start + column) as usize..][..run as usize];
            draw((column - rect.left) as usize, pixels, (0.5 - outside).clamp(0.0, 1.0));
            column += run;
        }
    }

}

/// In pixels
fn pixel_size(dpi: u32, width: i32, height: i32) -> SIZE {
    let pixels = |length: i32| (length * dpi as i32 / 96).max(1);
    SIZE { cx: pixels(width), cy: pixels(height) }
}

fn blend(pixels: &mut [u32], color: u32, coverage: f32) {
    if coverage == 1.0 {
        pixels.fill(color);
    } else if coverage > 0.0 {
        pixels.iter_mut().for_each(|pixel| *pixel = mix(*pixel, color, coverage));
    }
}

/// Distance to a gear wheel around `(0, 0)`: a ring with eight teeth
fn gear(x: f32, y: f32) -> f32 {
    let step = std::f32::consts::FRAC_PI_4;
    let (sin, cos) = ((y.atan2(x) / step).round() * step).sin_cos();
    let (along, across) = (x * cos + y * sin, y * cos - x * sin); // seen from the nearest tooth
    let tooth = ((along - 5.2).abs() - 1.1).max(across.abs() - 1.1);
    ((length(x, y) - 3.6).abs() - 1.1).min(tooth)
}

/// Signed distance to a rounded box
fn box_distance(x: f32, y: f32, [left, top, right, bottom]: Area, r: f32) -> f32 {
    rounded_rect(x - left, y - top, right - left, bottom - top, r)
}

/// Signed distance to a rounded rectangle with top-left `(0, 0)`, size `(w, h)`, and corner radius `r`.
fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (hx, hy) = (w * 0.5 - r, h * 0.5 - r);
    let (qx, qy) = ((x - w * 0.5).abs() - hx, (y - h * 0.5).abs() - hy);
    length(qx.max(0.0), qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn length(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// Exact integer premultiplication of `0x00RRGGBB` by `alpha` (`0..=255`), matching `(c * alpha + 127) / 255`.
#[inline(always)]
fn premul(rgb: u32, alpha: u32) -> u32 {
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    let scale = |c: u32| {
        let t = c * alpha + 128;
        (t + (t >> 8)) >> 8
    };
    (scale(r) << 16) | (scale(g) << 8) | scale(b)
}

/// Blends two colours, `share` being the part of the second one.
#[inline(always)]
fn mix(from: u32, to: u32, share: f32) -> u32 {
    let w = if share.is_finite() { (share.clamp(0.0, 1.0) * 256.0 + 0.5) as u32 } else { 0 };
    if w == 0 {
        return from;
    }
    if w >= 256 {
        return to;
    }
    weigh(from, to, w, 128)
}

/// Blends two colours by `weight` 256ths of the second one.
#[inline(always)]
fn weigh(from: u32, to: u32, weight: u32, round: u32) -> u32 {
    let channel = |shift: u32| ((from >> shift & 0xff) * (256 - weight) + (to >> shift & 0xff) * weight + round) >> 8 << shift;
    channel(24) | channel(16) | channel(8) | channel(0)
}

fn gradient(stops: &[(f32, u32)], at: f32) -> u32 {
    if !at.is_finite() {
        return stops[0].1;
    }
    let next = stops.iter().position(|stop| stop.0 >= at).unwrap_or(stops.len() - 1).max(1);
    let ((start, from), (end, to)) = (stops[next - 1], stops[next]);
    mix(from, to, ((at - start) / (end - start)).clamp(0.0, 1.0))
}

/// Modern Cyan → Sky → Gold → Amber → Orange → Crimson thermal ramp.
fn heat(celsius: f32) -> u32 {
    gradient(
        &[
            (42.0, 0x67e8f9),
            (56.0, 0x93d9fc),
            (66.0, 0xfcd376),
            (76.0, 0xf99d3f),
            (84.0, 0xf7663a),
            (92.0, 0xf03848),
        ],
        celsius,
    )
}

/// Horizontal bar gradient for VRAM and RAM, shifting to amber/crimson when nearly full.
fn mem_gradient(percent: f32, is_vram: bool) -> (u32, u32) {
    if percent >= 90.0 {
        (0xfb923c, 0xf43f5e)
    } else if percent >= 80.0 {
        (0xfbbf24, 0xf97316)
    } else if is_vram {
        (0x38bdf8, 0x818cf8)
    } else {
        (0x5eead4, 0x93c5fd)
    }
}

/// Specular outer rim of the Side Dock card, lit subtly from above.
fn outer_rim(y: f32) -> u32 {
    gradient(&[(OY, 0x454f5b), (OY + CH * 0.4, 0x252d37), (OY + CH, 0x191f28)], y)
}

fn whole(value: Option<f32>, unit: &str) -> String {
    value.map_or(MISSING.into(), |v| format!("{v:.0}{unit}"))
}

/// In MB if there is less than one GB
fn gigabytes(memory: Memory) -> String {
    if memory.total < 1.0 {
        return format!("{:.0}/{:.0} MB", memory.used * 1024.0, memory.total * 1024.0);
    }
    format!("{:.1}/{:.0} GB", memory.used, memory.total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensors::Part;
    use windows::Win32::{
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW},
    };

    fn rgb(dc: HDC, x: i32, y: i32) -> u32 {
        unsafe { GetPixel(dc, x, y) }.0.swap_bytes() >> 8
    }

    #[test]
    fn heat_goes_from_cyan_to_crimson() {
        assert_eq!(heat(30.0), 0x67e8f9);
        assert_eq!(heat(66.0), 0xfcd376);
        assert_eq!(heat(71.0), 0xfbb85b); // halfway between 66 and 76
        assert_eq!(heat(98.0), 0xf03848);
    }

    #[test]
    fn memory_bar_shifts_warm_above_80_and_red_above_90() {
        assert_eq!(mem_gradient(40.0, true), (0x38bdf8, 0x818cf8));
        assert_eq!(mem_gradient(40.0, false), (0x5eead4, 0x93c5fd));
        assert_eq!(mem_gradient(85.0, true), (0xfbbf24, 0xf97316));
        assert_eq!(mem_gradient(95.0, false), (0xfb923c, 0xf43f5e));
    }

    #[test]
    fn values_are_rounded_and_missing_ones_show_a_dash() {
        assert_eq!(whole(Some(80.6), "°"), "81°");
        assert_eq!(whole(None, " W"), "–");
    }

    #[test]
    fn memory_shows_one_decimal_and_a_whole_total() {
        assert_eq!(gigabytes(Memory { used: 6.94, total: 7.96 }), "6.9/8 GB");
        assert_eq!(gigabytes(Memory { used: 0.15, total: 0.5 }), "154/512 MB");
    }

    #[test]
    fn paints_side_dock_at_every_scale() {
        let hot = Part { usage: Some(100.0), temp: Some(95.0), watts: Some(43.0) };
        let reading = Reading { cpu: hot, ..Default::default() };
        for dpi in [96, 192] {
            let scale = dpi as i32 / 96;
            let mut shown = false;
            let show = |dc, size: SIZE, _| {
                shown = true;
                let rgb = |x, y| rgb(dc, x * scale, y * scale);
                assert_eq!((size.cx, size.cy), (WIDTH * scale, HEIGHT * scale));
                assert_eq!(rgb(0, 0), 0, "outer corner outside shadow is transparent");
                let expected_hot = mix(0, 0xf03848, CARD_ALPHA);
                assert_eq!(rgb(21, 78), expected_hot, "CPU thermal accent spine lights up crimson when hot");
                let expected_track = mix(0, TRACK, CARD_ALPHA);
                assert_eq!(rgb(120, 205), expected_track, "idle RTX usage bar stays dark");
                Ok(())
            };
            paint(dpi, &reading, HTNOWHERE, show).unwrap();
            assert!(shown);
        }
    }

    #[test]
    fn the_mouse_finds_the_buttons_and_drags_by_the_rest() {
        assert_eq!([hit(OX + 143.0, OY + 18.0), hit(OX + 170.0, OY + 18.0), hit(OX + 196.0, OY + 18.0)], [HTMENU, HTMINBUTTON, HTCLOSE]);
        assert_eq!([hit(OX + 125.0, OY + 18.0), hit(OX + 215.0, OY + 18.0), hit(OX + 196.0, OY + 35.0)], [HTCAPTION; 3]);
    }

    #[test]
    fn the_buttons_show_only_while_the_mouse_is_on_the_widget() {
        let looks = |mouse| {
            let mut colors = [0; 4];
            let show = |dc, _, _| {
                colors = [(177, 23), (170, 18), (203, 23), (196, 18)].map(|(x, y)| rgb(dc, x, y));
                Ok(())
            };
            paint(96, &Reading::default(), mouse, show).unwrap();
            colors
        };
        let idle = looks(HTNOWHERE);
        let hover_card = looks(HTCAPTION);
        let hover_min = looks(HTMINBUTTON);
        let hover_close = looks(HTCLOSE);
        assert_ne!(hover_card[0], idle[0], "minimize glyph appears on hover");
        assert_eq!(hover_min[0], mix(0, WHITE, CARD_ALPHA));
        assert_eq!(hover_min[1], mix(0, BTN_HOVER, CARD_ALPHA));
        assert_eq!(hover_close[2], mix(0, WHITE, CARD_ALPHA));
        assert_eq!(hover_close[3], mix(0, RED, CARD_ALPHA));
    }

    #[test]
    fn the_gear_for_the_settings_always_shows() {
        let looks = |mouse| {
            let mut colors = [0; 3];
            // the ring to the left and to the right of its middle, and the button behind it
            let show = |dc, _, _| Ok(colors = [(147, 23), (154, 23), (142, 16)].map(|(x, y)| rgb(dc, x, y)));
            paint(96, &Reading::default(), mouse, show).unwrap();
            colors
        };
        let [idle, card, gear] = [HTNOWHERE, HTCAPTION, HTMENU].map(looks);
        assert_eq!([idle[0], card[0], gear[0]], [DIM, MUTED, WHITE].map(|color| mix(0, color, CARD_ALPHA)));
        assert_eq!([idle[1], card[1], gear[1]], [idle[0], card[0], gear[0]]);
        assert!(idle[2] == card[2] && gear[2] == mix(0, BTN_HOVER, CARD_ALPHA));
    }

    #[test]
    fn the_buttons_leave_the_cpu_card_below_them_alone() {
        let reading = Reading {
            cpu: Part { usage: Some(50.0), temp: Some(81.0), watts: Some(43.0) },
            ..Default::default()
        };
        let card_top = |mouse| {
            let mut pixels = Vec::new();
            let show = |dc, _, _| {
                pixels = (42..68).flat_map(|y| (20..218).map(move |x| rgb(dc, x, y))).collect();
                Ok(())
            };
            paint(96, &reading, mouse, show).unwrap();
            pixels
        };
        assert!(card_top(HTMINBUTTON) == card_top(HTNOWHERE) && card_top(HTCLOSE) == card_top(HTNOWHERE));
    }

    #[test]
    fn the_exe_holds_the_logo_in_every_size() {
        let show = |dc, _, _| {
            for size in [16, 24, 32, 48, 64, 256] {
                let logo = unsafe { LoadImageW(Some(GetModuleHandleW(None)?.into()), crate::LOGO, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) }?;
                unsafe { DrawIconEx(dc, 0, 0, HICON(logo.0), size, size, 0, None, DI_NORMAL) }?;
                let _ = unsafe { DestroyIcon(HICON(logo.0)) };
                assert_eq!([rgb(dc, 0, 0), rgb(dc, size / 2, size / 2), rgb(dc, size * 13 / 32, size / 2)], [0, 0x14181b, 0xf4f7f8], "{size}");
            }
            Ok(())
        };
        paint(192, &Reading::default(), HTNOWHERE, show).unwrap();
    }

    const QUIET: Reading = Reading {
        cpu: Part { usage: Some(3.0), temp: Some(45.0), watts: Some(12.0) },
        gpu: Part { usage: Some(0.0), temp: Some(40.0), watts: Some(4.0) },
        igpu: Part { usage: Some(2.0), temp: Some(42.0), watts: Some(0.0) },
        vram: Some(Memory { used: 2.3, total: 8.0 }),
        ram: Some(Memory { used: 13.1, total: 30.7 }),
        more: None,
    };

    #[test]
    fn drawing_only_what_is_new_looks_like_drawing_everything() {
        let steps = [
            (QUIET, HTNOWHERE),
            (Reading { cpu: Part { usage: Some(97.0), ..QUIET.cpu }, ..QUIET }, HTNOWHERE), // no new temperature
            (Reading { cpu: Part { usage: Some(97.0), temp: Some(88.0), watts: Some(54.0) }, ..QUIET }, HTCLOSE),
            (Reading { vram: Some(Memory { used: 7.9, total: 8.0 }), igpu: Part::default(), ..QUIET }, HTCLOSE),
            (Reading { gpu: Part::default(), ram: None, ..QUIET }, HTCAPTION),
            (QUIET, HTNOWHERE),
        ];
        for dpi in [96, 120, 192] {
            let mut window = Vec::new(); // keeps everything outside the changed area, as Windows does
            for (step, (reading, mouse)) in steps.into_iter().enumerate() {
                let mut everything = Canvas::new(dpi).unwrap();
                everything.draw(reading, mouse);
                let show = |dc, size: SIZE, changed: RECT| {
                    window.resize((size.cx * size.cy) as usize, 0);
                    let mut bitmap = DIBSECTION::default();
                    unsafe { GetObjectW(GetCurrentObject(dc, OBJ_BITMAP), size_of::<DIBSECTION>() as i32, Some((&raw mut bitmap).cast())) };
                    let drawn = unsafe { std::slice::from_raw_parts(bitmap.dsBm.bmBits as *const u32, window.len()) };
                    everything.rows(changed).for_each(|row| window[row.clone()].copy_from_slice(&drawn[row]));
                    Ok(())
                };
                paint(dpi, &reading, mouse, show).unwrap();
                assert!(window == everything.bitmap.pixels(), "step {step} at {dpi} dpi");
            }
        }
    }

    #[test]
    fn draws_nothing_while_the_numbers_look_the_same() {
        let shows = |reading: Reading| {
            let mut shown = None;
            paint(96, &reading, HTNOWHERE, |_, _, changed| Ok(shown = Some(changed))).unwrap();
            shown
        };
        assert_eq!(shows(QUIET), Some(RECT { left: 0, top: 0, right: WIDTH, bottom: HEIGHT }));
        assert_eq!(shows(QUIET), None);
        assert_eq!(shows(Reading { cpu: Part { usage: Some(3.4), ..QUIET.cpu }, ram: Some(Memory { used: 13.13, total: 30.7 }), ..QUIET }), None);
        assert_eq!(shows(Reading { cpu: Part { usage: Some(3.6), ..QUIET.cpu }, ..QUIET }), Some(RECT { left: 19, top: 41, right: 219, bottom: 127 }));
        forget();
        assert!(shows(QUIET).is_some_and(|changed| changed.bottom == HEIGHT), "everything again after `forget`");
    }

    #[test]
    fn premultiplied_alpha_and_transparent_outer_edges_hold_across_all_dpis() {
        let reading = Reading {
            cpu: Part { usage: Some(94.0), temp: Some(93.0), watts: Some(68.0) },
            gpu: Part { usage: Some(99.0), temp: Some(86.0), watts: Some(115.0) },
            igpu: Part { usage: Some(42.0), temp: Some(76.0), watts: Some(15.0) },
            vram: Some(Memory { used: 7.7, total: 8.0 }),
            ram: Some(Memory { used: 28.4, total: 31.0 }),
            more: None,
        };
        for dpi in [96u32, 120, 144, 168, 192, 240] {
            for mouse in [HTNOWHERE, HTCAPTION, HTMINBUTTON, HTCLOSE] {
                let mut canvas = Canvas::new(dpi).unwrap();
                canvas.draw(reading, mouse);
                let (w, h) = (canvas.bitmap.size.cx as usize, canvas.bitmap.size.cy as usize);
                let slice = canvas.bitmap.pixels();
                for y in 0..h {
                    for x in 0..w {
                        let px = slice[y * w + x];
                        let (a, r, g, b) = (px >> 24, px >> 16 & 0xff, px >> 8 & 0xff, px & 0xff);
                        assert!(r <= a && g <= a && b <= a, "premultiplied invariant violated at dpi={dpi} ({x},{y}): {px:#010x}");
                        if x == 0 || x == w - 1 || y == 0 || y == h - 1 {
                            assert_eq!(a, 0, "outer edge shadow clipped at dpi={dpi} ({x},{y}): alpha={a}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn survives_nan_infinity_zero_total_and_extreme_readings() {
        let nasty = [
            Reading {
                cpu: Part { usage: Some(f32::NAN), temp: Some(f32::NAN), watts: Some(f32::INFINITY) },
                gpu: Part { usage: Some(-12.0), temp: Some(-5.0), watts: Some(-1.0) },
                igpu: Part { usage: Some(250.0), temp: Some(f32::NEG_INFINITY), watts: Some(f32::NAN) },
                vram: Some(Memory { used: 0.0, total: 0.0 }),
                ram: Some(Memory { used: f32::NAN, total: 31.0 }),
                more: None,
            },
            Reading {
                cpu: Part { usage: Some(100.0), temp: Some(105.0), watts: Some(250.0) },
                gpu: Part { usage: Some(100.0), temp: Some(102.0), watts: Some(450.0) },
                igpu: Part { usage: Some(100.0), temp: Some(99.0), watts: Some(35.0) },
                vram: Some(Memory { used: 24.0, total: 24.0 }),
                ram: Some(Memory { used: 127.9, total: 128.0 }),
                more: None,
            },
        ];
        for r in &nasty {
            paint(96, r, HTCLOSE, |_, size, _| {
                assert_eq!((size.cx, size.cy), (WIDTH, HEIGHT));
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(heat(f32::NAN), 0x67e8f9);
    }

    #[test]
    fn repeated_paints_leak_zero_gdi_objects() {
        use windows::Win32::System::Threading::{GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources};
        let reading = Reading {
            cpu: Part { usage: Some(50.0), temp: Some(81.0), watts: Some(43.0) },
            gpu: Part { usage: Some(96.0), temp: Some(75.0), watts: Some(101.0) },
            igpu: Part { usage: Some(12.0), temp: Some(58.0), watts: Some(7.0) },
            vram: Some(Memory { used: 6.9, total: 8.0 }),
            ram: Some(Memory { used: 19.4, total: 31.0 }),
            more: None,
        };
        // Warm up once so GDI lazy caches initialize before taking baseline
        paint(192, &reading, HTCLOSE, |_, _, _| Ok(())).unwrap();
        let before = unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) };
        for i in 0..100 {
            let dpi = if i % 2 == 0 { 96 } else { 192 };
            let mouse = [HTNOWHERE, HTCAPTION, HTMINBUTTON, HTCLOSE][i % 4];
            paint(dpi, &reading, mouse, |_, _, _| Ok(())).unwrap();
        }
        let after = unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) };
        println!("GDI objects: before={before}, after={after} (100 frames)");
        // Each change of dpi makes 4 GDI objects and a font for each letter; other tests running now may hold as many.
        assert!(after.saturating_sub(before) < 100, "GDI handle count grew from {before} to {after}");
    }
}
