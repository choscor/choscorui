use super::View;
use super::drag::Dropped;
use super::effects::{self, Gradient, Shape};
use super::env::{Corner, Elevation, Env, Fill, Metric, TextEnv};
use super::file_dialog::{self, DialogResult};
use super::find::TextFind;
use super::focused_value::{self, FocusContent, FocusedValue, Reach};
use super::fragment::FragmentId;
use super::gathered::{self, Gathered};
use super::gesture::{Drag, DragPhase, Gesture, Tap, Wheel};
use super::host::{Cx, Flex, Handler, Inner, Layer, PressEntry, ShortcutEntry, ViewError};
use super::layout::{Alignment, parent_tokens};
use super::menus::{self, MenuChoice};
use super::present::{Placement, Presentation, present};
use super::sheet_stops::{self, SheetStop};
use super::state::{Binding, IntoLive, Live};
use super::text::TextContent;
use super::toast::{self, MakeToast, ToasterSpec};
use super::transition::{self, Transition, UnitPoint};
use super::widgets::Items;
use super::{hover_card, tooltip};
use choscorui_controls::{
    ButtonVariant, ControlKind, ControlMessage, ControlSize, Corners, CustomControl, DefaultRecipe,
    EditCommand, Recipe, ResolvedStyle, SheetSide, ShortcutModifiers, Slot, StyleQuery, Toast,
    ToastPosition, Variant,
};
use choscorui_core::{
    Animation, Axis, BaseColor, ColorRole, ColorScheme, Contrast, CursorShape, DesignTokens, Dirty,
    DragFormat, DragItem, DragOperation, FileDialogKind, FileDialogRequest, FontFamily, FontWeight,
    Insets, ItemAlign, Key, LayoutDirection, LayoutKind, LayoutStyle, Length, Locale, NodeId,
    Point, RecipeSet, Rect, SemanticRole, ServiceError, Size, TextPreset, Tracking,
};
use std::cell::{Cell, RefCell};
use std::hash::Hash;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edges {
    pub top: Metric,
    pub leading: Metric,
    pub bottom: Metric,
    pub trailing: Metric,
}

impl Edges {
    pub fn new(
        top: impl Into<Metric>,
        leading: impl Into<Metric>,
        bottom: impl Into<Metric>,
        trailing: impl Into<Metric>,
    ) -> Self {
        Self {
            top: top.into(),
            leading: leading.into(),
            bottom: bottom.into(),
            trailing: trailing.into(),
        }
    }

    pub fn all(value: impl Into<Metric>) -> Self {
        let value = value.into();
        Self::new(value, value, value, value)
    }

    pub fn horizontal(value: impl Into<Metric>) -> Self {
        let value = value.into();
        Self::new(0.0, value, 0.0, value)
    }

    pub fn vertical(value: impl Into<Metric>) -> Self {
        let value = value.into();
        Self::new(value, 0.0, value, 0.0)
    }

    fn insets(&self, tokens: &DesignTokens, direction: LayoutDirection) -> Insets {
        let (leading, trailing) = (self.leading.resolve(tokens), self.trailing.resolve(tokens));
        let (left, right) = match direction {
            LayoutDirection::Ltr => (leading, trailing),
            LayoutDirection::Rtl => (trailing, leading),
        };
        Insets {
            left,
            top: self.top.resolve(tokens),
            right,
            bottom: self.bottom.resolve(tokens),
        }
    }
}

impl<T: Into<Metric>> From<T> for Edges {
    fn from(value: T) -> Self {
        Self::all(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    width: Option<f64>,
    height: Option<f64>,
    min: Size,
    max_width: Option<f64>,
    max_height: Option<f64>,
    alignment: Alignment,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            min: Size::ZERO,
            max_width: None,
            max_height: None,
            alignment: Alignment::CENTER,
        }
    }
}

impl Frame {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn size(width: f64, height: f64) -> Self {
        Self::new().width(width).height(height)
    }

    #[must_use]
    pub fn width(mut self, width: f64) -> Self {
        self.width = Some(width);
        self
    }

    #[must_use]
    pub fn height(mut self, height: f64) -> Self {
        self.height = Some(height);
        self
    }

    #[must_use]
    pub fn min_width(mut self, width: f64) -> Self {
        self.min.width = width;
        self
    }

    #[must_use]
    pub fn min_height(mut self, height: f64) -> Self {
        self.min.height = height;
        self
    }

    #[must_use]
    pub fn max_width(mut self, width: f64) -> Self {
        self.max_width = Some(width);
        self
    }

    #[must_use]
    pub fn max_height(mut self, height: f64) -> Self {
        self.max_height = Some(height);
        self
    }

    #[must_use]
    pub fn alignment(mut self, alignment: Alignment) -> Self {
        self.alignment = alignment;
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AccessField {
    Label,
    Hint,
    Value,
}

pub(crate) type PresentFn = Rc<dyn Fn(&mut Cx, NodeId)>;

pub(crate) type MakeTrigger = Box<dyn FnOnce(&mut Inner) -> Box<dyn CustomControl>>;

pub(crate) type MountTrigger = Box<dyn FnOnce(&mut Cx, NodeId, NodeId)>;

pub(crate) struct Trigger {
    pub control: MakeTrigger,
    pub mount: MountTrigger,
}

pub(crate) enum Modifier {
    Padding(Edges),
    Frame(Live<Frame>),
    Priority(f64),
    FixedSize,
    AspectRatio(f64),
    Offset(Live<Point>),
    Hidden(Live<bool>),
    Background(Live<Fill>),
    Border(Live<Fill>, f64),
    CornerRadius(Live<Corner>),
    Shadow(Live<Elevation>),
    Opacity(Live<f64>),
    Scale(Live<Size>),
    Rotation(Live<f64>),
    Anchor(UnitPoint),
    Animation(Option<Animation>),
    LayoutAnimation(Option<Animation>, Option<u64>),
    Transition(Transition),
    Clip,
    Ring(Live<Fill>, f64),
    Foreground(Live<Fill>),
    TextStyle(Live<TextPreset>),
    Family(Live<FontFamily>),
    Weight(Live<FontWeight>),
    Tracking(Live<Tracking>),
    TextSelection(bool),
    TextLook(Rc<dyn Fn(&mut TextEnv)>),
    FindScope(TextFind),
    Theme(Live<(BaseColor, ColorScheme)>),
    Scheme(Live<ColorScheme>),
    Token(ColorRole, Live<Fill>),
    Recipe(ControlKind, Rc<dyn Recipe>),
    Variant(Live<ButtonVariant>),
    Size(Live<ControlSize>),
    Disabled(Live<bool>),
    Locale(Live<Locale>),
    Direction(Live<LayoutDirection>),
    Environment(Rc<dyn Fn(&mut Env)>),
    Access(AccessField, Live<String>),
    AccessAction(Live<String>, Rc<dyn Fn()>),
    AccessHidden(Live<bool>),
    AccessRole(SemanticRole),
    AccessBusy(Live<bool>),
    Shortcut(Key, ShortcutModifiers, Rc<dyn Fn()>),
    KeyPress(Key, Rc<dyn Fn()>),
    Press(Rc<dyn Fn(Point)>),
    Gesture(Gesture),
    Cursor(Live<CursorShape>),
    WindowDrag,
    KeepTogether,
    Attach(super::effects::Attach),
    Decorate(super::effects::Attach),
    ScrollId(u64),
    Visible(f64, Rc<dyn Fn(bool)>),
    OnMessage(Handler),
    Focused(Binding<bool>),
    Focusable(bool),
    Present(PresentFn),
    Trigger(Trigger),
    Toaster(ToasterSpec),
    Toast(Binding<bool>, MakeToast),
    FileDialog(Binding<bool>, FileDialogRequest, DialogResult),
}

impl Modifier {
    fn is_environment(&self) -> bool {
        matches!(
            self,
            Self::Foreground(_)
                | Self::TextStyle(_)
                | Self::Family(_)
                | Self::Weight(_)
                | Self::Tracking(_)
                | Self::TextSelection(_)
                | Self::TextLook(_)
                | Self::Animation(_)
                | Self::Variant(_)
                | Self::Size(_)
                | Self::Disabled(_)
                | Self::Locale(_)
                | Self::Direction(_)
                | Self::Environment(_)
        )
    }

    fn styles_text(&self) -> bool {
        matches!(
            self,
            Self::Foreground(_)
                | Self::TextStyle(_)
                | Self::Family(_)
                | Self::Weight(_)
                | Self::Tracking(_)
        )
    }

    fn is_theme(&self) -> bool {
        matches!(
            self,
            Self::Theme(_) | Self::Scheme(_) | Self::Token(..) | Self::Recipe(..)
        )
    }
}

pub struct Styled<V> {
    view: V,
    modifiers: Vec<Modifier>,
}

impl<V: View> Styled<V> {
    pub fn new(view: V) -> Self {
        Self {
            view,
            modifiers: Vec::new(),
        }
    }

    pub(crate) fn push(mut self, modifier: Modifier) -> Self {
        self.modifiers.push(modifier);
        self
    }
}

pub trait ViewModifier {
    fn modify(self, content: impl View) -> impl View;
}

macro_rules! modifiers {
    ($(
        fn $name:ident $(<$($generic:ident $(: $bound:path)?),*>)? ($($arg:ident : $ty:ty),*) => $build:expr;
    )*
    present {$(
        fn $pname:ident $(<$($pgeneric:ident),*>)? ($($parg:ident : $pty:ty),*) => $presentation:expr;
    )*}) => {
        pub trait ViewExt: View + Sized {
            fn modifier<M: ViewModifier>(self, modifier: M) -> impl View {
                modifier.modify(self)
            }
            $(
                fn $name $(<$($generic $(: $bound)?),*>)? (self, $($arg: $ty),*) -> Styled<Self> {
                    Styled::new(self).push($build)
                }
            )*
            $(
                fn $pname<C: View $($(, $pgeneric)*)?>(self, presented: Binding<bool>, $($parg: $pty,)* content: impl Fn() -> C + 'static) -> Styled<Self> {
                    present(Styled::new(self), presented, $presentation, content)
                }
            )*
        }

        impl<V: View> ViewExt for V {}

        impl<V: View> Styled<V> {
            $(
                pub fn $name $(<$($generic $(: $bound)?),*>)? (self, $($arg: $ty),*) -> Self {
                    self.push($build)
                }
            )*
            $(
                pub fn $pname<C: View $($(, $pgeneric)*)?>(self, presented: Binding<bool>, $($parg: $pty,)* content: impl Fn() -> C + 'static) -> Self {
                    present(self, presented, $presentation, content)
                }
            )*
        }
    };
}

modifiers! {
    fn padding(edges: impl Into<Edges>) => Modifier::Padding(edges.into());
    fn frame<M>(frame: impl IntoLive<Frame, M>) => Modifier::Frame(frame.into_live());
    fn layout_priority(priority: f64) => Modifier::Priority(priority.max(0.0));
    fn fixed_size() => Modifier::FixedSize;
    fn aspect_ratio(ratio: f64) => Modifier::AspectRatio(ratio);
    fn offset<M>(offset: impl IntoLive<Point, M>) => Modifier::Offset(offset.into_live());
    fn hidden<M>(hidden: impl IntoLive<bool, M>) => Modifier::Hidden(hidden.into_live());
    fn background<M>(fill: impl IntoLive<Fill, M>) => Modifier::Background(fill.into_live());
    fn border<M>(fill: impl IntoLive<Fill, M>, width: f64) => Modifier::Border(fill.into_live(), width);
    fn corner_radius<M>(radius: impl IntoLive<Corner, M>) => Modifier::CornerRadius(radius.into_live());
    fn shadow<M>(shadow: impl IntoLive<Elevation, M>) => Modifier::Shadow(shadow.into_live());
    fn opacity<M>(opacity: impl IntoLive<f64, M>) => Modifier::Opacity(opacity.into_live());
    fn scale<M>(scale: impl IntoLive<f64, M>) => Modifier::Scale(uniform(scale.into_live()));
    fn scale_xy<M>(scale: impl IntoLive<Size, M>) => Modifier::Scale(scale.into_live());
    fn rotation<M>(radians: impl IntoLive<f64, M>) => Modifier::Rotation(radians.into_live());
    fn transform_anchor(anchor: UnitPoint) => Modifier::Anchor(anchor);
    fn animation(animation: impl Into<Option<Animation>>) => Modifier::Animation(animation.into());
    fn layout_animation(animation: impl Into<Animation>) => Modifier::LayoutAnimation(Some(animation.into()), None);
    fn matched_geometry(id: impl Hash) => Modifier::LayoutAnimation(None, Some(transition::hashed(&id)));
    fn transition(transition: Transition) => Modifier::Transition(transition);
    fn clip_shape() => Modifier::Clip;
    fn ring<M>(fill: impl IntoLive<Fill, M>, width: f64) => Modifier::Ring(fill.into_live(), width);
    fn foreground<M>(fill: impl IntoLive<Fill, M>) => Modifier::Foreground(fill.into_live());
    fn text_style<M>(preset: impl IntoLive<TextPreset, M>) => Modifier::TextStyle(preset.into_live());
    fn font_family<M>(family: impl IntoLive<FontFamily, M>) => Modifier::Family(family.into_live());
    fn font_weight<M>(weight: impl IntoLive<FontWeight, M>) => Modifier::Weight(weight.into_live());
    fn tracking<M>(tracking: impl IntoLive<Tracking, M>) => Modifier::Tracking(tracking.into_live());
    fn italic<M>(italic: impl IntoLive<bool, M>) => text_look(italic.into_live(), |text, live| text.italic = Some(live));
    fn underline<M>(underline: impl IntoLive<bool, M>) => text_look(underline.into_live(), |text, live| text.underline = Some(live));
    fn strikethrough<M>(strikethrough: impl IntoLive<bool, M>) => text_look(strikethrough.into_live(), |text, live| text.strikethrough = Some(live));
    fn line_limit(lines: usize) => Modifier::TextLook(Rc::new(move |text| text.line_limit = Some(lines.max(1))));
    fn line_spacing(points: f64) => Modifier::TextLook(Rc::new(move |text| text.line_spacing = if points.is_finite() { points.max(0.0) } else { 0.0 }));
    fn find_scope(find: &TextFind) => Modifier::FindScope(find.clone());
    fn text_selection(enabled: bool) => Modifier::TextSelection(enabled);
    fn tint<M>(fill: impl IntoLive<Fill, M>) => Modifier::Token(ColorRole::Primary, fill.into_live());
    fn theme<M>(theme: impl IntoLive<(BaseColor, ColorScheme), M>) => Modifier::Theme(theme.into_live());
    fn color_scheme<M>(scheme: impl IntoLive<ColorScheme, M>) => Modifier::Scheme(scheme.into_live());
    fn token<M>(role: ColorRole, fill: impl IntoLive<Fill, M>) => Modifier::Token(role, fill.into_live());
    fn recipe(kind: ControlKind, recipe: Rc<dyn Recipe>) => Modifier::Recipe(kind, recipe);
    fn button_variant<M>(variant: impl IntoLive<ButtonVariant, M>) => Modifier::Variant(variant.into_live());
    fn control_size<M>(size: impl IntoLive<ControlSize, M>) => Modifier::Size(size.into_live());
    fn disabled<M>(disabled: impl IntoLive<bool, M>) => Modifier::Disabled(disabled.into_live());
    fn locale<M>(locale: impl IntoLive<Locale, M>) => Modifier::Locale(locale.into_live());
    fn layout_direction<M>(direction: impl IntoLive<LayoutDirection, M>) => Modifier::Direction(direction.into_live());
    fn environment(change: impl Fn(&mut Env) + 'static) => Modifier::Environment(Rc::new(change));
    fn accessibility_label<M>(label: impl IntoLive<String, M>) => Modifier::Access(AccessField::Label, label.into_live());
    fn accessibility_hint<M>(hint: impl IntoLive<String, M>) => Modifier::Access(AccessField::Hint, hint.into_live());
    fn accessibility_value<M>(value: impl IntoLive<String, M>) => Modifier::Access(AccessField::Value, value.into_live());
    fn accessibility_action<M>(name: impl IntoLive<String, M>, action: impl Fn() + 'static) => Modifier::AccessAction(name.into_live(), Rc::new(action));
    fn accessibility_hidden<M>(hidden: impl IntoLive<bool, M>) => Modifier::AccessHidden(hidden.into_live());
    fn accessibility_role(role: SemanticRole) => Modifier::AccessRole(role);
    fn accessibility_busy<M>(busy: impl IntoLive<bool, M>) => Modifier::AccessBusy(busy.into_live());
    fn keyboard_shortcut(key: Key, modifiers: ShortcutModifiers, action: impl Fn() + 'static) => Modifier::Shortcut(key, modifiers, Rc::new(action));
    fn on_key_press(key: Key, action: impl Fn() + 'static) => Modifier::KeyPress(key, Rc::new(action));
    fn on_press(action: impl Fn(Point) + 'static) => Modifier::Press(Rc::new(action));
    fn on_hover(action: impl Fn(bool) + 'static) => Modifier::Gesture(Gesture::Hover(Rc::new(action)));
    fn on_pointer_move(action: impl Fn(Option<Point>) + 'static) => Modifier::Gesture(Gesture::PointerMove(Rc::new(action)));
    fn cursor<M>(shape: impl IntoLive<CursorShape, M>) => Modifier::Cursor(shape.into_live());
    fn scroll_id(id: impl Hash) => Modifier::ScrollId(transition::hashed(&id));
    fn on_visible(action: impl Fn(bool) + 'static) => Modifier::Visible(0.0, Rc::new(action));
    fn on_visible_part(part: f64, action: impl Fn(bool) + 'static) => Modifier::Visible(part.clamp(0.0, 1.0), Rc::new(action));
    fn window_drag_area() => Modifier::WindowDrag;
    fn keep_together() => Modifier::KeepTogether;
    fn background_gradient<M>(gradient: impl IntoLive<Gradient, M>) => Modifier::Decorate(effects::gradient(gradient.into_live()));
    fn backdrop_blur(radius: f64) => Modifier::Decorate(effects::layer(Layer::Blur(radius.max(0.0))));
    fn clip_to(shape: Shape) => Modifier::Decorate(effects::clip(shape));
    fn z_index(order: i32) => Modifier::Attach(effects::order(order));
    fn grid_span(columns: usize, rows: usize) => Modifier::Attach(effects::span(columns, rows));
    fn allows_hit_testing<M>(enabled: impl IntoLive<bool, M>) => Modifier::Attach(effects::hit_testing(enabled.into_live()));
    fn on_appear(action: impl Fn() + 'static) => Modifier::Attach(effects::appear(Rc::new(action)));
    fn on_disappear(action: impl Fn() + 'static) => Modifier::Attach(effects::disappear(Rc::new(action)));
    fn on_size(action: impl Fn(Size) + 'static) => Modifier::Attach(super::adapt::watch_size(action));
    fn on_frame(action: impl Fn(Rect) + 'static) => Modifier::Attach(super::adapt::watch_frame(action));
    fn on_copy(text: impl Fn() -> Option<String> + 'static) => Modifier::Attach(effects::copies(EditCommand::Copy, text));
    fn on_cut(text: impl Fn() -> Option<String> + 'static) => Modifier::Attach(effects::copies(EditCommand::Cut, text));
    fn on_paste(action: impl Fn(String) + 'static) => Modifier::Attach(effects::pastes(action));
    fn accessibility_combine() => Modifier::Attach(effects::combine());
    fn on_tap(action: impl Fn(Tap) + 'static) => Modifier::Gesture(Gesture::Tap(1, Rc::new(action)));
    fn on_double_tap(action: impl Fn(Tap) + 'static) => Modifier::Gesture(Gesture::Tap(2, Rc::new(action)));
    fn on_long_press(after: Duration, action: impl Fn(Point) + 'static) => Modifier::Gesture(Gesture::LongPress(after, Rc::new(action)));
    fn on_drag(action: impl Fn(Drag) + 'static) => Modifier::Gesture(Gesture::Drag(Rc::new(action)));
    fn on_magnify(action: impl Fn(f64, Point) + 'static) => Modifier::Gesture(Gesture::Magnify(Rc::new(action)));
    fn on_rotate(action: impl Fn(f64, Point) + 'static) => Modifier::Gesture(Gesture::Rotate(Rc::new(action)));
    fn on_wheel(action: impl Fn(Wheel) -> bool + 'static) => Modifier::Gesture(Gesture::Wheel(Rc::new(action)));
    fn draggable(items: impl Fn() -> Vec<DragItem> + 'static) => Modifier::Gesture(Gesture::Source(Rc::new(items)));
    fn on_drag_ended(action: impl Fn(DragOperation) + 'static) => Modifier::Gesture(Gesture::SourceEnded(Rc::new(action)));
    fn on_drop(formats: &[DragFormat], action: impl Fn(Dropped) + 'static) => Modifier::Gesture(Gesture::Drop(formats.to_vec(), Rc::new(action)));
    fn on_drop_hover(action: impl Fn(bool) + 'static) => Modifier::Gesture(Gesture::DropHover(Rc::new(action)));
    fn on_submit(action: impl Fn() + 'static) => Modifier::OnMessage(Rc::new(move |message: &ControlMessage| {
        if *message == ControlMessage::Activated {
            action();
        }
    }));
    fn on_message(handler: impl Fn(&ControlMessage) + 'static) => Modifier::OnMessage(Rc::new(handler));
    fn focused(focused: Binding<bool>) => Modifier::Focused(focused);
    fn focused_value<T: FocusContent, M>(target: &FocusedValue<T>, value: impl IntoLive<T, M>) => Modifier::Attach(focused_value::offer(target.clone(), value.into_live(), Reach::Focus));
    fn window_value<T: FocusContent, M>(target: &FocusedValue<T>, value: impl IntoLive<T, M>) => Modifier::Attach(focused_value::offer(target.clone(), value.into_live(), Reach::Window));
    fn gives<T: FocusContent, M>(target: &Gathered<T>, value: impl IntoLive<T, M>) => Modifier::Attach(gathered::give(target.clone(), value.into_live()));
    fn sheet_stops(stops: &[SheetStop], stop: Binding<usize>) => Modifier::Attach(sheet_stops::sheet_stops(stops.to_vec(), stop));
    fn prevents_dismissal<M>(prevents: impl IntoLive<bool, M>) => Modifier::Attach(super::present::guard(prevents.into_live()));
    fn focusable(focusable: bool) => Modifier::Focusable(focusable);
    fn tooltip<M>(text: impl IntoLive<TextContent, M>) =>
        tooltip::tooltip(text.into_live(), choscorui_controls::Placement::Above);
    fn tooltip_on<M>(text: impl IntoLive<TextContent, M>, side: choscorui_controls::Placement) =>
        tooltip::tooltip(text.into_live(), side);
    fn hover_card<C: View>(content: impl Fn() -> C + 'static) => hover_card::hover_card(content);
    fn context_menu(items: impl Items<MenuChoice>) => menus::context_menu(items);
    fn dropdown_menu(presented: Binding<bool>, items: impl Items<MenuChoice>) => menus::dropdown_menu(presented, items);
    fn toaster<M, N>(position: ToastPosition, name: impl IntoLive<TextContent, M>, close: impl IntoLive<TextContent, N>) => Modifier::Toaster(ToasterSpec::new(position, name.into_live(), close.into_live()));
    fn toast_stack(toasts: choscorui_controls::Toasts, on_message: impl Fn(&ControlMessage) + 'static) => Modifier::Toaster(ToasterSpec::showing(toasts, Rc::new(on_message)));
    fn toast(presented: Binding<bool>, toast: impl Fn(&Env) -> Toast + 'static) => Modifier::Toast(presented, Rc::new(toast));
    fn file_importer(presented: Binding<bool>, types: &[&str], on_result: impl Fn(Result<Vec<PathBuf>, ServiceError>) + 'static) => file_dialog::modifier(presented, FileDialogRequest::new(FileDialogKind::Open).allowed_types(types.iter().copied()), Rc::new(on_result));
    fn file_dialog(presented: Binding<bool>, request: FileDialogRequest, on_result: impl Fn(Result<Vec<PathBuf>, ServiceError>) + 'static) => file_dialog::modifier(presented, request, Rc::new(on_result));
    fn file_exporter(presented: Binding<bool>, name: &str, on_result: impl Fn(Result<Option<PathBuf>, ServiceError>) + 'static) => file_dialog::modifier(presented, FileDialogRequest::new(FileDialogKind::Save).suggested_name(name), Rc::new(move |result: Result<Vec<PathBuf>, ServiceError>| on_result(result.map(|paths| paths.into_iter().next()))));

    present {
        fn dialog<M>(title: impl IntoLive<TextContent, M>) => (Presentation {
            kind: ControlKind::Dialog,
            variant: Variant::default(),
            placement: Placement::Center,
            surface: true,
            modal: true,
        }, Some(title.into_live()));
        fn alert_dialog<M>(title: impl IntoLive<TextContent, M>) => (Presentation {
            kind: ControlKind::AlertDialog,
            variant: Variant::default(),
            placement: Placement::Center,
            surface: true,
            modal: true,
        }, Some(title.into_live()));
        fn sheet<M>(side: SheetSide, title: impl IntoLive<TextContent, M>) => (Presentation {
            kind: ControlKind::Sheet,
            variant: side.into(),
            placement: Placement::Edge(side),
            surface: true,
            modal: true,
        }, Some(title.into_live()));
        fn drawer<M>(side: SheetSide, title: impl IntoLive<TextContent, M>) => (Presentation {
            kind: ControlKind::Drawer,
            variant: side.into(),
            placement: Placement::Edge(side),
            surface: true,
            modal: true,
        }, Some(title.into_live()));
        fn popover() => (Presentation {
            kind: ControlKind::Popover,
            variant: Variant::default(),
            placement: Placement::Anchored,
            surface: true,
            modal: true,
        }, None);
    }
}

impl<V: View> Styled<V> {
    pub(crate) fn present(self, present: impl Fn(&mut Cx, NodeId) + 'static) -> Self {
        self.push(Modifier::Present(Rc::new(present)))
    }
}

#[derive(Clone, Debug, Default)]
struct Patch {
    background: Option<Fill>,
    foreground: Option<Fill>,
    border: Option<(Fill, f64)>,
    radius: Option<Corner>,
    shadow: Option<Elevation>,
    preset: Option<TextPreset>,
    family: Option<FontFamily>,
    weight: Option<FontWeight>,
    tracking: Option<Tracking>,
}

impl Patch {
    fn apply(&self, style: &mut ResolvedStyle, tokens: &DesignTokens) {
        if tokens.contrast != Contrast::High {
            if let Some(fill) = self.background {
                style.background = fill.resolve(tokens).into();
            }
            if let Some(fill) = self.foreground {
                style.foreground = fill.resolve(tokens);
            }
            if let Some((fill, width)) = self.border {
                style.border = fill.resolve(tokens);
                style.border_width = width;
            }
        }
        if let Some(corner) = self.radius {
            let radius = match corner {
                Corner::Scale(step) => tokens.radius(step),
                Corner::Points(points) => points,
            };
            style.radius = Corners::all(radius);
        }
        if let Some(shadow) = self.shadow {
            style.shadow = shadow.resolve(tokens);
        }
        if let Some(preset) = self.preset {
            style.text = tokens.preset(preset);
        }
        if let Some(family) = self.family {
            style.text = style.text.with_family(family);
        }
        if let Some(weight) = self.weight {
            style.text = style.text.with_weight(weight);
        }
        if let Some(tracking) = self.tracking {
            style.text = style.text.with_tracking(tracking);
        }
    }
}

struct PatchRecipe {
    patch: Rc<RefCell<Patch>>,
    base: Option<Rc<dyn Recipe>>,
    kind: Option<ControlKind>,
}

impl Recipe for PatchRecipe {
    fn resolve(&self, query: &StyleQuery, tokens: &DesignTokens) -> Option<ResolvedStyle> {
        let mut style = self
            .base
            .as_ref()
            .and_then(|base| base.resolve(query, tokens))
            .or_else(|| DefaultRecipe.resolve(query, tokens))?;
        if query.slot == Slot::Root && self.kind.is_none_or(|kind| kind == query.kind) {
            self.patch.borrow().apply(&mut style, tokens);
        }
        Some(style)
    }
}

struct Target {
    node: NodeId,
    wrapper: bool,
    painted: bool,
}

impl<V: View> View for Styled<V> {
    fn mount(self, cx: &mut Cx) {
        let Styled { view, modifiers } = self;
        let (env, fragment) = enter_styled(cx, &modifiers);
        let framed = modifiers
            .iter()
            .any(|modifier| matches!(modifier, Modifier::Frame(_)));
        let held = framed.then(|| cx.inner.hold_flex(Some(cx.parent)));
        {
            let mut inside = Cx {
                inner: &mut *cx.inner,
                parent: cx.parent,
                fragment,
                scope: cx.scope,
                env: env.clone(),
            };
            inside.mount(view);
        }
        let node = finish_styled(cx, &env, fragment, modifiers);
        if let Some(held) = held {
            cx.inner.hold_flex(held);
            if let Some(node) = node {
                cx.inner.spread_flex(node);
            }
        }
    }
}

#[inline(never)]
fn enter_styled(cx: &mut Cx, modifiers: &[Modifier]) -> (Env, FragmentId) {
    let env = child_env(&cx.env, modifiers);
    let fragment = cx.inner.fragments.child(cx.fragment);
    (env, fragment)
}

fn is_control(inner: &Inner, node: NodeId) -> bool {
    let data = inner.nodes.get(&node);
    data.is_some_and(|data| data.control && !data.text)
}

#[inline(never)]
fn finish_styled(
    cx: &mut Cx,
    env: &Env,
    fragment: FragmentId,
    modifiers: Vec<Modifier>,
) -> Option<NodeId> {
    let nodes = cx.inner.fragments.nodes(fragment);
    let single = nodes.len() == 1 && cx.inner.fragments.children(fragment).is_empty();
    let only_environment = modifiers.iter().all(Modifier::is_environment);
    let restyles = single && modifiers.iter().any(Modifier::styles_text);
    if only_environment && !(restyles && is_control(cx.inner, nodes[0])) {
        cx.inner.fragments.dissolve(fragment);
        return None;
    }
    let (outer_node, inner_node) = if single {
        let content = cx.inner.nodes.get(&nodes[0]).and_then(|data| data.content);
        (nodes[0], content.unwrap_or(nodes[0]))
    } else {
        let node = gather(cx, fragment);
        (node, node)
    };
    let control = is_control(cx.inner, inner_node);
    let mut target = Target {
        node: outer_node,
        wrapper: !single,
        painted: false,
    };
    let patch: Rc<RefCell<Patch>> = Rc::default();
    let mut patched = false;
    let mut theme_modifiers = Vec::new();
    for modifier in modifiers {
        if modifier.is_theme() {
            theme_modifiers.push(modifier);
            continue;
        }
        apply(
            cx,
            env,
            modifier,
            &mut target,
            inner_node,
            control,
            &patch,
            &mut patched,
        );
    }
    if !theme_modifiers.is_empty() {
        apply_theme(cx, target.node, theme_modifiers);
    }
    if patched {
        install_patch(cx, inner_node, patch);
    }
    if control && target.node != inner_node {
        cx.inner.data(target.node).content = Some(inner_node);
    }
    cx.inner.fragments.dissolve(fragment);
    Some(target.node)
}

fn child_env(parent: &Env, modifiers: &[Modifier]) -> Env {
    let mut env = parent.clone();
    for modifier in modifiers {
        match modifier {
            Modifier::Foreground(fill) => env.text.foreground = Some(fill.clone()),
            Modifier::TextStyle(preset) => env.text.preset = Some(preset.clone()),
            Modifier::Family(family) => env.text.family = Some(family.clone()),
            Modifier::Weight(weight) => env.text.weight = Some(weight.clone()),
            Modifier::Tracking(tracking) => env.text.tracking = Some(tracking.clone()),
            Modifier::Animation(animation) => env.animation = *animation,
            Modifier::TextLook(change) => change(&mut env.text),
            Modifier::FindScope(find) => env.text.find = Some(find.clone()),
            Modifier::TextSelection(enabled) => env.text.selectable = *enabled,
            Modifier::Variant(variant) => env.button_variant = Some(variant.clone()),
            Modifier::Size(size) => env.control_size = Some(size.clone()),
            Modifier::Disabled(disabled) => {
                let outer = env.disabled.clone();
                let own = disabled.clone();
                env.disabled = if outer.is_computed() || own.is_computed() {
                    Live::Computed(Rc::new(move || outer.get() || own.get()))
                } else {
                    Live::Value(outer.get() || own.get())
                };
            }
            Modifier::Locale(locale) => env.locale = locale.clone(),
            Modifier::Direction(direction) => env.direction = Some(direction.clone()),
            Modifier::Environment(change) => change(&mut env),
            Modifier::Toaster(spec) => env.set_value(spec.toasts()),
            _ => {}
        }
    }
    env
}

fn gather(cx: &mut Cx, fragment: FragmentId) -> NodeId {
    let column = LayoutStyle {
        kind: LayoutKind::Stack {
            axis: Axis::Vertical,
            spacing: 0.0,
            main_align: choscorui_core::MainAlign::Start,
            cross_align: ItemAlign::Stretch,
        },
        ..LayoutStyle::default()
    };
    let inner = &mut *cx.inner;
    let parent = cx.parent;
    let offset = inner.fragments.offset(fragment);
    let wrapper = match inner.tree.attach(parent, choscorui_core::Rect::default()) {
        Ok(node) => node,
        Err(error) => {
            inner.report(ViewError::Tree(error));
            return parent;
        }
    };
    if let Err(error) = inner.tree.place_child(parent, wrapper, offset) {
        inner.report(ViewError::Tree(error));
    }
    let nodes = inner.fragments.nodes(fragment);
    for (index, node) in nodes.iter().enumerate() {
        if let Err(error) = inner.tree.place_child(wrapper, *node, index) {
            inner.report(ViewError::Tree(error));
        }
    }
    inner.fragments.rehome(fragment, wrapper);
    inner.children_changed(parent);
    inner.children_changed(wrapper);
    if let Err(error) = inner.engine.set_style(&inner.tree, wrapper, column) {
        inner.report(ViewError::Layout(error));
    }
    let mut flex = Flex::default();
    for node in &nodes {
        let own = inner.data(*node).flex;
        flex.wide |= own.wide;
        flex.tall |= own.tall;
        inner.apply_flex(*node);
    }
    inner.make_flexible(wrapper, flex);
    inner.touch(wrapper, Dirty::LAYOUT);
    wrapper
}

fn wrap(inner: &mut Inner, node: NodeId, control: Option<Box<dyn CustomControl>>) -> NodeId {
    let Some(parent) = inner.tree.parent(node) else {
        return node;
    };
    let index = inner
        .tree
        .children(parent)
        .and_then(|children| children.iter().position(|child| *child == node))
        .unwrap_or(0);
    let attached = match control {
        Some(control) => inner.controls.mount(&mut inner.tree, parent, control),
        None => inner.tree.attach(parent, choscorui_core::Rect::default()),
    };
    let wrapper = match attached {
        Ok(wrapper) => wrapper,
        Err(error) => {
            inner.report(ViewError::Tree(error));
            return node;
        }
    };
    let moved = inner
        .tree
        .place_child(parent, wrapper, index)
        .and_then(|()| inner.tree.place_child(wrapper, node, 0));
    if let Err(error) = moved {
        inner.report(ViewError::Tree(error));
    }
    inner.fragments.replace_node(node, wrapper);
    inner.children_changed(parent);
    let fragment = inner.fragments.root_of(wrapper);
    inner.fragments.push_node(fragment, node);
    let mut own = inner.engine.style(node).cloned().unwrap_or_default();
    let outer = LayoutStyle {
        kind: LayoutKind::Overlay,
        grow: own.grow,
        shrink: own.shrink,
        align_self: own.align_self,
        justify_self: own.justify_self,
        grid: own.grid,
        ..LayoutStyle::default()
    };
    own.grow = 0.0;
    own.align_self = None;
    own.justify_self = None;
    own.grid = choscorui_core::GridPlacement::cell(0, 0);
    for (target, style) in [(node, own), (wrapper, outer)] {
        if let Err(error) = inner.engine.set_style(&inner.tree, target, style) {
            inner.report(ViewError::Layout(error));
        }
    }
    let flex = inner.data(node).flex;
    inner.data(wrapper).flex = flex;
    inner.apply_flex(node);
    inner.touch(wrapper, Dirty::LAYOUT);
    wrapper
}

fn layout_node(inner: &mut Inner, target: &mut Target) -> NodeId {
    if !target.wrapper || target.painted {
        target.node = wrap(inner, target.node, None);
        target.wrapper = true;
        target.painted = false;
    }
    target.node
}

pub(super) fn update_style(inner: &mut Inner, node: NodeId, change: impl FnOnce(&mut LayoutStyle)) {
    let mut style = inner.engine.style(node).cloned().unwrap_or_default();
    change(&mut style);
    if let Err(error) = inner.engine.set_style(&inner.tree, node, style) {
        inner.report(ViewError::Layout(error));
    }
    inner.touch(node, Dirty::LAYOUT);
}

fn parent_axis(inner: &Inner, node: NodeId) -> Option<Axis> {
    let parent = inner.tree.parent(node)?;
    match inner.engine.style(parent).map(|style| &style.kind) {
        Some(LayoutKind::Stack { axis, .. }) => Some(*axis),
        _ => None,
    }
}

fn reserve_layer(cx: &mut Cx, target: &mut Target) -> usize {
    target.painted = true;
    let layers = &mut cx.inner.data(target.node).decor.layers;
    layers.push(Layer::Background(Fill::Color(
        choscorui_core::Color::TRANSPARENT,
    )));
    layers.len() - 1
}

fn set_layer(inner: &mut Inner, node: NodeId, index: usize, next: Layer) {
    let layers = &mut inner.data(node).decor.layers;
    if layers.get(index) != Some(&next) {
        if let Some(slot) = layers.get_mut(index) {
            *slot = next;
        }
        inner.touch(node, Dirty::PAINT);
    }
}

fn add_fill(
    cx: &mut Cx,
    env: &Env,
    target: &mut Target,
    live: Live<Fill>,
    layer: impl Fn(Fill) -> Layer + 'static,
) {
    let (node, index) = (target.node, reserve_layer(cx, target));
    cx.animate_fill(env, node, live, move |inner, fill| {
        set_layer(inner, node, index, layer(fill));
    });
}

fn text_look(live: Live<bool>, set: fn(&mut TextEnv, Live<bool>)) -> Modifier {
    Modifier::TextLook(Rc::new(move |text| set(text, live.clone())))
}

fn uniform(scale: Live<f64>) -> Live<Size> {
    let square = |scale| Size::new(scale, scale);
    match scale {
        Live::Value(scale) => Live::Value(square(scale)),
        live => Live::Computed(Rc::new(move || square(live.get()))),
    }
}

fn patch_value<T: Clone + 'static>(
    cx: &mut Cx,
    node: NodeId,
    patch: &Rc<RefCell<Patch>>,
    live: Live<T>,
    set: impl Fn(&mut Patch, T) + 'static,
) {
    let patch = patch.clone();
    cx.bind(live, move |inner, value| {
        set(&mut patch.borrow_mut(), value);
        inner.styles.clear_cache();
        inner.touch(node, Dirty::LAYOUT);
    });
}

#[allow(
    clippy::too_many_arguments,
    reason = "the mount state of one Styled view, passed to each modifier"
)]
fn apply(
    cx: &mut Cx,
    env: &Env,
    modifier: Modifier,
    target: &mut Target,
    inner_node: NodeId,
    control: bool,
    patch: &Rc<RefCell<Patch>>,
    patched: &mut bool,
) {
    let on_control = control && target.node == inner_node;
    match modifier {
        Modifier::Padding(edges) => {
            let tokens = parent_tokens(cx);
            let insets = edges.insets(&tokens, env.direction());
            let node = layout_node(cx.inner, target);
            update_style(cx.inner, node, |style| {
                style.padding = Insets {
                    left: style.padding.left + insets.left,
                    top: style.padding.top + insets.top,
                    right: style.padding.right + insets.right,
                    bottom: style.padding.bottom + insets.bottom,
                };
            });
        }
        Modifier::Frame(frame) => {
            let node = layout_node(cx.inner, target);
            let axis = parent_axis(cx.inner, node);
            let sides = |_: &Inner, frame: &Frame| {
                let side = |side: Option<f64>| side.unwrap_or(f64::NAN);
                [side(frame.width), side(frame.height), 0.0, 0.0]
            };
            cx.animate_by(env, frame, sides, move |inner, frame, value| {
                let mut frame = *frame;
                if let Some([width, height, ..]) = value {
                    frame.width = frame.width.map(|_| width.max(0.0));
                    frame.height = frame.height.map(|_| height.max(0.0));
                }
                let (vertical, horizontal) = frame.alignment.items();
                inner.data(node).child_align = Some((vertical, horizontal));
                inner.children_changed(node);
                update_style(inner, node, |style| {
                    if let Some(width) = frame.width {
                        style.width = Length::Points(width);
                    }
                    if let Some(height) = frame.height {
                        style.height = Length::Points(height);
                    }
                    style.min = Size::new(
                        style.min.width.max(frame.min.width),
                        style.min.height.max(frame.min.height),
                    );
                    style.max = Size::new(
                        style
                            .max
                            .width
                            .min(frame.max_width.unwrap_or(f64::INFINITY)),
                        style
                            .max
                            .height
                            .min(frame.max_height.unwrap_or(f64::INFINITY)),
                    );
                    match axis {
                        Some(Axis::Horizontal) => {
                            if frame.width.is_some() {
                                style.grow = 0.0;
                            }
                            if frame.height.is_some()
                                && style.align_self == Some(ItemAlign::Stretch)
                            {
                                style.align_self = None;
                            }
                        }
                        Some(Axis::Vertical) => {
                            if frame.height.is_some() {
                                style.grow = 0.0;
                            }
                            if frame.width.is_some() && style.align_self == Some(ItemAlign::Stretch)
                            {
                                style.align_self = None;
                            }
                        }
                        None => {
                            if frame.width.is_some()
                                && style.justify_self == Some(ItemAlign::Stretch)
                            {
                                style.justify_self = None;
                            }
                            if frame.height.is_some()
                                && style.align_self == Some(ItemAlign::Stretch)
                            {
                                style.align_self = None;
                            }
                        }
                    }
                });
                let data = inner.data(node);
                data.flex.wide &= frame.width.is_none();
                data.flex.tall &= frame.height.is_none();
                let infinite = |max: Option<f64>| max.is_some_and(f64::is_infinite);
                let flex = Flex {
                    wide: frame.width.is_none() && infinite(frame.max_width),
                    tall: frame.height.is_none() && infinite(frame.max_height),
                };
                inner.make_flexible(node, flex);
            });
        }
        Modifier::Priority(priority) => {
            let node = target.node;
            update_style(cx.inner, node, |style| style.grow = priority);
        }
        Modifier::FixedSize => {
            let node = target.node;
            update_style(cx.inner, node, |style| style.shrink = false);
        }
        Modifier::AspectRatio(ratio) => {
            let node = layout_node(cx.inner, target);
            if ratio.is_finite() && ratio > 0.0 {
                cx.inner.data(node).aspect = Some(ratio);
                cx.inner.data(node).child_align = Some((ItemAlign::Stretch, ItemAlign::Stretch));
                cx.inner.aspects.insert(node);
                cx.inner.children_changed(node);
            }
        }
        Modifier::Offset(offset) => {
            let node = target.node;
            cx.animate_pose(env, node, offset, |pose, offset: Point| {
                pose.offset = offset
            });
        }
        Modifier::Scale(scale) => {
            target.painted = true;
            cx.animate_pose(env, target.node, scale, |pose, scale: Size| {
                pose.scale = Point::new(scale.width, scale.height);
            });
        }
        Modifier::Rotation(radians) => {
            target.painted = true;
            cx.animate_pose(env, target.node, radians, |pose, radians: f64| {
                pose.rotation = radians;
            });
        }
        Modifier::Anchor(anchor) => {
            let mut pose = cx.inner.tree.pose(target.node);
            pose.anchor = Point::new(anchor.x, anchor.y);
            if let Err(error) = cx.inner.tree.set_pose(target.node, pose) {
                cx.inner.report(ViewError::Tree(error));
            }
        }
        Modifier::LayoutAnimation(animation, matched) => {
            transition::add_glide(cx, target.node, animation.or(env.animation), matched);
        }
        Modifier::Transition(transition) => {
            transition::add_transition(cx, target.node, env, transition);
        }
        Modifier::Hidden(hidden) => {
            let node = target.node;
            cx.bind(hidden, move |inner, hidden| {
                let data = inner.data(node);
                data.decor.opacity = if hidden { 0.0 } else { 1.0 };
                data.access.hidden = hidden;
                let _ = inner.tree.set_concealed(node, hidden);
                inner.touch(node, Dirty::PAINT.with(Dirty::SEMANTICS));
            });
        }
        Modifier::Background(fill) if on_control => {
            *patched = true;
            patch_value(cx, inner_node, patch, fill, |patch, fill| {
                patch.background = Some(fill);
            });
        }
        Modifier::Background(fill) => add_fill(cx, env, target, fill, Layer::Background),
        Modifier::Border(fill, width) if on_control => {
            *patched = true;
            patch_value(cx, inner_node, patch, fill, move |patch, fill| {
                patch.border = Some((fill, width));
            });
        }
        Modifier::Border(fill, width) => {
            add_fill(cx, env, target, fill, move |fill| {
                Layer::Border(fill, width)
            });
        }
        Modifier::CornerRadius(radius) => {
            if on_control {
                *patched = true;
                patch_value(cx, inner_node, patch, radius.clone(), |patch, radius| {
                    patch.radius = Some(radius);
                });
            }
            let node = target.node;
            cx.animate_corner(env, node, radius, move |inner, radius| {
                inner.data(node).decor.radius = Some(radius);
                inner.touch(node, Dirty::PAINT);
            });
        }
        Modifier::Shadow(shadow) if on_control => {
            *patched = true;
            patch_value(cx, inner_node, patch, shadow, |patch, shadow| {
                patch.shadow = Some(shadow);
            });
        }
        Modifier::Shadow(shadow) => {
            let (node, index) = (target.node, reserve_layer(cx, target));
            cx.bind(shadow, move |inner, shadow| {
                set_layer(inner, node, index, Layer::Shadow(shadow));
            });
        }
        Modifier::Opacity(opacity) => {
            let node = target.node;
            target.painted = true;
            cx.animate(env, opacity, move |inner, opacity| {
                inner.data(node).decor.opacity = opacity.clamp(0.0, 1.0);
                inner.touch(node, Dirty::PAINT);
            });
        }
        Modifier::KeepTogether => {
            cx.inner.data(target.node).page = super::printing::PageRule::Whole;
        }
        Modifier::Attach(attach) => attach(cx, target.node),
        Modifier::Decorate(attach) => {
            target.painted = true;
            attach(cx, target.node);
        }
        Modifier::Clip => {
            target.painted = true;
            cx.inner.data(target.node).decor.clip = true;
            if let Err(error) = cx.inner.tree.set_clips(target.node, true) {
                cx.inner.report(ViewError::Tree(error));
            }
        }
        Modifier::Ring(fill, width) => {
            add_fill(cx, env, target, fill, move |fill| Layer::Ring(fill, width));
        }
        Modifier::Foreground(fill) if on_control => {
            *patched = true;
            patch_value(cx, inner_node, patch, fill, |patch, fill| {
                patch.foreground = Some(fill);
            });
        }
        Modifier::TextStyle(preset) if on_control => {
            *patched = true;
            patch_value(cx, inner_node, patch, preset, |patch, preset| {
                patch.preset = Some(preset);
            });
        }
        Modifier::Family(family) if on_control => {
            *patched = true;
            patch_value(cx, inner_node, patch, family, |patch, family| {
                patch.family = Some(family);
            });
        }
        Modifier::Weight(weight) if on_control => {
            *patched = true;
            patch_value(cx, inner_node, patch, weight, |patch, weight| {
                patch.weight = Some(weight);
            });
        }
        Modifier::Tracking(tracking) if on_control => {
            *patched = true;
            patch_value(cx, inner_node, patch, tracking, |patch, tracking| {
                patch.tracking = Some(tracking);
            });
        }
        Modifier::Access(field, value) => {
            let node = inner_node;
            cx.bind(value, move |inner, value| {
                let access = &mut inner.data(node).access;
                match field {
                    AccessField::Label => access.label = Some(value),
                    AccessField::Hint => access.hint = Some(value),
                    AccessField::Value => access.value = Some(value),
                }
                inner.touch(node, Dirty::SEMANTICS);
            });
        }
        Modifier::AccessAction(name, action) => {
            let actions = &mut cx.inner.data(inner_node).actions;
            let index = actions.len();
            actions.push((String::new(), action));
            cx.bind(name, move |inner, name| {
                if let Some(entry) = inner.data(inner_node).actions.get_mut(index) {
                    entry.0 = name;
                }
                inner.touch(inner_node, Dirty::SEMANTICS);
            });
        }
        Modifier::AccessRole(role) => {
            cx.inner.data(inner_node).access.role = Some(role);
            cx.inner.touch(inner_node, Dirty::SEMANTICS);
        }
        Modifier::AccessHidden(hidden) => {
            let node = inner_node;
            cx.bind(hidden, move |inner, hidden| {
                inner.data(node).access.hidden = hidden;
                inner.touch(node, Dirty::SEMANTICS);
            });
        }
        Modifier::AccessBusy(busy) => {
            let node = inner_node;
            cx.bind(busy, move |inner, busy| {
                inner.data(node).access.busy = busy;
                inner.touch(node, Dirty::SEMANTICS);
            });
        }
        Modifier::Shortcut(key, modifiers, action) => {
            cx.inner.shortcuts.push(ShortcutEntry {
                node: inner_node,
                key,
                modifiers,
                action,
            });
        }
        Modifier::KeyPress(key, action) => {
            cx.inner.key_presses.push(ShortcutEntry {
                node: inner_node,
                key,
                modifiers: ShortcutModifiers::default(),
                action,
            });
        }
        Modifier::Press(action) => cx.inner.presses.push(PressEntry {
            node: inner_node,
            action,
        }),
        Modifier::Gesture(gesture) => {
            let enabled: Rc<Cell<bool>> = Rc::new(Cell::new(true));
            let live = enabled.clone();
            cx.bind(env.disabled.clone(), move |_, disabled| live.set(!disabled));
            cx.inner.gestures.add(target.node, enabled, gesture);
        }
        Modifier::ScrollId(id) => cx.inner.data(target.node).scroll_id = Some(id),
        Modifier::Visible(part, action) => cx.inner.watch(target.node, part, action),
        Modifier::FindScope(find) => {
            let opened = find.clone();
            cx.inner.shortcuts.push(ShortcutEntry {
                node: inner_node,
                key: Key::Character('f'),
                modifiers: ShortcutModifiers {
                    command: true,
                    ..ShortcutModifiers::default()
                },
                action: Rc::new(move || opened.open()),
            });
        }
        Modifier::WindowDrag => {
            let (window, zoomed) = (env.window().clone(), env.window().clone());
            let drag = Gesture::Drag(Rc::new(move |drag: Drag| {
                if drag.phase == DragPhase::Began {
                    window.begin_drag();
                }
            }));
            let zoom = Gesture::Tap(2, Rc::new(move |_| zoomed.zoom()));
            for gesture in [drag, zoom] {
                cx.inner
                    .gestures
                    .add(target.node, Rc::new(Cell::new(true)), gesture);
            }
        }
        Modifier::Cursor(shape) => {
            let current: Rc<RefCell<CursorShape>> = Rc::default();
            let live = current.clone();
            cx.bind(shape, move |inner, shape| {
                live.replace(shape);
                inner.needs_paint = true;
            });
            let gesture = Gesture::Cursor(current, inner_node);
            cx.inner
                .gestures
                .add(target.node, Rc::new(Cell::new(true)), gesture);
        }
        Modifier::OnMessage(handler) => cx.inner.data(inner_node).handlers.push(handler),
        Modifier::Focused(binding) => {
            let node = inner_node;
            cx.inner.data(node).focus_binding = Some(binding);
            cx.react(move |inner| {
                let wanted = binding.try_get().unwrap_or(false);
                let focused = inner.tree.focus() == Some(node);
                if wanted && !focused {
                    inner.controls.move_focus(&mut inner.tree, Some(node));
                    inner.touch(node, Dirty::PAINT.with(Dirty::SEMANTICS));
                } else if !wanted && focused {
                    inner.controls.move_focus(&mut inner.tree, None);
                    inner.touch(node, Dirty::PAINT.with(Dirty::SEMANTICS));
                }
            });
        }
        Modifier::Focusable(focusable) => {
            if let Err(error) = cx.inner.tree.set_focusable(inner_node, focusable) {
                cx.inner.report(ViewError::Tree(error));
            }
        }
        Modifier::Present(present) => present(cx, inner_node),
        Modifier::Trigger(trigger) => {
            let control = (trigger.control)(cx.inner);
            let wrapper = wrap(cx.inner, target.node, Some(control));
            cx.inner.data(wrapper).silent = true;
            target.node = wrapper;
            target.wrapper = true;
            target.painted = true;
            (trigger.mount)(cx, wrapper, inner_node);
        }
        Modifier::Toaster(spec) => toast::mount_toaster(cx, env, spec),
        Modifier::Toast(presented, make) => toast::post(cx, env, presented, make),
        Modifier::FileDialog(presented, request, done) => {
            file_dialog::mount(cx, env, presented, request, done);
        }
        _ => {}
    }
}

fn install_patch(cx: &mut Cx, node: NodeId, patch: Rc<RefCell<Patch>>) {
    let own = cx.inner.nodes.get(&node).and_then(|data| data.instance);
    let inherited = own.unwrap_or_else(|| {
        cx.inner
            .themes
            .resolve(&cx.inner.tree, node)
            .map_or_else(|_| parent_tokens(cx).recipes, |tokens| tokens.recipes)
    });
    let set = cx.inner.new_recipe_set();
    let kind = cx.inner.nodes.get(&node).and_then(|data| data.kind);
    for each in ControlKind::ALL {
        let base = cx
            .inner
            .styles
            .recipe(inherited, *each)
            .or_else(|| cx.inner.styles.recipe(RecipeSet::DEFAULT, *each));
        cx.inner.styles.set_recipe(
            set,
            *each,
            Rc::new(PatchRecipe {
                patch: patch.clone(),
                base,
                kind,
            }),
        );
    }
    if let Some(own) = own {
        cx.inner.styles.remove_set(own);
    }
    cx.inner.data(node).instance = Some(set);
    cx.inner.sync_theme(node);
}

fn apply_theme(cx: &mut Cx, node: NodeId, modifiers: Vec<Modifier>) {
    cx.inner.data(node).themed = true;
    let mut recipes: Option<RecipeSet> = None;
    for modifier in modifiers {
        match modifier {
            Modifier::Theme(theme) => cx.bind(theme, move |inner, (base, scheme)| {
                let data = inner.data(node);
                data.theme.base = Some(base);
                data.theme.scheme = Some(scheme);
                inner.sync_theme(node);
            }),
            Modifier::Scheme(scheme) => cx.bind(scheme, move |inner, scheme| {
                inner.data(node).theme.scheme = Some(scheme);
                inner.sync_theme(node);
            }),
            Modifier::Token(role, fill) => cx.bind(fill, move |inner, fill| {
                let color = match fill {
                    Fill::Color(color) => color,
                    Fill::Role(source) => {
                        let parent = inner.tree.parent(node).unwrap_or(node);
                        inner
                            .themes
                            .resolve(&inner.tree, parent)
                            .unwrap_or_else(|_| inner.themes.application())
                            .color(source)
                    }
                };
                inner.data(node).theme.roles.set(role, color);
                inner.sync_theme(node);
            }),
            Modifier::Recipe(kind, recipe) => {
                let set = match recipes {
                    Some(set) => set,
                    None => {
                        let inherited = parent_tokens(cx).recipes;
                        let set = cx.inner.new_recipe_set();
                        cx.inner.styles.copy_set(inherited, set);
                        cx.inner.on_dispose(
                            cx.scope,
                            Box::new(move |inner| inner.styles.remove_set(set)),
                        );
                        recipes = Some(set);
                        set
                    }
                };
                cx.inner.styles.set_recipe(set, kind, recipe);
                cx.inner.data(node).theme.recipes = Some(set);
                cx.inner.sync_theme(node);
            }
            _ => {}
        }
    }
}
