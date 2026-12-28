//! The numbers as plain text with a dark edge, for on top of apps and games

use std::ops::RangeInclusive;

use super::*;
use crate::{frames::Rate, sensors::More};

/// All coordinates below go with letters of 13.5 pixels.
const FONT: Font = VALUE_FONT;
/// The baseline of the first row, and from each row to the next
const FIRST: f32 = 22.0;
const ROW: f32 = 19.0;
/// Where the names of the rows start, and the first column behind them
const NAME: f32 = 10.0;
const START: f32 = 54.0;
/// The widths of the columns: temperature, usage, watts and clock
const WIDTHS: [f32; 4] = [28.0, 40.0, 52.0, 74.0];
/// What is free to the right of the last column and below the last row
const SPACE: f32 = 11.0;

/// The heights of the letters to choose from, in pixels
pub const SIZES: RangeInclusive<u32> = 10..=49;

pub const GROUPS: [&str; 6] = ["CPU", "GPU", "VRAM", "iGPU", "RAM", "FPS"];
/// The rows with their groups
const ROWS: [(&str, usize); 7] = [("CPU", 0), ("CORE", 0), ("GPU", 1), ("VRAM", 2), ("iGPU", 3), ("RAM", 4), ("FPS", 5)];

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

pub const ITEMS: [Item; 21] = [
    item("cpu-temp", "Nhiệt độ", 0, (0, 0), true, |n| degrees(n.reading.cpu.temp)),
    item("cpu-usage", "Mức dùng", 0, (1, 1), true, |n| plain(n.reading.cpu.usage, "%")),
    item("cpu-watts", "Công suất", 0, (2, 2), true, |n| plain(n.reading.cpu.watts, " W")),
    item("cpu-clock", "Xung nhịp", 0, (3, 3), false, |n| plain(more(n)?.cpu_clock, " MHz")),
    item("core-usage", "Lõi bận nhất", 1, (1, 1), false, |n| plain(more(n)?.core_usage, "%")),
    item("gpu-temp", "Nhiệt độ", 2, (0, 0), true, |n| degrees(n.reading.gpu.temp)),
    item("gpu-usage", "Mức dùng", 2, (1, 1), true, |n| plain(n.reading.gpu.usage, "%")),
    item("gpu-watts", "Công suất", 2, (2, 2), true, |n| plain(n.reading.gpu.watts, " W")),
    item("gpu-clock", "Xung nhân", 2, (3, 3), false, |n| plain(more(n)?.gpu_clock, " MHz")),
    left(item("vram-used", "Đã dùng", 3, (0, 1), true, |n| amount(n.reading.vram))),
    item("vram-usage", "Mức dùng bus", 3, (2, 2), false, |n| plain(more(n)?.vram_usage, "%")),
    item("vram-clock", "Xung nhịp", 3, (3, 3), false, |n| plain(more(n)?.vram_clock, " MHz")),
    item("igpu-temp", "Nhiệt độ", 4, (0, 0), true, |n| degrees(n.reading.igpu.temp)),
    item("igpu-usage", "Mức dùng", 4, (1, 1), true, |n| plain(n.reading.igpu.usage, "%")),
    item("igpu-watts", "Công suất (ước lượng)", 4, (2, 2), true, |n| plain(n.reading.igpu.watts, " W").map(|(text, color)| (format!("~{text}"), color))),
    item("igpu-clock", "Xung nhịp", 4, (3, 3), false, |n| plain(more(n)?.igpu_clock, " MHz")),
    left(item("ram-used", "Đã dùng", 5, (0, 1), true, |n| amount(n.reading.ram))),
    item("ram-commit", "Đã cấp phát (commit)", 5, (2, 3), false, |n| amount(more(n)?.commit)),
    item("fps", "FPS", 6, (0, 0), true, |n| plain(n.frames.map(|rate| rate.fps), "")),
    item("frametime", "Frametime", 6, (1, 2), true, |n| n.frames.map(|rate| (format!("{:.1} ms", 1000.0 / rate.fps), INK))),
    item("fps-low", "1% low", 6, (3, 3), false, |n| n.frames?.low.map(|low| (format!("1% {low:.0}"), INK))),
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// The height of the letters
    pub pixels: u32,
    /// The colours of the names of the groups
    pub names: [Option<u32>; GROUPS.len()],
    pub items: [Style; ITEMS.len()],
}

impl Default for Look {
    fn default() -> Self {
        Self { pixels: 27, names: Default::default(), items: ITEMS.map(|item| Style { shown: item.usual, color: None }) }
    }
}

impl Look {
    fn shown(&self) -> impl Iterator<Item = (Item, Option<u32>)> {
        ITEMS.into_iter().zip(self.items).filter(|(_, style)| style.shown).map(|(item, style)| (item, style.color))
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

/// The canvas, the size that it was made for, and what is on it
type Kept = (Canvas, (i32, i32), Vec<Cell>);
thread_local!(static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) });

/// Like `paint` of the card.
pub fn paint(look: &Look, reading: &Reading, frames: Option<Rate>, show: impl FnOnce(HDC, SIZE, RECT) -> Result<()>) -> Result<()> {
    let dpi = dpi(look.pixels);
    let (cells, size) = cells(look, &Numbers { reading: rounded(reading), frames });
    KEPT.with_borrow_mut(|kept| {
        let (canvas, _, shown) = match kept {
            Some(kept) if kept.0.dpi == dpi && kept.1 == size => kept,
            _ => kept.insert((Canvas::blank(dpi, size.0, size.1, FONT)?, size, Vec::new())),
        };
        if *shown != cells || cells.is_empty() {
            canvas.draw_cells(&cells);
            *shown = cells;
            show(canvas.bitmap.dc, canvas.bitmap.size, canvas.whole())?;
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

/// The texts, and the size around them. Rows and columns in which nothing is turned on take up no space.
fn cells(look: &Look, numbers: &Numbers) -> (Vec<Cell>, (i32, i32)) {
    // Where each column ends, with the start of the first one in front
    let mut edges = [START; WIDTHS.len() + 1];
    for (column, width) in WIDTHS.into_iter().enumerate() {
        let used = look.shown().any(|(item, _)| (item.columns.0..=item.columns.1).contains(&column));
        edges[column + 1] = edges[column] + if used { width } else { 0.0 };
    }
    let (mut cells, mut baseline) = (Vec::new(), FIRST);
    for (row, (name, group)) in ROWS.into_iter().enumerate() {
        let mut items = look.shown().filter(|(item, _)| item.row == row).peekable();
        if items.peek().is_none() {
            continue;
        }
        cells.push(Cell { text: name.into(), x: NAME, baseline, align: TA_LEFT, color: look.names[group].unwrap_or(SILVER) });
        for (item, color) in items {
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
    fn draw_cells(&mut self, cells: &[Cell]) {
        // In white first, which tells how much of each pixel the letters cover.
        self.write(cells, |_| WHITE);
        let cover: Vec<u8> = self.bitmap.pixels().iter().map(|&white| white as u8).collect();
        let mut edge = cover.clone();
        for _ in 0..self.scale.round() as i32 {
            widen(&mut edge, 1);
            widen(&mut edge, self.bitmap.size.cx as usize);
        }

        self.write(cells, |color| color);
        for ((pixel, cover), edge) in self.bitmap.pixels().iter_mut().zip(cover).zip(edge) {
            let (cover, dark) = (cover as u32, edge as u32 * 3 / 4);
            *pixel |= cover + dark * (255 - cover) / 255 << 24;
        }
    }

    fn write(&mut self, cells: &[Cell], color: impl Fn(u32) -> u32) {
        self.bitmap.pixels().fill(0);
        for cell in cells {
            self.text(&cell.text, cell.x, cell.baseline, FONT, cell.align, color(cell.color));
        }
    }
}

/// Lets each pixel spread to the ones `step` before and after it.
fn widen(cover: &mut [u8], step: usize) {
    let from = cover.to_vec();
    cover[step..].iter_mut().zip(&from).for_each(|(to, &near)| *to = near.max(*to));
    cover.iter_mut().zip(&from[step..]).for_each(|(to, &near)| *to = near.max(*to));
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
            commit: Some(Memory { used: 199.9, total: 200.0 }),
        }),
    };

    fn everything() -> Look {
        Look { items: [Style { shown: true, color: None }; ITEMS.len()], ..Look::default() }
    }

    fn rows(look: &Look, reading: Reading, frames: Option<Rate>) -> Vec<String> {
        let mut rows: Vec<(f32, String)> = Vec::new();
        for cell in cells(look, &Numbers { reading, frames }).0 {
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
        let expected = ["CPU | 100° | 100% | 115 W", "GPU | 100° | 100% | 115 W", "VRAM | 15.9/16 GB", "iGPU | 100° | 100% | ~115 W", "RAM | 127.9/128 GB", "FPS | 144 | 6.9 ms"];
        assert_eq!(rows(&Look::default(), BUSY, frames), expected);
    }

    #[test]
    fn shows_everything_that_is_turned_on() {
        let frames = Some(Rate { fps: 144.2, low: Some(97.0) });
        let expected = [
            "CPU | 100° | 100% | 115 W | 5100 MHz",
            "CORE | 100%",
            "GPU | 100° | 100% | 115 W | 3090 MHz",
            "VRAM | 15.9/16 GB | 100% | 12001 MHz",
            "iGPU | 100° | 100% | ~115 W | 2700 MHz",
            "RAM | 127.9/128 GB | 199.9/200 GB",
            "FPS | 144 | 6.9 ms | 1% 97",
        ];
        assert_eq!(rows(&everything(), BUSY, frames), expected);
        assert_eq!(rows(&everything(), Reading::default(), None)[5..], ["RAM | – | –", "FPS | – | – | –"]);
    }

    #[test]
    fn what_is_turned_off_takes_up_no_space() {
        let numbers = Numbers { reading: BUSY, frames: None };
        let only = |keys: &[&str]| {
            let mut look = everything();
            look.items.iter_mut().zip(ITEMS).for_each(|(style, item)| style.shown = keys.contains(&item.key));
            cells(&look, &numbers)
        };
        assert_eq!(only(&["cpu-temp", "gpu-temp"]).1, ((START + WIDTHS[0] + SPACE) as i32, (FIRST + ROW + SPACE) as i32));
        assert_eq!(only(&["gpu-clock"]).0[1].x, START + WIDTHS[3]);
        assert!(only(&[]).0.is_empty());
        let mut look = everything();
        look.items = [Style { shown: false, color: None }; ITEMS.len()];
        paint(&look, &BUSY, None, |_, size, _| Ok(assert!(size.cx > 0 && size.cy > 0))).unwrap();
    }

    #[test]
    fn every_item_has_a_colour_of_its_own() {
        let mut look = Look::default();
        (look.items[0].color, look.items[1].color, look.names[1]) = (Some(0x00ff00), Some(0xff8800), Some(0x0000ff));
        let cells = cells(&look, &Numbers { reading: BUSY, frames: None }).0;
        let colors: Vec<u32> = cells.iter().take(6).map(|cell| cell.color).collect();
        assert_eq!(colors, [SILVER, 0x00ff00, 0xff8800, INK, 0x0000ff, heat(100.0)]);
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
                let (cells, (width, height)) = cells(&everything(), &Numbers { reading: BUSY, frames: Some(Rate { fps, low: Some(9999.0) }) });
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
            let (cells, (width, height)) = cells(&everything(), &Numbers { reading: BUSY, frames: Some(Rate { fps: 60.0, low: None }) });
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
        assert_eq!([shows(&usual, 60.0), shows(&usual, 60.01), shows(&usual, 75.0)], [Some(370), None, Some(370)]);
        assert_eq!(shows(&Look { pixels: 40, ..usual }, 75.0), Some(547));
        assert!(shows(&everything(), 75.0) > Some(500));
        forget();
        assert!(shows(&everything(), 75.0).is_some());
    }
}
