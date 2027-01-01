use crate::{Point, Rect, Size};
use std::path::PathBuf;

const CASCADE: f64 = 28.0;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TitleBar {
    #[default]
    Standard,
    Overlay,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WindowLevel {
    Behind,
    #[default]
    Normal,
    Floating,
    Topmost,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowMaterial {
    Window,
    Sidebar,
    Header,
    Menu,
    Popover,
    Hud,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WindowBackdrop {
    #[default]
    Opaque,
    Clear,
    Material(WindowMaterial),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum WindowPlacement {
    #[default]
    Automatic,
    Center,
    At(Point),
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowStyle {
    pub title_bar: TitleBar,
    pub buttons_at: Option<Point>,
    pub resizable: bool,
    pub closable: bool,
    pub minimizable: bool,
    pub movable: bool,
    pub minimum: Size,
    pub maximum: Option<Size>,
    pub aspect_ratio: Option<f64>,
    pub level: WindowLevel,
    pub backdrop: WindowBackdrop,
    pub opacity: f64,
    pub shadow: bool,
    pub every_desktop: bool,
    pub click_through: bool,
    pub private: bool,
}

impl Default for WindowStyle {
    fn default() -> Self {
        Self {
            title_bar: TitleBar::default(),
            buttons_at: None,
            resizable: true,
            closable: true,
            minimizable: true,
            movable: true,
            minimum: Size::ZERO,
            maximum: None,
            aspect_ratio: None,
            level: WindowLevel::default(),
            backdrop: WindowBackdrop::default(),
            opacity: 1.0,
            shadow: true,
            every_desktop: false,
            click_through: false,
            private: false,
        }
    }
}

impl WindowStyle {
    pub fn is_valid(&self) -> bool {
        let positive = |value: f64| value.is_finite() && value > 0.0;
        let minimum = self.minimum;
        let limits = self.maximum.is_none_or(|maximum| {
            positive(maximum.width)
                && positive(maximum.height)
                && maximum.width >= minimum.width
                && maximum.height >= minimum.height
        });
        minimum.width.is_finite()
            && minimum.height.is_finite()
            && minimum.width >= 0.0
            && minimum.height >= 0.0
            && limits
            && self.aspect_ratio.is_none_or(positive)
            && (0.0..=1.0).contains(&self.opacity)
            && self
                .buttons_at
                .is_none_or(|at| at.x.is_finite() && at.y.is_finite())
    }

    pub fn clamp(&self, size: Size) -> Size {
        let maximum = self
            .maximum
            .unwrap_or(Size::new(f64::INFINITY, f64::INFINITY));
        Size::new(
            size.width.min(maximum.width).max(self.minimum.width),
            size.height.min(maximum.height).max(self.minimum.height),
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowOptions {
    title: String,
    size: Size,
    style: WindowStyle,
    placement: WindowPlacement,
    tab_group: Option<String>,
}

impl WindowOptions {
    pub fn new(title: impl Into<String>, width: f64, height: f64) -> Self {
        Self {
            title: title.into(),
            size: Size::new(width, height),
            style: WindowStyle::default(),
            placement: WindowPlacement::default(),
            tab_group: None,
        }
    }

    #[must_use]
    pub fn minimum_size(mut self, minimum: Size) -> Self {
        self.style.minimum = minimum;
        self
    }

    #[must_use]
    pub fn maximum_size(mut self, maximum: Size) -> Self {
        self.style.maximum = Some(maximum);
        self
    }

    #[must_use]
    pub fn title_bar(mut self, title_bar: TitleBar) -> Self {
        self.style.title_bar = title_bar;
        self
    }

    #[must_use]
    pub fn backdrop(mut self, backdrop: WindowBackdrop) -> Self {
        self.style.backdrop = backdrop;
        self
    }

    #[must_use]
    pub fn level(mut self, level: WindowLevel) -> Self {
        self.style.level = level;
        self
    }

    #[must_use]
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.style.resizable = resizable;
        self
    }

    #[must_use]
    pub fn styled(mut self, change: impl FnOnce(&mut WindowStyle)) -> Self {
        change(&mut self.style);
        self
    }

    #[must_use]
    pub fn placement(mut self, placement: WindowPlacement) -> Self {
        self.placement = placement;
        self
    }

    #[must_use]
    pub fn tab_group(mut self, group: impl Into<String>) -> Self {
        self.tab_group = Some(group.into());
        self
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn width(&self) -> f64 {
        self.size.width
    }

    pub fn height(&self) -> f64 {
        self.size.height
    }

    pub fn minimum(&self) -> Size {
        self.style.minimum
    }

    pub fn style(&self) -> &WindowStyle {
        &self.style
    }

    pub fn tabs(&self) -> Option<&str> {
        self.tab_group.as_deref()
    }

    pub fn is_valid(&self) -> bool {
        let positive = |value: f64| value.is_finite() && value > 0.0;
        positive(self.size.width) && positive(self.size.height) && self.style.is_valid()
    }

    pub fn place(&self, size: Size, screens: &[Rect], open: &[Rect]) -> Option<Rect> {
        if let WindowPlacement::At(origin) = self.placement {
            return Some(Rect::new(origin, size));
        }
        let screen = screens.first()?;
        let mut origin = Point::new(
            screen.min_x() + ((screen.size.width - size.width) / 2.0).max(0.0),
            screen.min_y() + ((screen.size.height - size.height) / 2.0).max(0.0),
        );
        if self.placement == WindowPlacement::Automatic {
            while open.iter().any(|frame| {
                (frame.min_x() - origin.x).abs() < 1.0 && (frame.min_y() - origin.y).abs() < 1.0
            }) {
                origin = Point::new(origin.x + CASCADE, origin.y + CASCADE);
            }
        }
        Some(Rect::new(origin, size))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowState {
    pub frame: Rect,
    pub content: Size,
    pub scale: f64,
    pub focused: bool,
    pub visible: bool,
    pub minimized: bool,
    pub zoomed: bool,
    pub full_screen: bool,
    pub title_bar_height: f64,
    pub buttons_width: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WindowCommand {
    Restyle(WindowStyle),
    SetFrame(Rect),
    SetContentSize(Size),
    Center,
    Show,
    Hide,
    Focus,
    Minimize,
    Restore,
    Zoom,
    SetFullScreen(bool),
    SetEdited(bool),
    SetDocument(Option<PathBuf>),
    BeginDrag,
}

impl WindowCommand {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Restyle(_) => "restyle",
            Self::SetFrame(_) => "set_frame",
            Self::SetContentSize(_) => "set_content_size",
            Self::Center => "center",
            Self::Show => "show",
            Self::Hide => "hide",
            Self::Focus => "focus",
            Self::Minimize => "minimize",
            Self::Restore => "restore",
            Self::Zoom => "zoom",
            Self::SetFullScreen(_) => "set_full_screen",
            Self::SetEdited(_) => "set_edited",
            Self::SetDocument(_) => "set_document",
            Self::BeginDrag => "begin_drag",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: String,
    pub frame: Rect,
    pub usable: Rect,
    pub scale: f64,
    pub primary: bool,
}

pub fn place_popup_window(anchor: Rect, size: Size, monitors: &[Rect]) -> Point {
    let center = anchor.center();
    let monitor = monitors
        .iter()
        .find(|monitor| {
            (monitor.min_x()..monitor.max_x()).contains(&center.x)
                && (monitor.min_y()..monitor.max_y()).contains(&center.y)
        })
        .or_else(|| monitors.first())
        .copied();
    let x = anchor.min_x();
    let y = anchor.max_y();
    let Some(monitor) = monitor else {
        return Point::new(x, y);
    };
    let axis = |start: f64, flipped: f64, length: f64, (low, high): (f64, f64)| {
        let start = if start + length > high && flipped >= low {
            flipped
        } else {
            start
        };
        start.min(high - length).max(low)
    };
    Point::new(
        axis(
            x,
            anchor.max_x() - size.width,
            size.width,
            (monitor.min_x(), monitor.max_x()),
        ),
        axis(
            y,
            anchor.min_y() - size.height,
            size.height,
            (monitor.min_y(), monitor.max_y()),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect::new(Point::new(x, y), Size::new(width, height))
    }

    #[test]
    fn windows_center_then_step_past_each_other() {
        let options = WindowOptions::new("a", 400.0, 300.0);
        let screens = [rect(0.0, 20.0, 1000.0, 700.0)];
        let size = Size::new(400.0, 300.0);
        let first = options.place(size, &screens, &[]).unwrap();
        assert_eq!(first, rect(300.0, 220.0, 400.0, 300.0));
        let second = options.place(size, &screens, &[first]).unwrap();
        assert_eq!(second.origin, Point::new(328.0, 248.0));
        let third = options.place(size, &screens, &[second, first]).unwrap();
        assert_eq!(third.origin, Point::new(356.0, 276.0));
        let center = options.clone().placement(WindowPlacement::Center);
        assert_eq!(center.place(size, &screens, &[first]), Some(first));
        let at = options.placement(WindowPlacement::At(Point::new(5.0, 6.0)));
        assert_eq!(at.place(size, &[], &[]), Some(rect(5.0, 6.0, 400.0, 300.0)));
    }

    #[test]
    fn a_window_larger_than_the_screen_keeps_its_title_bar_reachable() {
        let options = WindowOptions::new("a", 4000.0, 3000.0);
        let screens = [rect(0.0, 20.0, 1000.0, 700.0)];
        let placed = options.place(Size::new(4000.0, 3000.0), &screens, &[]);
        assert_eq!(placed.unwrap().origin, Point::new(0.0, 20.0));
        assert_eq!(options.place(Size::ZERO, &[], &[]), None);
    }

    #[test]
    fn a_style_rejects_limits_that_contradict() {
        let style = |change: fn(&mut WindowStyle)| {
            WindowOptions::new("a", 100.0, 100.0)
                .styled(change)
                .is_valid()
        };
        assert!(style(|_| {}));
        assert!(style(|style| style.maximum = Some(Size::new(10.0, 10.0))));
        assert!(!style(|style| {
            style.minimum = Size::new(20.0, 0.0);
            style.maximum = Some(Size::new(10.0, 10.0));
        }));
        assert!(!style(|style| style.minimum.width = f64::NAN));
        assert!(!style(|style| style.opacity = 1.5));
        assert!(!style(|style| style.aspect_ratio = Some(0.0)));
        assert!(!WindowOptions::new("a", 0.0, 100.0).is_valid());
    }

    #[test]
    fn a_style_keeps_a_size_within_its_limits() {
        let style = WindowStyle {
            minimum: Size::new(100.0, 50.0),
            maximum: Some(Size::new(400.0, 300.0)),
            ..WindowStyle::default()
        };
        assert_eq!(style.clamp(Size::new(10.0, 900.0)), Size::new(100.0, 300.0));
    }

    #[test]
    fn popups_open_below_the_anchor_then_flip_and_slide() {
        let screens = [
            Rect::from_xywh(0.0, 0.0, 1280.0, 800.0),
            Rect::from_xywh(1280.0, 0.0, 640.0, 480.0),
        ];
        let size = Size::new(200.0, 300.0);
        let anchor = |x, y| Rect::from_xywh(x, y, 1.0, 1.0);
        assert_eq!(
            place_popup_window(anchor(100.0, 50.0), size, &screens),
            Point::new(100.0, 51.0)
        );
        assert_eq!(
            place_popup_window(anchor(100.0, 700.0), size, &screens),
            Point::new(100.0, 400.0)
        );
        assert_eq!(
            place_popup_window(anchor(1200.0, 50.0), size, &screens),
            Point::new(1001.0, 51.0)
        );
        assert_eq!(
            place_popup_window(anchor(1300.0, 250.0), size, &screens),
            Point::new(1300.0, 180.0)
        );
        assert_eq!(
            place_popup_window(anchor(50.0, 50.0), Size::new(1300.0, 10.0), &screens),
            Point::new(0.0, 51.0)
        );
        assert_eq!(
            place_popup_window(anchor(5.0, 6.0), size, &[]),
            Point::new(5.0, 7.0)
        );
    }
}
