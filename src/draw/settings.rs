//! What is in the settings window

use super::{
    overlay::{GROUPS, ITEMS, Look, SIZES},
    *,
};

/// Size at 96 dpi. All coordinates below are in the same unit.
pub const WIDTH: i32 = 520;
pub const HEIGHT: i32 = 476;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Control {
    Switch,
    Smaller,
    Slider,
    Larger,
    /// Turns an item on or off
    Show(usize),
    Select(Target),
    Color(Option<u32>),
    /// Windows' own dialog, for every other colour
    Palette,
}

/// What gets the colours
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    /// The name of a group and everything in it
    Group(usize),
    Item(usize),
}

const LEFT: f32 = 18.0;
const RIGHT: f32 = 502.0;

const SWITCH: Area = [204.0, 20.0, 246.0, 43.0];
const SMALLER: Area = [274.0, 36.0, 298.0, 60.0];
const SLIDER: Area = [306.0, 36.0, RIGHT - 32.0, 60.0];
const LARGER: Area = [RIGHT - 24.0, 36.0, RIGHT, 60.0];
const KNOB: f32 = 8.0;

/// The groups in the two columns of the list
const LIST: [(f32, [usize; 3]); 2] = [(LEFT - 6.0, [0, 4, 5]), (LEFT + 246.0, [1, 2, 3])];
const LIST_TOP: f32 = 78.0;
const LIST_WIDTH: f32 = 244.0;
const LINE: f32 = 23.0;
const GAP: f32 = 7.0;

/// White, green, cyan, yellow, orange, red and pink, after the colour that a number has by itself
const COLORS: [Option<u32>; 8] = [None, Some(0xffffff), Some(0x4ade80), Some(0x22d3ee), Some(0xfacc15), Some(0xfb923c), Some(0xf87171), Some(0xf472b6)];
const ON: u32 = 0x38bdf8;

/// The colours one after the other, and the palette behind them
fn swatch(at: usize) -> Area {
    let left = RIGHT - 24.0 - (COLORS.len() - at) as f32 * 31.0;
    [left, 436.0, left + 24.0, 460.0]
}

/// The list: the groups, each with its items below
fn lines() -> impl Iterator<Item = (Target, Area)> {
    LIST.into_iter().flat_map(|(x, groups)| {
        let mut y = LIST_TOP;
        groups.into_iter().flat_map(move |group| {
            let items = (0..ITEMS.len()).filter(move |&at| ITEMS[at].group == group).map(Target::Item);
            let lines: Vec<_> = [Target::Group(group)].into_iter().chain(items).zip(0..).map(|(target, at)| {
                let top = y + at as f32 * LINE;
                (target, [x, top, x + LIST_WIDTH, top + LINE])
            }).collect();
            y += lines.len() as f32 * LINE + GAP;
            lines
        })
    })
}

/// The little switch in front of an item
fn small_switch([x, y, ..]: Area) -> Area {
    [x + 6.0, y + 4.0, x + 34.0, y + 19.0]
}

fn holds([left, top, right, bottom]: Area, x: f32, y: f32) -> bool {
    (left..right).contains(&x) && (top..bottom).contains(&y)
}

/// What is at a point of the window
pub fn hit(x: f32, y: f32) -> Option<Control> {
    let colors = COLORS.into_iter().map(Control::Color).chain([Control::Palette]).enumerate().map(|(at, control)| (control, swatch(at)));
    let others = [(Control::Switch, SWITCH), (Control::Smaller, SMALLER), (Control::Slider, SLIDER), (Control::Larger, LARGER)];
    let list = lines().map(|(target, area)| match target {
        Target::Item(at) if x < small_switch(area)[2] + 4.0 => (Control::Show(at), area),
        _ => (Control::Select(target), area),
    });
    others.into_iter().chain(colors).chain(list).find(|&(_, area)| holds(area, x, y)).map(|(control, _)| control)
}

/// Where the knob of the slider is for a size
fn knob(pixels: u32) -> f32 {
    let share = (pixels - SIZES.start()) as f32 / (SIZES.end() - SIZES.start()) as f32;
    SLIDER[0] + KNOB + share * (SLIDER[2] - SLIDER[0] - 2.0 * KNOB)
}

/// The size for which the knob of the slider is nearest to `x`
pub fn size_at(x: f32) -> u32 {
    SIZES.min_by(|&a, &b| (knob(a) - x).abs().total_cmp(&(knob(b) - x).abs())).unwrap_or_default()
}

/// The colour that a target has now
pub fn color_of(look: &Look, target: Target) -> Option<u32> {
    match target {
        Target::Group(group) => look.names[group],
        Target::Item(at) => look.items[at].color,
    }
}

// Kept for its letters, which take longer than all the rest.
thread_local!(static KEPT: Cell<Option<Canvas>> = const { Cell::new(None) });

pub fn paint(dpi: u32, on: bool, look: &Look, chosen: Target, show: impl FnOnce(HDC, SIZE) -> Result<()>) -> Result<()> {
    let mut canvas = match KEPT.take() {
        Some(canvas) if canvas.dpi == dpi => canvas,
        _ => Canvas::blank(dpi, WIDTH, HEIGHT, VALUE_FONT)?,
    };
    canvas.settings(on, look, chosen);
    show(canvas.bitmap.dc, canvas.bitmap.size)?;
    KEPT.set(Some(canvas));
    Ok(())
}

/// Frees the bitmap.
pub fn forget() {
    KEPT.take();
}

impl Canvas {
    fn settings(&mut self, on: bool, look: &Look, chosen: Target) {
        self.fill_background(self.whole());

        self.text("Hiện số trên app và game", LEFT, 36.0, SUB_FONT, TA_LEFT, INK);
        self.switch(SWITCH, on);

        self.text("Cỡ chữ", SMALLER[0], 27.0, SUB_FONT, TA_LEFT, INK);
        self.text(&format!("{} px", look.pixels), RIGHT, 27.0, VALUE_FONT, TA_RIGHT, INK);
        for (area, is_plus) in [(SMALLER, false), (LARGER, true)] {
            self.tile_box(area, 7.0, TILE_HERO);
            let (x, y) = middle(area);
            self.fill_box([x - 5.0, y - 0.8, x + 5.0, y + 0.8], 0.8, |_| INK, |d| d);
            if is_plus {
                self.fill_box([x - 0.8, y - 5.0, x + 0.8, y + 5.0], 0.8, |_| INK, |d| d);
            }
        }
        let ([left, _, right, _], (_, y), x) = (SLIDER, middle(SLIDER), knob(look.pixels));
        self.track(left, y - 2.5, right - left, 5.0);
        self.fill_box([left, y - 2.5, x, y + 2.5], 2.5, |_| ON, |d| d);
        self.dot(x, y, KNOB, WHITE);

        for (target, area) in lines() {
            self.line(look, target, area, target == chosen);
        }

        let name = match chosen {
            Target::Group(group) => format!("Màu: cả nhóm {}", GROUPS[group]),
            Target::Item(at) => format!("Màu: {} {}", GROUPS[ITEMS[at].group], ITEMS[at].name),
        };
        self.text(&name, LEFT, 453.0, SUB_FONT, TA_LEFT, INK);
        let now = color_of(look, chosen);
        for (at, color) in COLORS.into_iter().enumerate() {
            self.swatch(swatch(at), color.unwrap_or(TILE_HERO), now == color);
        }
        let ([x, y, ..], pen) = (swatch(0), self.measure("A", VALUE_FONT) as f32 / self.scale);
        self.text("A", x + 12.0 - pen / 2.0, y + 17.0, VALUE_FONT, TA_LEFT, INK);
        // The palette takes on the colour that was chosen there.
        let (area, other) = (swatch(COLORS.len()), now.filter(|_| !COLORS.contains(&now)));
        self.swatch(area, other.unwrap_or(TILE_HERO), other.is_some());
        if other.is_none() {
            let (x, y) = middle(area);
            for x in [x - 5.0, x, x + 5.0] {
                self.dot(x, y, 1.4, INK);
            }
        }
    }

    fn line(&mut self, look: &Look, target: Target, area: Area, chosen: bool) {
        let [x, y, right, _] = area;
        if chosen {
            self.fill_box(area, 6.0, |_| BTN_HOVER, |d| d);
        }
        match target {
            Target::Group(group) => self.text(GROUPS[group], x + 6.0, y + 16.0, VALUE_FONT, TA_LEFT, look.names[group].unwrap_or(SILVER)),
            Target::Item(at) => {
                let shown = look.items[at].shown;
                self.switch(small_switch(area), shown);
                self.text(ITEMS[at].name, x + 44.0, y + 16.0, SUB_FONT, TA_LEFT, if shown { INK } else { MUTED });
            }
        }
        // Only a ring as long as it has the colour of its own
        let (x, y) = (right - 14.0, y + LINE / 2.0);
        match color_of(look, target) {
            Some(color) => self.dot(x, y, 6.0, color),
            None => self.fill([x - 6.0, y - 6.0, x + 6.0, y + 6.0], DIM, |px, py| (length(px - x, py - y) - 5.3).abs() - 0.7),
        }
    }

    fn switch(&mut self, area: Area, on: bool) {
        let ([left, top, right, bottom], r) = (area, (area[3] - area[1]) / 2.0);
        self.fill_box([left, top, right, bottom], r, |_| if on { ON } else { TRACK }, |d| d);
        self.dot(if on { right - r } else { left + r }, top + r, r * 0.74, if on { WHITE } else { MUTED });
    }

    fn swatch(&mut self, area: Area, color: u32, chosen: bool) {
        self.tile_box(area, 7.0, color);
        if chosen {
            self.fill_box(area, 7.0, |_| BG_TOP, |d| (d + 2.5).abs() - 1.5);
            self.fill_box(area, 7.0, |_| WHITE, |d| (d + 1.0).abs() - 1.0);
        }
    }

    fn dot(&mut self, x: f32, y: f32, r: f32, color: u32) {
        self.fill([x - r, y - r, x + r, y + r], color, |px, py| length(px - x, py - y) - r);
    }
}

fn middle([left, top, right, bottom]: Area) -> (f32, f32) {
    ((left + right) / 2.0, (top + bottom) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(area: Area) -> Option<Control> {
        let (x, y) = middle(area);
        hit(x, y)
    }

    #[test]
    fn the_mouse_finds_every_control() {
        assert_eq!([SWITCH, SMALLER, SLIDER, LARGER].map(at), [Control::Switch, Control::Smaller, Control::Slider, Control::Larger].map(Some));
        for (place, color) in COLORS.into_iter().enumerate() {
            assert_eq!(at(swatch(place)), Some(Control::Color(color)));
        }
        assert_eq!(at(swatch(COLORS.len())), Some(Control::Palette));
        assert_eq!(hit(LEFT, 70.0), None);
    }

    #[test]
    fn the_list_has_everything_once_and_in_its_place() {
        let lines: Vec<_> = lines().collect();
        assert_eq!(lines.len(), GROUPS.len() + ITEMS.len());
        for (place, &(target, area)) in lines.iter().enumerate() {
            assert_eq!(at(area), Some(Control::Select(target)));
            if let Target::Item(item) = target {
                assert_eq!(at(small_switch(area)), Some(Control::Show(item)));
            }
            assert!(!lines[..place].iter().any(|line| line.0 == target));
            assert!(area[3] < swatch(0)[1] - 4.0, "{target:?} reaches into the colours");
        }
    }

    #[test]
    fn the_names_fit_in_the_list() {
        let mut canvas = Canvas::blank(96, WIDTH, HEIGHT, VALUE_FONT).unwrap();
        for item in ITEMS {
            assert!((canvas.measure(item.name, SUB_FONT) as f32) < LIST_WIDTH - 44.0 - 24.0, "{}", item.name);
            let below = format!("Màu: {} {}", GROUPS[item.group], item.name);
            assert!((canvas.measure(&below, SUB_FONT) as f32) < swatch(0)[0] - LEFT - 4.0, "{below}");
        }
    }

    #[test]
    fn the_slider_reaches_every_size() {
        for pixels in SIZES {
            assert_eq!(size_at(knob(pixels)), pixels);
        }
        assert_eq!([size_at(-500.0), size_at(5000.0)], [10, 49]);
    }

    #[test]
    fn shows_what_is_set() {
        let looks = |on, look: &Look, chosen| {
            let mut canvas = Canvas::blank(96, WIDTH, HEIGHT, VALUE_FONT).unwrap();
            canvas.settings(on, look, chosen);
            canvas.bitmap.pixels().to_vec()
        };
        let pixel = |look: &[u32], area: Area| {
            let (x, y) = middle(area);
            look[y as usize * WIDTH as usize + x as usize]
        };
        let (cpu, usual) = (Target::Group(0), Look::default());
        let (off, on) = (looks(false, &usual, cpu), looks(true, &usual, cpu));
        let [left, top, right, bottom] = SWITCH;
        assert_eq!([pixel(&off, [right - 20.0, top, right, bottom]), pixel(&on, [left, top, left + 20.0, bottom])], [TRACK, ON]);
        let mut look = usual;
        look.items[3].color = Some(0x123456);
        assert_eq!(pixel(&looks(true, &look, Target::Item(3)), swatch(COLORS.len())), 0x123456);
        assert_ne!(pixel(&looks(true, &look, Target::Item(4)), swatch(COLORS.len())), 0x123456);
        look.items[3].shown = true;
        assert!(looks(true, &look, cpu) != on && looks(true, &Look { pixels: 28, ..usual }, cpu) != on);
    }
}
