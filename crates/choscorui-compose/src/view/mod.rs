mod actions;
pub use actions::{AppAction, AppActions, WindowAction, WindowActions};
mod animate;
pub use animate::{with_animation, with_animation_then};
mod builtins;
mod canvas;
pub(crate) mod commands;
mod configured;
mod containers;
mod control;
mod control_ref;
mod dialogs;
mod document;
pub use document::{Document, DocumentContent, DocumentError, DocumentFormat};
mod drag;
pub use drag::{DragRequest, Dropped};
mod adapt;
mod dynamic;
pub use adapt::{FirstThatFits, Layout, SizeReader};
mod effects;
pub use effects::{Gradient, Shape, ShapeView, Svg};
mod env;
mod field;
mod file_dialog;
mod find;
pub use find::{FindBar, TextFind};
mod focus;
mod focused_value;
mod form;
mod fragment;
mod gathered;
mod gesture;
mod panels;
mod sheet_stops;
pub use gesture::{Drag, DragPhase, Tap, Wheel};
mod host;
mod hover_card;
mod image_load;
pub use image_load::ImageSource;
mod image_view;
pub use image_view::{ImageFit, ImageView};
mod inspector;
pub use inspector::ViewInfo;
mod layout;
mod lazy;
mod link;
pub use link::{Link, ShareButton};
mod limits;
mod media;
mod menus;
mod modifier;
mod motion;
pub use media::Media;
mod native;
pub use native::{NativeView, Video};
mod navigation;
pub use navigation::{NavigationStack, Navigator, Screen};
mod paint;
mod present;
mod printing;
pub use printing::{PageBreak, PrintError, Printer};
mod resizable;
mod rich_text;
pub use rich_text::{Markdown, RichText};
mod row_list;
pub use row_list::{RowList, move_rows};
mod row_list_controls;
mod scope;
mod scroll;
mod scroll_control;
pub use scroll::{
    ScrollAlign, ScrollMetrics, ScrollPosition, ScrollSnap, ScrollTarget, ScrollView,
};
mod state;
mod storage;
mod text;
mod timeline;
pub use timeline::{KeyframeAnimator, Keyframes, PhaseAnimator, Timeline};
mod toast;
mod tooltip;
mod transition;
pub use transition::{Edge, Transition, UnitPoint};
mod widgets;
mod widgets_chat;
mod widgets_data;
mod widgets_form;
mod widgets_hosted;
mod widgets_shell;

pub use builtins::{
    Calendar, Combobox, Progress, RadioGroup, Slider, SpinBox, Tabs, TextEditor, TextField,
};
pub use canvas::{Canvas, CanvasContext};
pub use commands::CommandMenu;
pub use configured::Configured;
pub use containers::{GroupBox, StackedContainer};
pub use control::{ControlView, CustomView};
pub use control_ref::ControlRef;
pub use dialogs::{FontDialog, InputDialog};
pub use dynamic::{Branch, Dynamic, ForEach};
pub use env::{Announcer, Corner, Elevation, Env, Fill, Metric, TextEnv};
pub use field::{Field, FieldContent, FieldGroup, FieldSeparator, FieldSet, FieldTitle};
pub use focus::FocusFrame;
pub use focused_value::{FocusContent, FocusedValue};
pub use form::{Form, FormRow};
pub use gathered::Gathered;
pub use host::{Cx, ViewError, ViewHost};
pub use layout::{
    Alignment, Divider, Grid, GridItem, Group, HStack, HorizontalAlignment, Spacer, VStack,
    VerticalAlignment, ZStack,
};
pub use lazy::{LazyHStack, LazyVStack};
pub use menus::MenuChoice;
pub use modifier::{Edges, Frame, Styled, ViewExt, ViewModifier};
pub use panels::{Searchable, SidePanel};
pub use resizable::Resizable;
pub use sheet_stops::SheetStop;
pub use state::{Binding, Fixed, Handle, IntoLive, Live, Memo, Reading, State, take_handle_errors};
pub use storage::{Storage, StorageError, StoredValue};
pub use text::{IntoTextArg, Localized, Text, TextContent};
pub use widgets::{
    Accordion, Alert, AspectRatio, Attachment, Avatar, Badge, Breadcrumb, Button, ButtonGroup,
    Card, Carousel, Chart, Checkbox, Collapsible, Command, ContextMenu, DataTable, DatePicker,
    Dialog, EmptyState, FieldText, Input, InputOtp, Items, Kbd, List, Marker, Menubar,
    NavigationMenu, Pagination, Popover, RangeSlider, Select, Sidebar, Skeleton, Spinner, Switch,
    Textarea, Toggle, ToggleGroup,
};
pub use widgets_chat::{Message, MessageScroller, Questionnaire};
pub use widgets_data::{ColumnBrowser, HeaderView, ItemGroup};
pub use widgets_form::{
    ColorPicker, DateTimeEdit, DecimalSpinBox, Dial, InputGroup, KeySequenceEdit, Label,
    NumericDisplay,
};
pub use widgets_hosted::{
    AlertDialog, AvatarGroup, CommandLink, DropdownMenu, FontChooser, ScrollBar, Toaster, ToolBox,
    ToolButton,
};
pub use widgets_shell::{Dock, FileDialog, SizeGrip, StatusBar, TitleBar, Toolbar};
mod window_bar;
pub use window_bar::WindowBar;

pub trait View: 'static {
    fn body(&self, cx: &mut Cx) -> impl View {
        let _ = cx;
        Empty
    }

    #[doc(hidden)]
    fn mount(self, cx: &mut Cx)
    where
        Self: Sized,
    {
        let body = self.body(cx);
        body.mount(cx);
    }

    fn into_any(self) -> AnyView
    where
        Self: Sized,
    {
        AnyView::new(self)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Empty;

impl View for Empty {
    fn mount(self, _cx: &mut Cx) {}
}

type Mounter = Box<dyn FnOnce(&mut Cx)>;

pub struct AnyView(Mounter);

impl AnyView {
    pub fn new(view: impl View) -> Self {
        Self(Box::new(move |cx| view.mount(cx)))
    }
}

impl View for AnyView {
    fn mount(self, cx: &mut Cx) {
        (self.0)(cx);
    }

    fn into_any(self) -> AnyView {
        self
    }
}

impl std::fmt::Debug for AnyView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AnyView")
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Either<A, B> {
    Left(A),
    Right(B),
}

impl<A: View, B: View> View for Either<A, B> {
    fn mount(self, cx: &mut Cx) {
        match self {
            Self::Left(view) => view.mount(cx),
            Self::Right(view) => view.mount(cx),
        }
    }
}

impl<V: View> View for Option<V> {
    fn mount(self, cx: &mut Cx) {
        if let Some(view) = self {
            view.mount(cx);
        }
    }
}

impl<V: View> View for Vec<V> {
    fn mount(self, cx: &mut Cx) {
        for view in self {
            view.mount(cx);
        }
    }
}

macro_rules! tuple_view {
    ($($name:ident $index:tt),+) => {
        impl<$($name: View),+> View for ($($name,)+) {
            fn mount(self, cx: &mut Cx) {
                $(self.$index.mount(cx);)+
            }
        }
    };
}

tuple_view!(A 0);
tuple_view!(A 0, B 1);
tuple_view!(A 0, B 1, C 2);
tuple_view!(A 0, B 1, C 2, D 3);
tuple_view!(A 0, B 1, C 2, D 3, E 4);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14);
tuple_view!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15);
