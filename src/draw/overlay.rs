//! The numbers as plain text with a dark edge, for on top of apps and games

use std::{mem::replace, ops::RangeInclusive};

use super::*;
use crate::{frames::Rate, sensors::More};

/// All coordinates below go with letters of 13.5 pixels.
const FONT: Font = VALUE_FONT;
/// The baseline of the first row, and from each row to the next
const FIRST: f32 = 22.0;
const ROW: f32 = 19.0;
/// Where the names of the rows start, and the first column behind them, unless a name is longer
const NAME: f32 = 10.0;
const START: f32 = 54.0;
/// The widths of the columns: temperature, usage, watts and clock, then the memory of a GPU with its usage and clock
const WIDTHS: [f32; 7] = [28.0, 40.0, 52.0, 74.0, 84.0, 44.0, 80.0];
/// What is free to the right of the last column and below the last row
const SPACE: f32 = 11.0;

/// The heights of the letters to choose from, in pixels
pub const SIZES: RangeInclusive<u32> = 10..=49;

/// The groups by their usual names
pub const GROUPS: [&str; 5] = ["CPU", "GPU", "iGPU", "RAM", "FPS"];
/// The rows with their groups. A row without a name of its own has that of its group.
const ROWS: [(Option<&str>, usize); 6] = [(None, 0), (Some("CORE"), 0), (None, 1), (None, 2), (None, 3), (None, 4)];

/// Something that the overlay can show
pub struct Item {
    /// In the file with the settings
    pub key: &'static str,
    /// In the settings window
    pub name: &'static str,
    pub group: usize,
    row: usize,
    /// The first and the last column that it takes up
    columns: (usize, usize),
    align: TEXT_ALIGN_OPTIONS,
    /// Whether it shows as long as nobody has chosen
    usual: bool,
    /// Its text, with the colour that it has by itself
    text: fn(&Numbers) -> Option<(String, u32)>,
}

pub struct Numbers {
    pub reading: Reading,
    pub frames: Option<Rate>,
}

const fn item(key: &'static str, name: &'static str, row: usize, columns: (usize, usize), usual: bool, text: fn(&Numbers) -> Option<(String, u32)>) -> Item {
    Item { key, name, group: ROWS[row].1, row, columns, align: TA_RIGHT, usual, text }
}

const fn left(item: Item) -> Item {
    Item { align: TA_LEFT, ..item }
}

pub const ITEMS: [Item; 22] = [
    item("cpu-temp", "Nhiệt độ", 0, (0, 0), true, |n| degrees(n.reading.cpu.temp)),
    item("cpu-usage", "Mức dùng", 0, (1, 1), true, |n| plain(n.reading.cpu.usage, "%")),
    item("cpu-watts", "Công suất", 0, (2, 2), true, |n| plain(n.reading.cpu.watts, " W")),
    item("cpu-clock", "Xung nhịp", 0, (3, 3), false, |n| plain(more(n)?.cpu_clock, " MHz")),
    item("core-usage", "Lõi bận nhất (CORE)", 1, (1, 1), false, |n| plain(more(n)?.core_usage, "%")),
    item("gpu-temp", "Nhiệt độ", 2, (0, 0), true, |n| degrees(n.reading.gpu.temp)),
    item("gpu-usage", "Mức dùng", 2, (1, 1), true, |n| plain(n.reading.gpu.usage, "%")),
    item("gpu-watts", "Công suất", 2, (2, 2), true, |n| plain(n.reading.gpu.watts, " W")),
    item("gpu-clock", "Xung nhân", 2, (3, 3), false, |n| plain(more(n)?.gpu_clock, " MHz")),
    item("vram-used", "VRAM", 2, (4, 4), true, |n| amount(n.reading.vram)),
    item("vram-usage", "Mức dùng bus VRAM", 2, (5, 5), false, |n| plain(more(n)?.vram_usage, "%")),
    item("vram-clock", "Xung VRAM", 2, (6, 6), false, |n| plain(more(n)?.vram_clock, " MHz")),
    item("igpu-temp", "Nhiệt độ", 3, (0, 0), true, |n| degrees(n.reading.igpu.temp)),
    item("igpu-usage", "Mức dùng", 3, (1, 1), true, |n| plain(n.reading.igpu.usage, "%")),
    item("igpu-watts", "Công suất (ước lượng)", 3, (2, 2), true, |n| plain(n.reading.igpu.watts, " W").map(|(text, color)| (format!("~{text}"), color))),
    item("igpu-clock", "Xung nhịp", 3, (3, 3), false, |n| plain(more(n)?.igpu_clock, " MHz")),
    item("igpu-vram", "VRAM", 3, (4, 4), true, |n| amount(more(n)?.igpu_vram)),
    left(item("ram-used", "Đã dùng", 4, (0, 1), true, |n| amount(n.reading.ram))),
    item("ram-commit", "Đã cấp phát (commit)", 4, (2, 3), false, |n| amount(more(n)?.commit)),
    item("fps", "FPS", 5, (0, 0), true, |n| plain(n.frames.map(|rate| rate.fps), "")),
    item("frametime", "Frametime", 5, (1, 2), true, |n| n.frames.map(|rate| (format!("{:.1} ms", 1000.0 / rate.fps), INK))),
    item("fps-low", "1% low", 5, (3, 3), false, |n| n.frames?.low.map(|low| (format!("1% {low:.0}"), INK))),
];

fn more(numbers: &Numbers) -> Option<More> {
    numbers.reading.more
}

fn plain(value: Option<f32>, unit: &str) -> Option<(String, u32)> {
    value.map(|value| (format!("{value:.0}{unit}"), INK))
}

fn degrees(temp: Option<f32>) -> Option<(String, u32)> {
    temp.map(|temp| (format!("{temp:.0}°"), heat(temp)))
}

fn amount(memory: Option<Memory>) -> Option<(String, u32)> {
    memory.map(|memory| (gigabytes(memory), INK))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub shown: bool,
    /// None for the one that it has by itself
    pub color: Option<u32>,
}

/// The most letters that the name of a group can have
pub const LETTERS: usize = 16;

/// What the user has chosen for a whole group
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Name {
    /// Turns everything in the group off, without forgetting which items are on
    pub hidden: bool,
    /// Filled up with '\0'. Without any letters the group has its usual name.
    pub letters: [char; LETTERS],
    pub color: Option<u32>,
}

/// For `Name`
pub fn letters(text: &str) -> [char; LETTERS] {
    let mut letters = ['\0'; LETTERS];
    letters.iter_mut().zip(text.trim().chars().filter(|letter| !letter.is_control())).for_each(|(to, letter)| *to = letter);
    letters
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// The height of the letters
    pub pixels: u32,
    pub names: [Name; GROUPS.len()],
    pub items: [Style; ITEMS.len()],
}

impl Default for Look {
    fn default() -> Self {
        Self { pixels: 27, names: Default::default(), items: ITEMS.map(|item| Style { shown: item.usual, color: None }) }
    }
}

impl Look {
    fn shown(&self) -> impl Iterator<Item = (Item, Option<u32>)> {
        ITEMS.into_iter().zip(self.items).filter(|(item, style)| style.shown && !self.names[item.group].hidden).map(|(item, style)| (item, style.color))
    }

    /// What a group is called
    pub fn name(&self, group: usize) -> String {
        let name: String = self.names[group].letters.into_iter().filter(|&letter| letter != '\0').collect();
        if name.is_empty() { GROUPS[group].into() } else { name }
    }

    /// The rows in which something is turned on, with their names and groups
    fn rows(&self) -> impl Iterator<Item = (usize, String, usize)> {
        let used = |&(row, _): &(usize, _)| self.shown().any(|(item, _)| item.row == row);
        ROWS.into_iter().enumerate().filter(used).map(|(row, (name, group))| (row, name.map_or_else(|| self.name(group), Into::into), group))
    }
}

/// A text with its place, see `Canvas::text`
#[derive(PartialEq)]
struct Cell {
    text: String,
    x: f32,
    baseline: f32,
    align: TEXT_ALIGN_OPTIONS,
    color: u32,
}

// The canvas and what is on it
thread_local!(static KEPT: RefCell<Option<(Canvas, Vec<Cell>)>> = const { RefCell::new(None) });

/// Like `paint` of the card.
pub fn paint(look: &Look, reading: &Reading, frames: Option<Rate>, show: impl FnOnce(HDC, SIZE, RECT) -> Result<()>) -> Result<()> {
    let dpi = dpi(look.pixels);
    KEPT.with_borrow_mut(|kept| {
        let (canvas, shown) = match kept {
            Some(kept) if kept.0.dpi == dpi => kept,
            _ => kept.insert((Canvas::blank(dpi, 1, 1, FONT)?, Vec::new())),
        };
        let start = canvas.start(look);
        let (cells, (width, height)) = cells(look, &Numbers { reading: rounded(reading), frames }, start);
        if *shown != cells || cells.is_empty() {
            // Only here for the moment, because it can take up a fifth of the memory of the program, and Windows has a copy.
            let small = replace(&mut canvas.bitmap, Bitmap::new(pixel_size(dpi, width, height))?);
            canvas.draw_cells(&cells);
            *shown = cells;
            let result = show(canvas.bitmap.dc, canvas.bitmap.size, canvas.whole());
            canvas.bitmap = small;
            result?;
        }
        Ok(())
    })
}

/// The dpi at which `FONT` is that high
fn dpi(pixels: u32) -> u32 {
    (pixels as f32 * 96.0 / FONT.0).round() as u32
}

/// Frees the bitmap.
pub fn forget() {
    KEPT.take();
}

/// The texts, and the size around them. Rows and columns in which nothing is turned on take up no space. `start` is where
/// the first column starts.
fn cells(look: &Look, numbers: &Numbers, start: f32) -> (Vec<Cell>, (i32, i32)) {
    // Where each column ends, with the start of the first one in front
    let mut edges = [start; WIDTHS.len() + 1];
    for (column, width) in WIDTHS.into_iter().enumerate() {
        let used = look.shown().any(|(item, _)| (item.columns.0..=item.columns.1).contains(&column));
        edges[column + 1] = edges[column] + if used { width } else { 0.0 };
    }
    let (mut cells, mut baseline) = (Vec::new(), FIRST);
    for (row, name, group) in look.rows() {
        cells.push(Cell { text: name, x: NAME, baseline, align: TA_LEFT, color: look.names[group].color.unwrap_or(SILVER) });
        for (item, color) in look.shown().filter(|(item, _)| item.row == row) {
            let (text, own) = (item.text)(numbers).unwrap_or((MISSING.into(), INK));
            let x = if item.align == TA_LEFT { edges[item.columns.0] } else { edges[item.columns.1 + 1] };
            cells.push(Cell { text, x, baseline, align: item.align, color: color.unwrap_or(own) });
        }
        baseline += ROW;
    }
    let size = ((edges[WIDTHS.len()] + SPACE) as i32, (baseline - ROW + SPACE).max(1.0) as i32);
    (cells, size)
}

impl Canvas {
    /// Where the first column has to start for the longest name
    fn start(&mut self, look: &Look) -> f32 {
        let longest = look.rows().map(|(_, name, _)| self.measure(&name, FONT)).max().unwrap_or(0);
        START.max(NAME + longest as f32 / self.scale + 8.0)
    }

    /// Draws on a new bitmap: first the dark edges of all letters, then the letters.
    fn draw_cells(&mut self, cells: &[Cell]) {
        let reach = self.scale.round() as i32;
        let around = |RECT { left, top, right, bottom }| RECT { left: left - reach, top: top - reach, right: right + reach, bottom: bottom + reach };
        for Cell { text, x, baseline, align, .. } in cells {
            for letter in text.chars() {
                let at = self.glyph(FONT, letter);
                let glyph = &mut self.glyphs[at];
                if glyph.edge.is_empty() {
                    glyph.edge = widen(&glyph.cover, (glyph.area.right - glyph.area.left).max(1) as usize, reach as usize);
                }
            }
            self.letters(text, *x, *baseline, FONT, *align, |glyph| (around(glyph.area), &glyph.edge), |pixel, near| *pixel = (*pixel).max((near as u32 * 3 / 4) << 24));
        }
        for Cell { text, x, baseline, align, color } in cells {
            self.text(text, *x, *baseline, FONT, *align, 0xff << 24 | color);
        }
    }
}

/// The most that a letter covers within `reach` pixels of each pixel. The result is larger by that on every side.
fn widen(cover: &[u8], width: usize, reach: usize) -> Vec<u8> {
    let (side, wide) = (2 * reach + 1, width + 2 * reach);
    let mut near = vec![0; wide * (cover.len() / width + 2 * reach)];
    for (at, &cover) in cover.iter().enumerate().filter(|(_, cover)| **cover > 0) {
        for row in near.chunks_mut(wide).skip(at / width).take(side) {
            row[at % width..][..side].iter_mut().for_each(|near| *near = cover.max(*near));
        }
    }
    near
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: Part = Part { usage: Some(100.0), temp: Some(100.0), watts: Some(115.0) };
    const BUSY: Reading = Reading {
        cpu: FULL,
        gpu: FULL,
        igpu: FULL,
        vram: Some(Memory { used: 15.9, total: 16.0 }),
        ram: Some(Memory { used: 127.9, total: 128.0 }),
        more: Some(More {
            cpu_clock: Some(5100.0),
            core_usage: Some(100.0),
            gpu_clock: Some(3090.0),
            vram_usage: Some(100.0),
            vram_clock: Some(12001.0),
            igpu_clock: Some(2700.0),
            igpu_vram: Some(Memory { used: 0.5, total: 0.5 }),
            commit: Some(Memory { used: 199.9, total: 200.0 }),
        }),
    };

    fn everything() -> Look {
        Look { items: [Style { shown: true, color: None }; ITEMS.len()], ..Look::default() }
    }

    fn rows(look: &Look, reading: Reading, frames: Option<Rate>) -> Vec<String> {
        let mut rows: Vec<(f32, String)> = Vec::new();
        for cell in cells(look, &Numbers { reading, frames }, START).0 {
            match rows.last_mut() {
                Some(row) if row.0 == cell.baseline => row.1 += &format!(" | {}", cell.text),
                _ => rows.push((cell.baseline, cell.text)),
            }
        }
        rows.into_iter().map(|row| row.1).collect()
    }

    #[test]
    fn shows_the_usual_numbers_at_first() {
        let frames = Some(Rate { fps: 144.2, low: Some(97.0) });
        let expected = ["CPU | 100° | 100% | 115 W", "GPU | 100° | 100% | 115 W | 15.9/16 GB", "iGPU | 100° | 100% | ~115 W | 512/512 MB", "RAM | 127.9/128 GB", "FPS | 144 | 6.9 ms"];
        assert_eq!(rows(&Look::default(), BUSY, frames), expected);
    }

    #[test]
    fn shows_everything_that_is_turned_on() {
        let frames = Some(Rate { fps: 144.2, low: Some(97.0) });
        let expected = [
            "CPU | 100° | 100% | 115 W | 5100 MHz",
            "CORE | 100%",
            "GPU | 100° | 100% | 115 W | 3090 MHz | 15.9/16 GB | 100% | 12001 MHz",
            "iGPU | 100° | 100% | ~115 W | 2700 MHz | 512/512 MB",
            "RAM | 127.9/128 GB | 199.9/200 GB",
            "FPS | 144 | 6.9 ms | 1% 97",
        ];
        assert_eq!(rows(&everything(), BUSY, frames), expected);
        assert_eq!(rows(&everything(), Reading::default(), None)[4..], ["RAM | – | –", "FPS | – | – | –"]);
    }

    #[test]
    fn what_is_turned_off_takes_up_no_space() {
        let numbers = Numbers { reading: BUSY, frames: None };
        let only = |keys: &[&str]| {
            let mut look = everything();
            look.items.iter_mut().zip(ITEMS).for_each(|(style, item)| style.shown = keys.contains(&item.key));
            cells(&look, &numbers, START)
        };
        assert_eq!(only(&["cpu-temp", "gpu-temp"]).1, ((START + WIDTHS[0] + SPACE) as i32, (FIRST + ROW + SPACE) as i32));
        assert_eq!(only(&["gpu-clock"]).0[1].x, START + WIDTHS[3]);
        assert!(only(&[]).0.is_empty());
        let mut look = everything();
        look.items = [Style { shown: false, color: None }; ITEMS.len()];
        paint(&look, &BUSY, None, |_, size, _| Ok(assert!(size.cx > 0 && size.cy > 0))).unwrap();
    }

    #[test]
    fn a_whole_group_can_be_off() {
        let mut look = Look::default();
        look.names[2].hidden = true;
        let shown = rows(&look, BUSY, None);
        assert_eq!(shown.iter().map(|row| row.split(' ').next().unwrap()).collect::<Vec<_>>(), ["CPU", "GPU", "RAM", "FPS"]);
        look.names[2].hidden = false;
        assert_eq!(look, Look::default());
    }

    #[test]
    fn every_item_has_a_colour_of_its_own() {
        let mut look = Look::default();
        (look.items[0].color, look.items[1].color, look.names[1].color) = (Some(0x00ff00), Some(0xff8800), Some(0x0000ff));
        let cells = cells(&look, &Numbers { reading: BUSY, frames: None }, START).0;
        let colors: Vec<u32> = cells.iter().take(6).map(|cell| cell.color).collect();
        assert_eq!(colors, [SILVER, 0x00ff00, 0xff8800, INK, 0x0000ff, heat(100.0)]);
    }

    #[test]
    fn a_long_name_moves_the_numbers_to_the_right() {
        let mut look = Look::default();
        look.names[1].letters = letters("  RTX 5060\tLaptop GPU ");
        assert_eq!([look.name(1), look.name(0)], ["RTX 5060Laptop G", "CPU"]);
        for pixels in [10, 27, 49] {
            let mut canvas = Canvas::blank(dpi(pixels), 1, 1, FONT).unwrap();
            assert_eq!(canvas.start(&everything()), START, "the usual names at {pixels} px");
            let (start, end) = (canvas.start(&look), NAME + canvas.measure(&look.name(1), FONT) as f32 / canvas.scale);
            assert!((end + 7.0..end + 9.0).contains(&start));
        }
        look.items.iter_mut().zip(ITEMS).filter(|(_, item)| item.group == 1).for_each(|(style, _)| style.shown = false);
        assert_eq!(Canvas::blank(96, 1, 1, FONT).unwrap().start(&look), START, "a name that does not show");
        look.names[1].letters = letters("   ");
        assert_eq!(look.name(1), "GPU");
    }

    #[test]
    fn a_name_can_have_any_letters() {
        let mut look = Look { pixels: 49, ..Look::default() };
        for name in ["꧁༒﷽༒꧂", "🎮🚀👨‍👩‍👧", "ẤỆỖỰ ồộ", "WWWWWWWWWWWWWWWW", "ก็็็็็็็็็็"] {
            look.names[0].letters = letters(name);
            paint(&look, &BUSY, None, |_, size, _| Ok(assert!(size.cx > 0))).unwrap();
            settings::paint(192, true, &look, settings::View { group: 0, open: None }, |_, _| Ok(())).unwrap();
        }
    }

    #[test]
    fn letters_are_exactly_as_high_as_chosen() {
        for pixels in SIZES {
            assert_eq!((FONT.0 * dpi(pixels) as f32 / 96.0).round() as u32, pixels); // as `Canvas::glyph` has it
        }
    }

    #[test]
    fn the_longest_numbers_fit_beside_each_other() {
        for dpi in SIZES.map(dpi) {
            for fps in [9999.0, 1.0] {
                let (cells, (width, height)) = cells(&everything(), &Numbers { reading: BUSY, frames: Some(Rate { fps, low: Some(9999.0) }) }, START);
                let mut canvas = Canvas::blank(dpi, width, height, FONT).unwrap();
                let mut spans = Vec::new();
                for cell in cells {
                    let width = canvas.measure(&cell.text, FONT) as f32 / canvas.scale;
                    let left = if cell.align == TA_RIGHT { cell.x - width } else { cell.x };
                    spans.push((cell.baseline, left, left + width, cell.text));
                }
                spans.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap());
                for pair in spans.windows(2).filter(|pair| pair[0].0 == pair[1].0) {
                    assert!(pair[0].2 + 2.0 <= pair[1].1, "{pair:?} at {dpi} dpi");
                }
                assert!(spans.iter().all(|span| span.2 < width as f32 - 4.0));
            }
        }
    }

    #[test]
    fn letters_have_a_dark_edge_and_nothing_around_them() {
        for dpi in SIZES.map(dpi) {
            let (cells, (width, height)) = cells(&everything(), &Numbers { reading: BUSY, frames: Some(Rate { fps: 60.0, low: None }) }, START);
            let mut canvas = Canvas::blank(dpi, width, height, FONT).unwrap();
            canvas.draw_cells(&cells);
            let (width, height) = (canvas.bitmap.size.cx as usize, canvas.bitmap.size.cy as usize);
            let pixels = canvas.bitmap.pixels();
            let (mut solid, mut dark) = (0, 0);
            for (at, &pixel) in pixels.iter().enumerate() {
                let [b, g, r, a] = pixel.to_le_bytes();
                assert!(r <= a && g <= a && b <= a, "not premultiplied: {pixel:#010x} at {dpi} dpi");
                let (x, y) = (at % width, at / width);
                assert!(a == 0 || x > 0 && y > 0 && x < width - 1 && y < height - 1, "cut off at ({x}, {y}), {dpi} dpi");
                solid += (a == 255) as u32;
                dark += (pixel == 191 << 24) as u32;
            }
            assert!(solid > 0 && dark > 0);
        }
    }

    #[test]
    fn draws_only_what_is_new() {
        let shows = |look: &Look, fps| {
            let mut shown = None;
            paint(look, &BUSY, Some(Rate { fps, low: None }), |_, size, _| Ok(shown = Some(size.cx))).unwrap();
            shown
        };
        let usual = Look::default();
        assert_eq!([shows(&usual, 60.0), shows(&usual, 60.01), shows(&usual, 75.0)], [Some(538), None, Some(538)]);
        assert_eq!(shows(&Look { pixels: 40, ..usual }, 75.0), Some(795));
        assert!(shows(&everything(), 75.0) > Some(800));
        forget();
        assert!(shows(&everything(), 75.0).is_some());
    }
}
