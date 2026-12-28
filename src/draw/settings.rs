//! What is in the settings window

use super::{
    overlay::{GROUPS, ITEMS, Look, SIZES},
    *,
};

/// Size at 96 dpi. All coordinates below are in the same unit.
pub const WIDTH: i32 = 520;
pub const HEIGHT: i32 = 388;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Control {
    Switch,
    Smaller,
    Slider,
    Larger,
    /// Turns an item or a whole group on or off
    Show(Target),
    /// Brings a group to the right side
    Group(usize),
    /// Opens the colours of something, or closes them
    Colors(Target),
    /// Whether the colours are for the name of a group alone, or for everything in it
    Whole,
    Color(Option<u32>),
    /// Windows' own dialog, for every other colour
    Palette,
}

/// What gets a colour
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    /// The name of a group
    Name(usize),
    /// The name of a group and everything in it
    Group(usize),
    Item(usize),
}

impl Target {
    /// What stands for it in the list on the right side
    pub fn line(self) -> Self {
        if let Self::Group(group) = self { Self::Name(group) } else { self }
    }
}

/// What the right side shows
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub group: usize,
    /// What the colours are open for
    pub open: Option<Target>,
}

const LEFT: f32 = 18.0;
const RIGHT: f32 = 502.0;

const SWITCH: Area = [LEFT, 20.5, LEFT + 42.0, 43.5];
const SMALLER: Area = [272.0, 20.0, 296.0, 44.0];
const SLIDER: Area = [302.0, 20.0, 422.0, 44.0];
const LARGER: Area = [428.0, 20.0, 452.0, 44.0];
const KNOB: f32 = 8.0;

/// Below the size: the groups on the left side, and what belongs to the chosen one on the right side
const TOP: f32 = 68.0;
const GROUP_LINE: f32 = 36.0;
const BORDER: f32 = 172.0;
const PANEL: f32 = 184.0;
const LINE: f32 = 29.0;
/// The start of everything behind the switches of the right side
const TEXT: f32 = PANEL + 46.0;
pub const NAME_BOX: Area = [TEXT, TOP + 2.5, RIGHT - 36.0, TOP + 26.5];

/// White, green, cyan, yellow, orange, red and pink, after the colour that a number has by itself
const COLORS: [Option<u32>; 8] = [None, Some(0xffffff), Some(0x4ade80), Some(0x22d3ee), Some(0xfacc15), Some(0xfb923c), Some(0xf87171), Some(0xf472b6)];
const ON: u32 = 0x38bdf8;

fn group_line(group: usize) -> Area {
    let top = TOP + group as f32 * GROUP_LINE;
    [LEFT - 6.0, top, BORDER - 12.0, top + GROUP_LINE]
}

/// The right side: the name of the group and its items, with room for the colours below the line that they are open for
fn lines(view: View) -> Vec<(Target, Area)> {
    let items = (0..ITEMS.len()).filter(|&at| ITEMS[at].group == view.group).map(Target::Item);
    let mut top = TOP;
    [Target::Name(view.group)].into_iter().chain(items).map(|target| {
        let area = [PANEL, top, RIGHT, top + LINE];
        let is_name = target == Target::Name(view.group);
        top += LINE + if is_name { 6.0 } else { 0.0 };
        if view.open.map(Target::line) == Some(target) {
            top += if is_name { 58.0 } else { 34.0 };
        }
        (target, area)
    }).collect()
}

/// Where the open colours start
fn colors_top(view: View) -> Option<f32> {
    let open = view.open?.line();
    lines(view).into_iter().find(|&(target, _)| target == open).map(|(_, area)| area[3] + 3.0)
}

/// The colours one after the other, and the palette behind them
fn swatch(at: usize, top: f32) -> Area {
    let left = TEXT + at as f32 * 31.0;
    [left, top, left + 24.0, top + 24.0]
}

/// `Control::Whole`, below the colours
fn whole(top: f32) -> Area {
    [TEXT, top + 29.0, TEXT + 160.0, top + 53.0]
}

/// The little switch at the start of a line
fn small_switch(area: Area) -> Area {
    let (x, y) = (area[0] + 6.0, middle(area).1);
    [x, y - 7.5, x + 28.0, y + 7.5]
}

/// The dot at the end of a line, which opens the colours
fn dot([_, top, right, bottom]: Area) -> Area {
    [right - 28.0, top, right, bottom]
}

/// Whether something has the dot. What does not show needs no colour.
pub fn has_color(look: &Look, target: Target) -> bool {
    match target {
        Target::Name(_) | Target::Group(_) => true,
        Target::Item(at) => look.items[at].shown && !look.names[ITEMS[at].group].hidden,
    }
}

fn holds([left, top, right, bottom]: Area, x: f32, y: f32) -> bool {
    (left..right).contains(&x) && (top..bottom).contains(&y)
}

/// What is at a point of the window
pub fn hit(x: f32, y: f32, look: &Look, view: View) -> Option<Control> {
    let mut controls = vec![(Control::Switch, SWITCH), (Control::Smaller, SMALLER), (Control::Slider, SLIDER), (Control::Larger, LARGER)];
    for group in 0..GROUPS.len() {
        let area @ [left, top, _, bottom] = group_line(group);
        controls.push((Control::Show(Target::Name(group)), [left, top, small_switch(area)[2] + 5.0, bottom]));
        controls.push((Control::Group(group), area));
    }
    for (target, area) in lines(view) {
        if has_color(look, target) {
            controls.push((Control::Colors(target), dot(area)));
        }
        if let Target::Item(_) = target {
            controls.push((Control::Show(target), area));
        }
    }
    if let Some(top) = colors_top(view) {
        let colors = COLORS.into_iter().map(Control::Color).chain([Control::Palette]).enumerate();
        controls.extend(colors.map(|(at, control)| (control, swatch(at, top))));
        if !matches!(view.open, Some(Target::Item(_))) {
            controls.push((Control::Whole, whole(top)));
        }
    }
    controls.into_iter().find(|&(_, area)| holds(area, x, y)).map(|(control, _)| control)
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
        Target::Name(group) | Target::Group(group) => look.names[group].color,
        Target::Item(at) => look.items[at].color,
    }
}

// Kept for its letters, which take longer than all the rest.
thread_local!(static KEPT: Cell<Option<Canvas>> = const { Cell::new(None) });

pub fn paint(dpi: u32, on: bool, look: &Look, view: View, show: impl FnOnce(HDC, SIZE) -> Result<()>) -> Result<()> {
    let mut canvas = match KEPT.take() {
        Some(canvas) if canvas.dpi == dpi => canvas,
        _ => Canvas::blank(dpi, WIDTH, HEIGHT, VALUE_FONT)?,
    };
    canvas.settings(on, look, view);
    show(canvas.bitmap.dc, canvas.bitmap.size)?;
    KEPT.set(Some(canvas));
    Ok(())
}

/// Frees the bitmap.
pub fn forget() {
    KEPT.take();
}

impl Canvas {
    fn settings(&mut self, on: bool, look: &Look, view: View) {
        self.fill_background(self.whole());

        self.switch(SWITCH, on, ON);
        self.text("Hiện số trên game", SWITCH[2] + 10.0, 36.5, SUB_FONT, TA_LEFT, INK);

        self.text("Cỡ chữ", SMALLER[0] - 10.0, 36.5, SUB_FONT, TA_RIGHT, MUTED);
        self.text(&format!("{} px", look.pixels), RIGHT, 36.5, VALUE_FONT, TA_RIGHT, INK);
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

        for (group, name) in GROUPS.into_iter().enumerate() {
            let (area, shown) = (group_line(group), !look.names[group].hidden);
            if group == view.group {
                self.fill_box(area, 8.0, |_| BTN_HOVER, |d| d);
            }
            self.switch(small_switch(area), shown, ON);
            self.text(name, area[0] + 46.0, middle(area).1 + 5.0, VALUE_FONT, TA_LEFT, if shown { INK } else { MUTED });
        }
        self.fill_box([BORDER - 0.5, TOP, BORDER + 0.5, HEIGHT as f32 - 20.0], 0.5, |_| TILE_BORDER, |d| d);
        for (target, area) in lines(view) {
            self.line(look, target, area, view.open.map(Target::line) == Some(target));
        }
        if let (Some(target), Some(top)) = (view.open, colors_top(view)) {
            self.colors(color_of(look, target), top);
            if !matches!(target, Target::Item(_)) {
                let [x, y, ..] = whole(top);
                self.switch([x, y + 4.5, x + 28.0, y + 19.5], matches!(target, Target::Group(_)), ON);
                self.text("Đổi màu cả nhóm", x + 36.0, y + 17.0, SUB_FONT, TA_LEFT, INK);
            }
        }
    }

    fn line(&mut self, look: &Look, target: Target, area: Area, open: bool) {
        let baseline = middle(area).1 + 5.0;
        let usual = if let Target::Item(at) = target {
            // An item that is on in a group that is off keeps a trace of its colour.
            let (shown, hidden) = (look.items[at].shown, look.names[ITEMS[at].group].hidden);
            self.switch(small_switch(area), shown, if hidden { mix(TRACK, ON, 0.3) } else { ON });
            self.text(ITEMS[at].name, TEXT, baseline, SUB_FONT, TA_LEFT, if shown && !hidden { INK } else { MUTED });
            INK
        } else {
            self.text("Tên", PANEL + 6.0, baseline, SUB_FONT, TA_LEFT, MUTED);
            self.tile_box(NAME_BOX, 7.0, TILE_HERO); // the text in there is a window of its own
            SILVER
        };
        if has_color(look, target) {
            let (x, y) = middle(dot(area));
            self.dot(x, y, 6.5, color_of(look, target).unwrap_or(usual));
            if open {
                self.fill([x - 10.0, y - 10.0, x + 10.0, y + 10.0], ON, |px, py| (length(px - x, py - y) - 9.2).abs() - 0.8);
            }
        }
    }

    /// The colours to choose from, with the one that is set now
    fn colors(&mut self, now: Option<u32>, top: f32) {
        for (at, color) in COLORS.into_iter().enumerate() {
            self.swatch(swatch(at, top), color.unwrap_or(TILE_HERO), now == color);
        }
        let ([x, y, ..], pen) = (swatch(0, top), self.measure("A", VALUE_FONT) as f32 / self.scale);
        self.text("A", x + 12.0 - pen / 2.0, y + 17.0, VALUE_FONT, TA_LEFT, INK);
        // The palette takes on the colour that was chosen there.
        let (area, other) = (swatch(COLORS.len(), top), now.filter(|_| !COLORS.contains(&now)));
        self.swatch(area, other.unwrap_or(TILE_HERO), other.is_some());
        if other.is_none() {
            let (x, y) = middle(area);
            for x in [x - 5.0, x, x + 5.0] {
                self.dot(x, y, 1.4, INK);
            }
        }
    }

    fn switch(&mut self, area: Area, on: bool, color: u32) {
        let ([left, top, right, bottom], r) = (area, (area[3] - area[1]) / 2.0);
        self.fill_box([left, top, right, bottom], r, |_| if on { color } else { TRACK }, |d| d);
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

    const CPU: View = View { group: 0, open: None };

    /// Every group, with the colours closed and open for each of its lines
    fn views() -> impl Iterator<Item = View> {
        (0..GROUPS.len()).flat_map(|group| {
            let open = lines(View { group, open: None }).into_iter().map(|(target, _)| Some(target));
            [None, Some(Target::Group(group))].into_iter().chain(open).map(move |open| View { group, open })
        })
    }

    /// With every item on
    fn full() -> Look {
        let mut look = Look::default();
        look.items.iter_mut().for_each(|style| style.shown = true);
        look
    }

    fn at(area: Area, look: &Look, view: View) -> Option<Control> {
        let (x, y) = middle(area);
        hit(x, y, look, view)
    }

    #[test]
    fn the_mouse_finds_every_control() {
        let look = full();
        for view in views() {
            assert_eq!([SWITCH, SMALLER, SLIDER, LARGER].map(|area| at(area, &look, view)), [Control::Switch, Control::Smaller, Control::Slider, Control::Larger].map(Some));
            for group in 0..GROUPS.len() {
                assert_eq!(at(group_line(group), &look, view), Some(Control::Group(group)));
                assert_eq!(at(small_switch(group_line(group)), &look, view), Some(Control::Show(Target::Name(group))));
            }
            for (target, area) in lines(view) {
                assert_eq!(at(dot(area), &look, view), Some(Control::Colors(target)));
                let shows = matches!(target, Target::Item(_)).then_some(Control::Show(target));
                assert_eq!([at(area, &look, view), at(small_switch(area), &look, view)], [shows, shows]);
            }
            let Some(top) = colors_top(view) else { continue };
            for (place, color) in COLORS.into_iter().enumerate() {
                assert_eq!(at(swatch(place, top), &look, view), Some(Control::Color(color)));
            }
            assert_eq!(at(swatch(COLORS.len(), top), &look, view), Some(Control::Palette));
            let is_item = matches!(view.open, Some(Target::Item(_)));
            assert_eq!(at(whole(top), &look, view) == Some(Control::Whole), !is_item);
        }
    }

    #[test]
    fn what_does_not_show_has_no_colour_to_choose() {
        let mut look = full();
        let (target, area) = lines(CPU)[1];
        look.items[0].shown = false;
        assert_eq!(at(dot(area), &look, CPU), Some(Control::Show(target)));
        (look.items[0].shown, look.names[0].hidden) = (true, true);
        assert_eq!(at(dot(area), &look, CPU), Some(Control::Show(target)));
    }

    #[test]
    fn everything_is_there_once_and_in_its_place() {
        let items = (0..GROUPS.len()).flat_map(|group| lines(View { group, open: None })).filter(|(target, _)| matches!(target, Target::Item(_)));
        assert_eq!(items.count(), ITEMS.len());
        for view in views() {
            let mut areas: Vec<_> = lines(view).into_iter().map(|(_, area)| area).collect();
            if let Some(top) = colors_top(view) {
                areas.push(swatch(COLORS.len(), top));
                areas.extend((!matches!(view.open, Some(Target::Item(_)))).then(|| whole(top)));
            }
            areas.sort_by(|a, b| a[1].total_cmp(&b[1]));
            assert!(areas.windows(2).all(|pair| pair[0][3] <= pair[1][1]), "{view:?}");
            assert!(areas.iter().all(|area| area[2] <= RIGHT && area[3] <= HEIGHT as f32 - 14.0), "{view:?}");
        }
    }

    #[test]
    fn the_names_fit() {
        let mut canvas = Canvas::blank(96, WIDTH, HEIGHT, VALUE_FONT).unwrap();
        for item in ITEMS {
            assert!((canvas.measure(item.name, SUB_FONT) as f32) < RIGHT - 28.0 - TEXT, "{}", item.name);
        }
        let header = canvas.measure("Hiện số trên game", SUB_FONT) + canvas.measure("Cỡ chữ", SUB_FONT);
        assert!((header as f32) < SMALLER[0] - 10.0 - SWITCH[2] - 10.0 - 12.0);
        assert!((canvas.measure("Đổi màu cả nhóm", SUB_FONT) as f32) < 160.0 - 36.0);
        assert!((canvas.measure("49 px", VALUE_FONT) as f32) < RIGHT - LARGER[2] - 6.0);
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
        let looks = |on, look: &Look, view| {
            let mut canvas = Canvas::blank(96, WIDTH, HEIGHT, VALUE_FONT).unwrap();
            canvas.settings(on, look, view);
            canvas.bitmap.pixels().to_vec()
        };
        let pixel = |look: &[u32], area: Area| {
            let (x, y) = middle(area);
            look[y as usize * WIDTH as usize + x as usize]
        };
        let usual = Look::default();
        let (off, on) = (looks(false, &usual, CPU), looks(true, &usual, CPU));
        let [left, top, right, bottom] = SWITCH;
        assert_eq!([pixel(&off, [right - 20.0, top, right, bottom]), pixel(&on, [left, top, left + 20.0, bottom])], [TRACK, ON]);

        // The dot has the colour of the item, and so has the palette, but only for that item.
        let mut look = full();
        look.items[3].color = Some(0x123456);
        let open = |at| View { group: 0, open: Some(Target::Item(at)) };
        let palette = |view| swatch(COLORS.len(), colors_top(view).unwrap());
        let (third, fourth) = (looks(true, &look, open(3)), looks(true, &look, open(4)));
        assert_eq!([pixel(&third, dot(lines(open(3))[4].1)), pixel(&third, palette(open(3)))], [0x123456; 2]);
        assert_ne!(pixel(&fourth, palette(open(4))), 0x123456);

        let mut without = usual;
        without.names[2].hidden = true;
        let (name, group) = (View { open: Some(Target::Name(0)), ..CPU }, View { open: Some(Target::Group(0)), ..CPU });
        let all = [on, off, third, looks(true, &full(), CPU), looks(true, &without, CPU), looks(true, &usual, View { group: 1, ..CPU }), looks(true, &usual, name), looks(true, &usual, group), looks(true, &Look { pixels: 28, ..usual }, CPU)];
        for (at, look) in all.iter().enumerate() {
            assert!(!all[..at].contains(look), "{at} looks like another one");
        }
    }
}
