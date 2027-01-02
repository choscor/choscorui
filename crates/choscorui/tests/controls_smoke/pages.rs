use choscorui::compose::view::*;
use choscorui::controls::{
    ChartKind, ChartSeries, CommandId, CommandItem, DialogButton, DialogButtonRole, DockArea,
    DockLayout, DockPanel, DockTarget, HeaderColumn, ListEntry, MenuItem, NavigationLink, PanelId,
    ScrollOrientation, SidebarItem, StatusSection, ToggleItem, ToolbarArea, ToolbarItem,
};
use choscorui::core::{
    CivilDate, ColorRole, Icon, Image, ItemData, ItemModel, ListStore, Role, SemanticRole,
    StringListModel, TreeStore, Value,
};

pub struct Page {
    pub title: &'static str,
    pub build: fn(&mut Cx) -> AnyView,
    pub probe: Probe,
    pub shows: &'static [(SemanticRole, &'static str)],
}

#[derive(Clone, Copy)]
pub enum Probe {
    Look,
    Activate(&'static str),
    Focus(&'static str),
}

pub const ENABLED: &str = "Enabled";

pub const PAGES: &[Page] = &[
    Page {
        title: "Text",
        build: text,
        probe: Probe::Look,
        shows: &[
            (SemanticRole::Group, ""),
            (SemanticRole::Button, "Choices"),
            (SemanticRole::Checkbox, ENABLED),
            (SemanticRole::StaticText, "Xin chào 世界"),
            (SemanticRole::TextField, "Name"),
            (SemanticRole::PasswordField, "Password"),
            (SemanticRole::ScrollArea, ""),
        ],
    },
    Page {
        title: "Choices",
        build: choices,
        probe: Probe::Look,
        shows: &[
            (SemanticRole::RadioGroup, "Paper size"),
            (SemanticRole::RadioButton, "A4"),
            (SemanticRole::Switch, "Wi-Fi"),
            (SemanticRole::ComboBox, "Fruit"),
            (SemanticRole::PopUpButton, "Status"),
            (SemanticRole::TabList, "Settings"),
            (SemanticRole::Tab, "General"),
            (SemanticRole::TabPanel, "Startup behavior"),
        ],
    },
    Page {
        title: "Ranges",
        build: ranges,
        probe: Probe::Look,
        shows: &[
            (SemanticRole::Slider, "Volume"),
            (SemanticRole::SpinButton, "Copies"),
            (SemanticRole::ProgressIndicator, "Download"),
            (SemanticRole::ScrollBar, "Lines"),
        ],
    },
    Page {
        title: "Lists",
        build: lists,
        probe: Probe::Look,
        shows: &[
            (SemanticRole::List, "Records"),
            (SemanticRole::ListItem, "Record 0"),
            (SemanticRole::Tree, "Places"),
        ],
    },
    Page {
        title: "Tables",
        build: tables,
        probe: Probe::Look,
        shows: &[
            (SemanticRole::Table, "Payments"),
            (SemanticRole::SearchField, "Filter"),
            (SemanticRole::ColumnHeader, "City"),
            (SemanticRole::Row, "Huế, 3"),
            (SemanticRole::Cell, "Huế"),
        ],
    },
    Page {
        title: "Pictures",
        build: pictures,
        probe: Probe::Look,
        shows: &[(SemanticRole::Image, "Ana Lee")],
    },
    Page {
        title: "Shell",
        build: shell,
        probe: Probe::Look,
        shows: &[
            (SemanticRole::Toolbar, "Editor"),
            (SemanticRole::StatusBar, "Status"),
            (SemanticRole::Link, "Home"),
            (SemanticRole::MenuBar, "Commands"),
            (SemanticRole::MenuBarItem, "Format"),
        ],
    },
    Page {
        title: "Alert",
        build: alert,
        probe: Probe::Activate("Close file"),
        shows: &[(SemanticRole::Dialog, "Unsaved changes")],
    },
    Page {
        title: "Menu",
        build: menu,
        probe: Probe::Activate("Edit"),
        shows: &[
            (SemanticRole::Menu, "Edit"),
            (SemanticRole::MenuItem, "Cut"),
        ],
    },
    Page {
        title: "Tooltip",
        build: tooltip,
        probe: Probe::Focus("Bold"),
        shows: &[(SemanticRole::Tooltip, "Make the selection bold")],
    },
];

pub struct Showcase {
    pub page: choscorui::Property<usize>,
    pub enabled: choscorui::Property<bool>,
}

struct Shown(usize);

impl View for Shown {
    fn body(&self, cx: &mut Cx) -> impl View {
        (PAGES[self.0].build)(cx)
    }
}

impl View for Showcase {
    fn body(&self, _: &mut Cx) -> impl View {
        let (shown, chosen) = (self.page.clone(), self.page.clone());
        let (on, set, enabled) = (
            self.enabled.clone(),
            self.enabled.clone(),
            self.enabled.clone(),
        );
        let buttons = ForEach::new(
            (0..PAGES.len()).collect::<Vec<_>>(),
            |index| *index,
            move |index: &usize| {
                let (index, chosen) = (*index, chosen.clone());
                Button::new(PAGES[index].title, move || chosen.set(index))
            },
        );
        VStack::new((
            HStack::new(buttons),
            Checkbox::new(
                ENABLED,
                Binding::new(move || on.get(), move |value| set.set(value)),
            ),
            ScrollView::new(Dynamic::new(move || {
                Shown(shown.get()).disabled(!enabled.get()).into_any()
            })),
        ))
    }
}

const MARKDOWN: &str = "# Title\n\nA **bold** word.\n\n| City | Amount |\n|---|---|\n| Huế | 3 |\n";

fn text(cx: &mut Cx) -> AnyView {
    VStack::new((
        Text::new("Xin chào 世界"),
        Label::new("Caption"),
        TextField::new("Name", cx.state("Lựu".to_owned()).binding()),
        Input::password("Password", cx.state("hunter2".to_owned()).binding()),
        Textarea::new("Note", cx.state(String::new()).binding()),
        TextEditor::new("Document", cx.state("Lines\nof text".to_owned()).binding())
            .frame(Frame::size(320.0, 80.0)),
        Markdown::new(MARKDOWN.to_owned()),
        InputOtp::new("Code", 4, cx.state(String::new()).binding()),
        Kbd::new("Esc"),
        Kbd::keys(vec!["Ctrl".to_owned(), "K".to_owned()]),
        Divider,
    ))
    .into_any()
}

fn fruits(_: &Env) -> Vec<ListEntry> {
    ["Apple", "Banana"].map(ListEntry::option).to_vec()
}

fn styles(_: &Env) -> Vec<ToggleItem> {
    ["Left", "Right"].map(ToggleItem::new).to_vec()
}

fn choices(cx: &mut Cx) -> AnyView {
    let strings = |values: &[&str]| -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    };
    let (sizes, tabs, cities) = (
        strings(&["A4", "Letter"]),
        strings(&["General", "Advanced"]),
        strings(&["Huế", "Đà Lạt"]),
    );
    VStack::new((
        RadioGroup::new(
            "Paper size",
            move |_: &Env| sizes.clone(),
            cx.state(0).binding(),
        ),
        Switch::new("Wi-Fi", cx.state(true).binding()),
        Toggle::new("Italic", cx.state(false).binding()),
        ToggleGroup::single("Alignment", styles, cx.state(Some(0)).binding()),
        ToggleGroup::multiple("Styles", styles, cx.state(vec![1]).binding()),
        Select::new("Fruit", fruits, cx.state(None).binding()),
        Select::native("Status", fruits, cx.state(None).binding()),
        Combobox::new(
            "City",
            move |_: &Env| cities.clone(),
            cx.state(None).binding(),
        ),
        Tabs::new(
            "Settings",
            move |_: &Env| tabs.clone(),
            cx.state(0).binding(),
        ),
        Text::new("Startup behavior").accessibility_role(SemanticRole::TabPanel),
    ))
    .into_any()
}

fn ranges(cx: &mut Cx) -> AnyView {
    VStack::new((
        Slider::new("Volume", cx.state(40).binding()).frame(Frame::new().width(240.0)),
        RangeSlider::new("Price", cx.state((20.0, 60.0)).binding())
            .frame(Frame::new().width(240.0)),
        SpinBox::new("Copies", cx.state(2).binding()),
        Progress::new("Download", cx.state(35_u32)).frame(Frame::new().width(240.0)),
        ScrollBar::new(
            "Lines",
            ScrollOrientation::Vertical,
            1_000.0,
            100.0,
            cx.state(0.0).binding(),
        )
        .frame(Frame::size(16.0, 100.0)),
        Dial::new("Angle", cx.state(30).binding()).frame(Frame::size(100.0, 100.0)),
        Spinner::new("Loading"),
    ))
    .into_any()
}

fn lists(cx: &mut Cx) -> AnyView {
    let records = || {
        let rows = (0..1_000).map(|row| format!("Record {row}"));
        Box::new(StringListModel::from_strings(rows.collect::<Vec<_>>())) as Box<dyn ItemModel>
    };
    let places = |_: &Env| {
        let mut tree = TreeStore::new(1);
        let countries = tree
            .insert(None, 0, vec!["Việt Nam".to_owned()])
            .expect("a valid place");
        tree.insert(Some(countries[0]), 0, vec!["Huế".to_owned()])
            .expect("a valid place");
        Box::new(tree) as Box<dyn ItemModel>
    };
    VStack::new((
        List::new("Records", records, cx.state(Vec::new()).binding())
            .frame(Frame::size(320.0, 160.0)),
        ColumnBrowser::new("Places", places, cx.state(vec![0_usize]).binding())
            .frame(Frame::size(320.0, 160.0)),
    ))
    .into_any()
}

struct City(&'static str, i64);

impl ItemData for City {
    fn data(&self, column: usize, role: Role) -> Value {
        match (column, role) {
            (0, Role::Display | Role::Sort) => Value::Text(self.0.into()),
            (1, Role::Display) => Value::Text(self.1.to_string()),
            (1, Role::Sort) => Value::Int(self.1),
            _ => Value::None,
        }
    }
}

fn tables(cx: &mut Cx) -> AnyView {
    let payments = || {
        let mut store = ListStore::new(2);
        store.set_headers(["City", "Amount"]);
        store
            .insert(None, 0, vec![City("Huế", 3), City("Đà Lạt", 5)])
            .expect("valid rows");
        Box::new(store) as Box<dyn ItemModel>
    };
    VStack::new((
        DataTable::new(
            "Payments",
            payments,
            "Previous",
            "Next",
            cx.state(Vec::new()).binding(),
        )
        .with(|table| table.with_filter("Filter", Some(0))),
        HeaderView::new(
            |_: &Env| {
                vec![HeaderColumn {
                    title: "Name".into(),
                    width: 120.0,
                    min_width: 50.0,
                }]
            },
            cx.state(None).binding(),
        ),
        Calendar::new(cx.state(CivilDate::clamped(2026, 10, 12)).binding()),
        DatePicker::new(
            "Start",
            CivilDate::clamped(2026, 10, 12),
            cx.state(None).binding(),
        ),
    ))
    .into_any()
}

fn pictures(cx: &mut Cx) -> AnyView {
    let portrait = Image::from_fn(32, 32, |x, y| [(x * 8) as u8, 96, (y * 8) as u8, 255]);
    let chart = |kind| {
        Chart::new(
            "Visitors",
            kind,
            |_: &Env| vec!["January".to_owned(), "February".to_owned()],
            |_: &Env| vec![ChartSeries::new("Desktop", vec![186.0, 305.0])],
        )
        .frame(Frame::size(320.0, 140.0))
    };
    VStack::new((
        Avatar::new("Ana Lee", "AL").with(move |avatar| avatar.with_image(portrait.clone())),
        chart(ChartKind::Bar),
        chart(ChartKind::Pie),
        Canvas::new(|canvas, _| {
            let color = canvas.tokens.color(ColorRole::Primary);
            canvas.list.fill_rect(canvas.bounds, color);
        })
        .frame(Frame::size(80.0, 40.0)),
        Badge::new("New"),
        Alert::new("Heads up", "The picture loads."),
        Skeleton::new("Loading picture", 120.0, 16.0),
        Card::new("Album", "Two pictures"),
        Carousel::new(
            "Slides",
            "Previous slide",
            "Next slide",
            |_: &Env| vec!["One".to_owned(), "Two".to_owned()],
            cx.state(0).binding(),
        ),
        EmptyState::new("No albums", "Create the first album."),
        AspectRatio::new("Cover", 16.0 / 9.0).frame(Frame::new().width(160.0)),
        Marker::new("Today"),
        Attachment::new("photo.png"),
    ))
    .into_any()
}

fn shell(cx: &mut Cx) -> AnyView {
    let dock = || {
        let mut dock = DockLayout::new(24.0);
        let target = DockTarget::Tab {
            area: DockArea::Left,
            group: 0,
        };
        dock.add(PanelId(1), DockPanel::new("files", "Files"), target)
            .expect("a valid panel");
        dock
    };
    VStack::new((
        Toolbar::new("Editor", ToolbarArea::Top, |_: &Env| {
            vec![ToolbarItem::command("save", "Save", CommandId(1))]
        })
        .frame(Frame::new().width(320.0)),
        StatusBar::new("Ready", |_: &Env| {
            vec![StatusSection {
                key: "encoding".into(),
                text: "UTF-8".into(),
                width: 70.0,
            }]
        })
        .frame(Frame::new().width(320.0)),
        Breadcrumb::new("Path", |_: &Env| {
            vec!["Home".to_owned(), "Notes".to_owned()]
        }),
        Pagination::new(
            "Archive",
            "Previous page",
            "Next page",
            5_usize,
            cx.state(0).binding(),
        ),
        NavigationMenu::new("Site", |_: &Env| {
            vec![(
                "Learn".to_owned(),
                vec![NavigationLink::new("Guide", "Start here")],
            )]
        }),
        Menubar::new("Commands", |_: &Env| {
            vec![(
                "Format".to_owned(),
                vec![MenuItem::action("Bold", CommandId(2))],
            )]
        }),
        Sidebar::new(
            "Navigation",
            "Toggle sidebar",
            |_: &Env| {
                vec![(
                    "Mail".to_owned(),
                    vec![SidebarItem::new("Inbox", Icon::Inbox)],
                )]
            },
            cx.state(Some(0)).binding(),
        )
        .frame(Frame::size(240.0, 120.0)),
        Dock::new(move |_: &Env| dock()).frame(Frame::size(320.0, 120.0)),
        Command::new("Palette", "Search", |_: &Env| {
            vec![("All".to_owned(), vec![CommandItem::new("Open")])]
        }),
    ))
    .into_any()
}

fn alert(cx: &mut Cx) -> AnyView {
    let open = cx.state(false);
    let buttons = |_: &Env| vec![DialogButton::new("Cancel", DialogButtonRole::Reject)];
    VStack::new((
        Button::new("Close file", move || open.set(true)),
        AlertDialog::new(
            "Unsaved changes",
            "Save Notes.txt?",
            buttons,
            open.binding(),
        ),
    ))
    .into_any()
}

fn menu(cx: &mut Cx) -> AnyView {
    let open = cx.state(false);
    Button::new("Edit", move || open.set(true))
        .dropdown_menu(open.binding(), vec![MenuChoice::action("Cut", || {})])
        .into_any()
}

fn tooltip(cx: &mut Cx) -> AnyView {
    Toggle::new("Bold", cx.state(false).binding())
        .tooltip("Make the selection bold")
        .into_any()
}
