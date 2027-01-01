use crate::form::measured::{paint_wrapped, wrapped_height};
use crate::style::paint_in;
use crate::style::{
    Content, ControlKind, PaintContext, Slot, StyleQuery, Styles, TextAlign, TextMeasure,
};
use choscorui_core::{
    DesignTokens, FillRule, LayoutDirection, NodeId, Path, Point, Rect, SemanticNode, SemanticRole,
    SemanticState, Size, Space, Tree, TreeError,
};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Placement {
    Below,
    Above,
    After,
    Before,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopupPlacement {
    pub rect: Rect,
    pub placement: Placement,
}

impl PopupPlacement {
    pub fn unshrunk(self, size: Size, bounds: Rect) -> Rect {
        let mut origin = self.rect.origin;
        match self.placement {
            Placement::Above => origin.y = self.rect.max_y() - size.height,
            Placement::Before => origin.x = self.rect.max_x() - size.width,
            Placement::Below | Placement::After => {}
        }
        let clamp =
            |value: f64, low: f64, extent: f64, high: f64| value.min(high - extent).max(low);
        Rect::new(
            Point::new(
                clamp(origin.x, bounds.origin.x, size.width, bounds.max_x()),
                clamp(origin.y, bounds.origin.y, size.height, bounds.max_y()),
            ),
            size,
        )
    }
}

pub fn popup_bounds(viewport: Rect, tokens: &DesignTokens) -> Rect {
    viewport.inset(tokens.gap(Space::S2))
}

pub fn place_popup(
    anchor: Rect,
    size: Size,
    bounds: Rect,
    preferred: Placement,
    direction: LayoutDirection,
) -> PopupPlacement {
    let rtl = direction == LayoutDirection::Rtl;
    let preferred = match (preferred, rtl) {
        (Placement::After, true) => Placement::Before,
        (Placement::Before, true) => Placement::After,
        (placement, _) => placement,
    };
    let opposite = match preferred {
        Placement::Below => Placement::Above,
        Placement::Above => Placement::Below,
        Placement::After => Placement::Before,
        Placement::Before => Placement::After,
    };
    let room = |placement: Placement| -> f64 {
        let room = match placement {
            Placement::Below => bounds.max_y() - anchor.max_y(),
            Placement::Above => anchor.origin.y - bounds.origin.y,
            Placement::After => bounds.max_x() - anchor.max_x(),
            Placement::Before => anchor.origin.x - bounds.origin.x,
        };
        room.max(0.0)
    };
    let vertical = matches!(preferred, Placement::Below | Placement::Above);
    let need = if vertical { size.height } else { size.width };
    let placement = if need <= room(preferred) {
        preferred
    } else if need <= room(opposite) || room(opposite) > room(preferred) {
        opposite
    } else {
        preferred
    };
    let size = if vertical {
        Size::new(
            size.width.min(bounds.size.width),
            size.height.min(room(placement)),
        )
    } else {
        Size::new(
            size.width.min(room(placement)),
            size.height.min(bounds.size.height),
        )
    };
    let start_x = if rtl {
        anchor.max_x() - size.width
    } else {
        anchor.origin.x
    };
    let origin = match placement {
        Placement::Below => Point::new(start_x, anchor.max_y()),
        Placement::Above => Point::new(start_x, anchor.origin.y - size.height),
        Placement::After => Point::new(anchor.max_x(), anchor.origin.y),
        Placement::Before => Point::new(anchor.origin.x - size.width, anchor.origin.y),
    };
    let clamp = |value: f64, low: f64, extent: f64, high: f64| value.min(high - extent).max(low);
    let rect = Rect::new(
        Point::new(
            clamp(origin.x, bounds.origin.x, size.width, bounds.max_x()),
            clamp(origin.y, bounds.origin.y, size.height, bounds.max_y()),
        ),
        size,
    );
    PopupPlacement { rect, placement }
}

pub(crate) fn gap_anchor(anchor: Rect, gap: f64, width: Option<f64>) -> Rect {
    let (x, w) = match width {
        Some(width) => (anchor.center().x - width / 2.0, width),
        None => (anchor.origin.x, anchor.size.width),
    };
    Rect::from_xywh(x, anchor.origin.y - gap, w, anchor.size.height + 2.0 * gap)
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PopupId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq)]
struct OpenPopup {
    id: PopupId,
    owner: NodeId,
    rect: Rect,
    restore_focus: Option<NodeId>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PopupPress {
    Inside(PopupId),
    Dismissed(Vec<PopupId>),
    None,
}

#[derive(Default)]
pub struct PopupStack {
    open: Vec<OpenPopup>,
    next: u64,
}

impl PopupStack {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_open(&self) -> bool {
        !self.open.is_empty()
    }
    pub fn top(&self) -> Option<PopupId> {
        self.open.last().map(|popup| popup.id)
    }
    pub fn rect(&self, id: PopupId) -> Option<Rect> {
        self.open
            .iter()
            .find(|popup| popup.id == id)
            .map(|popup| popup.rect)
    }
    pub fn owner(&self, id: PopupId) -> Option<NodeId> {
        self.open
            .iter()
            .find(|popup| popup.id == id)
            .map(|popup| popup.owner)
    }

    pub fn open(&mut self, tree: &Tree, owner: NodeId, rect: Rect) -> Result<PopupId, TreeError> {
        if !tree.contains(owner) {
            return Err(TreeError::MissingNode);
        }
        self.next += 1;
        let id = PopupId(self.next);
        self.open.push(OpenPopup {
            id,
            owner,
            rect,
            restore_focus: tree.focus(),
        });
        Ok(id)
    }

    pub fn reposition(&mut self, id: PopupId, rect: Rect) {
        if let Some(popup) = self.open.iter_mut().find(|popup| popup.id == id) {
            popup.rect = rect;
        }
    }

    pub fn close(&mut self, tree: &mut Tree, id: PopupId) -> Vec<PopupId> {
        let Some(index) = self.open.iter().position(|popup| popup.id == id) else {
            return Vec::new();
        };
        let closed: Vec<_> = self.open.drain(index..).collect();
        if let Some(focus) = closed[0].restore_focus.filter(|node| tree.contains(*node)) {
            let _ = tree.set_focus(Some(focus));
        }
        closed.iter().rev().map(|popup| popup.id).collect()
    }

    pub fn close_all(&mut self, tree: &mut Tree) -> Vec<PopupId> {
        match self.open.first() {
            Some(first) => {
                let id = first.id;
                self.close(tree, id)
            }
            None => Vec::new(),
        }
    }

    pub fn escape(&mut self, tree: &mut Tree) -> Option<PopupId> {
        let top = self.top()?;
        self.close(tree, top);
        Some(top)
    }

    pub fn press(&mut self, tree: &mut Tree, point: Point) -> PopupPress {
        if self.open.is_empty() {
            return PopupPress::None;
        }
        if let Some(popup) = self
            .open
            .iter()
            .rev()
            .find(|popup| popup.rect.contains(point))
        {
            return PopupPress::Inside(popup.id);
        }
        PopupPress::Dismissed(self.close_all(tree))
    }

    pub fn window_deactivated(&mut self, tree: &mut Tree) -> Vec<PopupId> {
        self.close_all(tree)
    }

    pub fn prune(&mut self, tree: &mut Tree) -> Vec<PopupId> {
        match self
            .open
            .iter()
            .position(|popup| !tree.contains(popup.owner))
        {
            Some(index) => {
                let id = self.open[index].id;
                self.close(tree, id)
            }
            None => Vec::new(),
        }
    }
}

pub const TOOLTIP_DELAY: Duration = Duration::from_millis(600);
pub const TOOLTIP_GRACE: Duration = Duration::from_millis(400);

#[derive(Clone, Debug, PartialEq)]
pub struct VisibleTooltip {
    pub target: NodeId,
    pub text: String,
    pub anchor: Rect,
}

impl VisibleTooltip {
    pub fn size(&self, styles: &Styles, tokens: &DesignTokens, text: &dyn TextMeasure) -> Size {
        let style = styles.resolve(tokens, StyleQuery::new(ControlKind::Tooltip, Slot::Root));
        let natural = Content::label(&self.text).size(&style, text);
        let width = natural.width.min(style.max_width);
        let inner = (width - style.padding.horizontal()).max(0.0);
        let lines = wrapped_height(&self.text, &style.text, inner, text);
        let height = (lines + style.padding.vertical()).max(natural.height);
        Size::new(width, height)
    }

    pub fn place(
        &self,
        viewport: Rect,
        styles: &Styles,
        tokens: &DesignTokens,
        text: &dyn TextMeasure,
        direction: LayoutDirection,
    ) -> PopupPlacement {
        self.place_on(Placement::Above, viewport, styles, tokens, text, direction)
    }

    pub fn place_on(
        &self,
        side: Placement,
        viewport: Rect,
        styles: &Styles,
        tokens: &DesignTokens,
        text: &dyn TextMeasure,
        direction: LayoutDirection,
    ) -> PopupPlacement {
        let size = self.size(styles, tokens, text);
        let arrow = styles.resolve(
            tokens,
            StyleQuery::new(ControlKind::Tooltip, Slot::Indicator),
        );
        let gap = arrow.min_height / 2.0;
        let anchor = if matches!(side, Placement::Above | Placement::Below) {
            gap_anchor(self.anchor, gap, Some(size.width))
        } else {
            let center = self.anchor.center().y;
            Rect::from_xywh(
                self.anchor.origin.x - gap,
                center - size.height / 2.0,
                self.anchor.size.width + 2.0 * gap,
                size.height,
            )
        };
        let bounds = popup_bounds(viewport, tokens);
        place_popup(anchor, size, bounds, side, direction)
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>, placement: Placement) {
        let query = |slot| StyleQuery::new(ControlKind::Tooltip, slot);
        let (bubble, arrow) = (
            cx.style(query(Slot::Root)),
            cx.style(query(Slot::Indicator)),
        );
        let rect = cx.bounds;
        let half = arrow.min_width / 2.0;
        let corner = bubble.radius.top_start;
        let center = self.anchor.center();
        let x = center
            .x
            .min(rect.max_x() - corner - half)
            .max(rect.origin.x + corner + half);
        let y = center
            .y
            .min(rect.max_y() - corner - half)
            .max(rect.origin.y + corner + half);
        let reach = arrow.min_height / 2.0;
        let point = |along: f64, across: f64| match placement {
            Placement::Above | Placement::Below => Point::new(x + along, across),
            Placement::After | Placement::Before => Point::new(across, y + along),
        };
        let (base, tip) = match placement {
            Placement::Below => (rect.origin.y, rect.origin.y - reach),
            Placement::Above => (rect.max_y(), rect.max_y() + reach),
            _ if self.anchor.center().x < rect.origin.x => (rect.origin.x, rect.origin.x - reach),
            _ => (rect.max_x(), rect.max_x() + reach),
        };
        let mut path = Path::new();
        path.move_to(point(-half, base))
            .line_to(point(0.0, tip))
            .line_to(point(half, base))
            .close();
        let _ = cx.list.fill_path(
            path,
            paint_in(&arrow.background, rect, cx.rtl),
            FillRule::NonZero,
        );
        cx.slot(rect, &bubble, |cx, inner| {
            paint_wrapped(cx, inner, &self.text, &bubble, TextAlign::Center);
        });
    }
}

#[derive(Default)]
pub struct TooltipController {
    hover: Option<(NodeId, String, Rect, Duration)>,
    focused: Option<(NodeId, String, Rect)>,
    visible: Option<VisibleTooltip>,
    last_hidden: Option<Duration>,
}

impl TooltipController {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn visible(&self) -> Option<&VisibleTooltip> {
        self.visible.as_ref()
    }

    pub fn hover(&mut self, target: NodeId, text: &str, anchor: Rect, now: Duration) {
        if text.is_empty() {
            self.leave(now);
            return;
        }
        if self
            .hover
            .as_ref()
            .is_some_and(|(current, ..)| *current == target)
        {
            return;
        }
        let warm = self.visible.is_some()
            || self
                .last_hidden
                .is_some_and(|hidden| now.saturating_sub(hidden) <= TOOLTIP_GRACE);
        if warm {
            self.show(target, text.to_owned(), anchor, now);
        } else {
            self.visible = None;
            self.hover = Some((target, text.to_owned(), anchor, now));
        }
    }

    pub fn focus(&mut self, target: NodeId, text: &str, anchor: Rect, now: Duration) {
        self.focused = (!text.is_empty()).then(|| (target, text.to_owned(), anchor));
        self.show_focused(now);
    }

    pub fn blur(&mut self, target: NodeId, now: Duration) {
        if self
            .focused
            .as_ref()
            .is_some_and(|(node, ..)| *node == target)
        {
            self.focused = None;
            if self.target() == Some(target) {
                self.leave(now);
            }
        }
    }

    fn show_focused(&mut self, now: Duration) {
        if let Some((target, text, anchor)) = self.focused.clone() {
            self.show(target, text, anchor, now);
        }
    }

    fn show(&mut self, target: NodeId, text: String, anchor: Rect, now: Duration) {
        self.visible = Some(VisibleTooltip {
            target,
            text: text.clone(),
            anchor,
        });
        self.hover = Some((target, text, anchor, now.saturating_sub(TOOLTIP_DELAY)));
    }

    pub fn leave(&mut self, now: Duration) {
        if self.visible.take().is_some() {
            self.last_hidden = Some(now);
        }
        self.hover = None;
        self.show_focused(now);
    }

    pub fn interrupt(&mut self, now: Duration) {
        self.focused = None;
        if self.visible.take().is_some() {
            self.last_hidden = Some(now);
        }
        if let Some(hover) = &mut self.hover {
            hover.3 = Duration::MAX;
        }
    }

    pub fn poll(&mut self, now: Duration) -> Option<Duration> {
        let (target, text, anchor, start) = self.hover.as_ref()?;
        if *start == Duration::MAX || self.visible.is_some() {
            return None;
        }
        let due = start.saturating_add(TOOLTIP_DELAY);
        if now >= due {
            self.visible = Some(VisibleTooltip {
                target: *target,
                text: text.clone(),
                anchor: *anchor,
            });
            None
        } else {
            Some(due)
        }
    }

    pub fn target(&self) -> Option<NodeId> {
        self.hover.as_ref().map(|(target, ..)| *target)
    }

    pub fn pending(&self) -> Option<(NodeId, Duration)> {
        let (target, _, _, start) = self.hover.as_ref()?;
        if *start == Duration::MAX || self.visible.is_some() {
            return None;
        }
        Some((*target, start.saturating_add(TOOLTIP_DELAY)))
    }

    pub fn semantics(&self) -> Option<SemanticNode> {
        let visible = self.visible.as_ref()?;
        Some(SemanticNode {
            role: SemanticRole::Tooltip,
            name: visible.text.clone(),
            description: String::new(),
            value: None,
            state: SemanticState::default(),
            relations: vec![choscorui_core::SemanticRelation::DescribedBy(
                visible.target,
            )],
            actions: Vec::new(),
            text: None,
        })
    }
}
