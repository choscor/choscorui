use super::host::{Inner, Layer};
use super::transition::{Effect, Ghost};
use choscorui_controls::{FocusFrame, HostEnv, PaintContext};
use choscorui_core::{
    Axis, DesignTokens, DisplayList, LayoutDirection, LayoutKind, NodeId, Path, Rect, Transform,
};

const OVERHANG: f64 = 64.0;

const LONG_STACK: usize = 32;

pub(crate) fn paint(inner: &Inner, list: &mut DisplayList) {
    let root = inner.tree.root();
    let raw = inner.themes.base();
    let tokens = inner.themes.finish(raw);
    let clip = inner.tree.bounds(root).unwrap_or_default();
    let framed = std::iter::successors(inner.tree.focus(), |id| inner.tree.parent(*id))
        .any(|id| inner.nodes.get(&id).is_some_and(|data| data.focus_frame));
    let env = HostEnv::new(&inner.themes, &inner.styles, &*inner.text)
        .direction(inner.direction)
        .time(inner.time)
        .framed(framed);
    let mut painter = Painter {
        inner,
        env: &env,
        list,
        transforms: Vec::new(),
        focus: None,
    };
    painter.node(root, &raw, &tokens, clip);
    inner.controls.paint_overlays(&inner.tree, list, &env);
}

pub(crate) fn snapshot(inner: &Inner, node: NodeId) -> DisplayList {
    let mut list = DisplayList::new();
    let tokens = inner.themes.resolve(&inner.tree, node);
    let tokens = tokens.unwrap_or_else(|_| inner.themes.application());
    let clip = inner.tree.bounds(inner.tree.root()).unwrap_or_default();
    let env = HostEnv::new(&inner.themes, &inner.styles, &*inner.text)
        .direction(inner.direction)
        .time(inner.time);
    let mut painter = Painter {
        inner,
        env: &env,
        list: &mut list,
        transforms: Vec::new(),
        focus: None,
    };
    painter.node(node, &tokens, &tokens, clip);
    list
}

fn visible_children<'c>(
    inner: &Inner,
    node: NodeId,
    children: &'c [NodeId],
    clip: Rect,
) -> &'c [NodeId] {
    let column = matches!(
        inner.engine.style(node).map(|style| &style.kind),
        Some(LayoutKind::Stack {
            axis: Axis::Vertical,
            ..
        })
    );
    if !column || children.len() < LONG_STACK {
        return children;
    }
    let edge = |child: &NodeId, bottom: bool| {
        inner.tree.bounds(*child).map_or(0.0, |bounds| {
            if bottom {
                bounds.max_y()
            } else {
                bounds.min_y()
            }
        })
    };
    let first = children.partition_point(|child| edge(child, true) + OVERHANG < clip.min_y());
    let end = first
        + children[first..].partition_point(|child| edge(child, false) - OVERHANG <= clip.max_y());
    &children[first..end]
}

struct Painter<'a, 'e> {
    inner: &'a Inner,
    env: &'a HostEnv<'e>,
    list: &'a mut DisplayList,
    transforms: Vec<Transform>,
    focus: Option<(Vec<Transform>, DesignTokens)>,
}

impl Painter<'_, '_> {
    fn node(&mut self, node: NodeId, raw: &DesignTokens, tokens: &DesignTokens, clip: Rect) {
        let inner = self.inner;
        if inner.tree.visible(node) != Some(true) {
            return;
        }
        let Some(bounds) = inner.tree.bounds(node) else {
            return;
        };
        if !bounds.inset(-OVERHANG).intersects(clip) {
            return;
        }
        let (raw, tokens) = if inner.themes.has_scope(node) {
            let scoped = inner.themes.scoped(raw, node);
            (scoped, inner.themes.finish(scoped))
        } else {
            (*raw, *tokens)
        };
        let mut pushed = Vec::new();
        let mut clip = clip;
        let scrolls = matches!(
            inner.engine.style(node).map(|style| &style.kind),
            Some(LayoutKind::Scroll { .. })
        );
        if let Some(data) = inner.nodes.get(&node) {
            let decor = &data.decor;
            if decor.opacity < 1.0 && self.list.push_opacity(decor.opacity.max(0.0)).is_ok() {
                pushed.push(Pop::Opacity);
            }
            let own = Effect {
                opacity: 1.0,
                pose: inner.tree.pose(node),
            };
            let effects = data.effects.iter().map(|effect| effect.get());
            for effect in std::iter::once(own).chain(effects) {
                clip = self.effect(&effect, bounds, clip, &mut pushed);
            }
            if let Some(motion) = &data.motion {
                let (opacity, transform) = motion.effect(&tokens, bounds, self.env.time);
                if opacity < 1.0 && self.list.push_opacity(opacity.max(0.0)).is_ok() {
                    pushed.push(Pop::Opacity);
                }
                if transform != Transform::IDENTITY && self.list.push_transform(transform).is_ok() {
                    pushed.push(Pop::Transform);
                    self.transforms.push(transform);
                }
            }
            let radius = decor
                .radius
                .map_or(0.0, |corner| corner.resolve(&tokens, bounds));
            for layer in &decor.layers {
                self.layer(layer, bounds, radius, &tokens);
            }
            if let Some(shape) = &decor.shape {
                clip = clip.intersection(bounds).unwrap_or_default();
                if self.list.push_clip_path(shape.outline(bounds)).is_ok() {
                    pushed.push(Pop::Clip);
                }
            }
            if decor.clip {
                clip = clip.intersection(bounds).unwrap_or_default();
                if let Some(corners) = decor.corners {
                    let rtl = inner.direction == LayoutDirection::Rtl;
                    let path = Path::rounded_rect_corners(bounds, corners.physical(rtl));
                    if self.list.push_clip_path(path).is_ok() {
                        pushed.push(Pop::Clip);
                    }
                } else if radius > 0.0 {
                    if self
                        .list
                        .push_clip_path(Path::rounded_rect(bounds, radius))
                        .is_ok()
                    {
                        pushed.push(Pop::Clip);
                    }
                } else {
                    self.list.push_clip(bounds);
                    pushed.push(Pop::Clip);
                }
            }
            if data.control && !scrolls {
                inner
                    .controls
                    .paint_node(&inner.tree, node, self.list, self.env, &tokens);
            }
        }
        if scrolls {
            clip = clip.intersection(bounds).unwrap_or_default();
            self.list.push_clip(bounds);
            pushed.push(Pop::Clip);
        }
        if let Some(children) = inner.tree.children(node) {
            let ordered = inner
                .tree
                .ordered(visible_children(inner, node, children, clip));
            for child in ordered.iter() {
                self.node(*child, &raw, &tokens, clip);
            }
        }
        for ghost in &inner.motion.ghosts {
            if ghost.parent == node {
                self.ghost(ghost);
            }
        }
        if scrolls && inner.nodes.get(&node).is_some_and(|data| data.control) {
            inner
                .controls
                .paint_node(&inner.tree, node, self.list, self.env, &tokens);
        }
        if inner.tree.focus() == Some(node) {
            self.focus = Some((self.transforms.clone(), tokens));
        }
        if self.frames_focus(node) {
            let (transforms, focused) = self.focus.take().unwrap_or((Vec::new(), tokens));
            let below = transforms.get(self.transforms.len()..).unwrap_or_default();
            let moved = below
                .iter()
                .filter(|transform| self.list.push_transform(**transform).is_ok())
                .count();
            let mut cx =
                PaintContext::new(self.list, bounds, &focused, &inner.styles, &*inner.text);
            FocusFrame.paint(&mut cx, &inner.tree, &inner.controls);
            for _ in 0..moved {
                let _ = self.list.pop_transform();
            }
        }
        for pop in pushed.into_iter().rev() {
            let _ = match pop {
                Pop::Opacity => self.list.pop_opacity(),
                Pop::Transform => {
                    self.transforms.pop();
                    self.list.pop_transform()
                }
                Pop::Clip => self.list.pop_clip(),
            };
        }
    }

    fn effect(&mut self, effect: &Effect, bounds: Rect, clip: Rect, pushed: &mut Vec<Pop>) -> Rect {
        if effect.opacity < 1.0 && self.list.push_opacity(effect.opacity.max(0.0)).is_ok() {
            pushed.push(Pop::Opacity);
        }
        if effect.pose.is_identity() {
            return clip;
        }
        let transform = effect.pose.transform(bounds);
        if self.list.push_transform(transform).is_err() {
            return clip;
        }
        pushed.push(Pop::Transform);
        self.transforms.push(transform);
        transform
            .invert()
            .map_or(Rect::default(), |inverse| inverse.apply_rect(clip))
    }

    fn ghost(&mut self, ghost: &Ghost) {
        let (effect, moved) = ghost.placed(&self.inner.tree);
        let list = &mut *self.list;
        let transform = effect
            .pose
            .transform(ghost.bounds)
            .then(Transform::translate(moved.x, moved.y));
        if list.push_opacity(effect.opacity.clamp(0.0, 1.0)).is_err() {
            return;
        }
        if list.push_transform(transform).is_ok() {
            let _ = list.append(&ghost.list);
            let _ = list.pop_transform();
        }
        let _ = list.pop_opacity();
    }

    fn frames_focus(&self, node: NodeId) -> bool {
        let inner = self.inner;
        let is_frame = |id: &NodeId| inner.nodes.get(id).is_some_and(|data| data.focus_frame);
        if !is_frame(&node) {
            return false;
        }
        let mut current = inner.tree.focus();
        while let Some(id) = current {
            if is_frame(&id) {
                return id == node;
            }
            current = inner.tree.parent(id);
        }
        false
    }

    fn layer(&mut self, layer: &Layer, bounds: Rect, radius: f64, tokens: &DesignTokens) {
        let list = &mut *self.list;
        let _ = match *layer {
            Layer::Background(fill) => {
                let color = fill.resolve(tokens);
                if radius > 0.0 {
                    list.fill_rounded_rect(bounds, radius, color)
                } else {
                    list.fill_rect(bounds, color);
                    Ok(())
                }
            }
            Layer::Border(fill, width) if width > 0.0 => {
                let color = fill.resolve(tokens);
                let half = width / 2.0;
                list.stroke_rounded_rect(bounds.inset(half), (radius - half).max(0.0), color, width)
            }
            Layer::Border(..) => Ok(()),
            Layer::Shadow(elevation) => {
                list.draw_shadows(bounds, radius, &elevation.resolve(tokens))
            }
            Layer::Ring(fill, width) if width > 0.0 => list.draw_ring(
                bounds,
                radius,
                width,
                tokens.ring_color(fill.resolve(tokens)),
            ),
            Layer::Ring(..) => Ok(()),
            Layer::Gradient(ref gradient) => {
                let path = if radius > 0.0 {
                    Path::rounded_rect(bounds, radius)
                } else {
                    Path::rect(bounds)
                };
                gradient.draw(list, path, bounds, tokens)
            }
            Layer::Blur(blur) => list.backdrop_blur(bounds, radius, blur),
        };
    }
}

enum Pop {
    Opacity,
    Transform,
    Clip,
}
