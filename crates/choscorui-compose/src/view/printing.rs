use super::host::{Cx, Inner, ViewHost};
use super::{AnyView, Env, ScrollView, View};
use crate::Runtime;
use choscorui_controls::TextMeasure;
use choscorui_core::{
    ColorScheme, DesignTokens, DisplayList, DisplayListError, LayoutStyle, NodeId, PageRules,
    PageSetup, PrintJob, Rect, ServiceError, Size, Transform,
};
use std::rc::Rc;

const SHORT_TEXT: f64 = 0.25;
const MEASURE_PASSES: usize = 6;

type Margin = Rc<dyn Fn(usize, usize) -> AnyView>;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum PageRule {
    #[default]
    Free,
    Whole,
    Break,
}

struct OnPaper;

impl Env {
    pub fn is_printing(&self) -> bool {
        self.value::<OnPaper>().is_some()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PrintError {
    InvalidPage,
    Drawing(DisplayListError),
    Service(ServiceError),
}

impl std::fmt::Display for PrintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidPage => f.write_str("the page margins leave no room for content"),
            Self::Drawing(error) => error.fmt(f),
            Self::Service(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for PrintError {}

impl From<DisplayListError> for PrintError {
    fn from(error: DisplayListError) -> Self {
        Self::Drawing(error)
    }
}

impl From<ServiceError> for PrintError {
    fn from(error: ServiceError) -> Self {
        Self::Service(error)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PageBreak;

impl View for PageBreak {
    fn mount(self, cx: &mut Cx) {
        let node = cx.node(LayoutStyle::default());
        cx.inner.data(node).page = PageRule::Break;
    }
}

#[derive(Clone)]
pub struct Printer {
    env: Env,
    runtime: Runtime,
    text: Rc<dyn TextMeasure>,
    tokens: DesignTokens,
    title: String,
    setup: PageSetup,
    header: Option<Margin>,
    footer: Option<Margin>,
}

impl Cx<'_> {
    pub fn printer(&self) -> Printer {
        let tokens = self.inner.themes.application();
        let mut env = self.env().clone();
        env.set_value(OnPaper);
        Printer {
            env,
            runtime: self.runtime().clone(),
            text: self.inner.text.clone(),
            tokens: match tokens.scheme {
                ColorScheme::Light => tokens,
                ColorScheme::Dark => DesignTokens::new(tokens.base, ColorScheme::Light),
            },
            title: String::new(),
            setup: PageSetup::default(),
            header: None,
            footer: None,
        }
    }
}

impl Printer {
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    #[must_use]
    pub fn page(mut self, setup: PageSetup) -> Self {
        self.setup = setup;
        self
    }

    #[must_use]
    pub fn header<V: View>(mut self, view: impl Fn(usize, usize) -> V + 'static) -> Self {
        self.header = Some(Rc::new(move |page, count| view(page, count).into_any()));
        self
    }

    #[must_use]
    pub fn footer<V: View>(mut self, view: impl Fn(usize, usize) -> V + 'static) -> Self {
        self.footer = Some(Rc::new(move |page, count| view(page, count).into_any()));
        self
    }

    pub fn job(&self, view: impl View) -> Result<PrintJob, PrintError> {
        let content = self.setup.content().ok_or(PrintError::InvalidPage)?;
        let mut host = self.host(content.size);
        host.mount(ScrollView::new(view).indicators(false));
        let end = fit(&mut host, content.size);
        let list = host.paint();
        let slices =
            rules(&host.inner, content.size.height).slices(&list, end, content.size.height);
        let mut pages = Vec::with_capacity(slices.len());
        for slice in &slices {
            let page = list.page(slice, &self.setup)?;
            if page.draws() {
                pages.push(page);
            }
        }
        if pages.is_empty() {
            pages.push(DisplayList::new());
        }
        let count = pages.len();
        let below = Rect::from_xywh(
            content.origin.x,
            content.max_y(),
            content.size.width,
            self.setup.margins.bottom,
        );
        let above = Rect::from_xywh(
            content.origin.x,
            0.0,
            content.size.width,
            self.setup.margins.top,
        );
        for (index, page) in pages.iter_mut().enumerate() {
            for (view, area) in [(&self.header, above), (&self.footer, below)] {
                if let Some(view) = view {
                    self.margin(page, view(index + 1, count), area)?;
                }
            }
        }
        Ok(PrintJob {
            title: self.title.clone(),
            size: self.setup.size,
            pages,
        })
    }

    pub fn pdf(&self, view: impl View) -> Result<Vec<u8>, PrintError> {
        Ok(self.env.services().pdf(&self.job(view)?)?)
    }

    pub fn print(&self, view: impl View) -> Result<bool, PrintError> {
        Ok(self.env.services().print(&self.job(view)?)?)
    }

    fn host(&self, size: Size) -> ViewHost {
        ViewHost::new(
            size,
            self.tokens,
            self.env.clone(),
            self.runtime.clone(),
            self.text.clone(),
        )
    }

    fn margin(&self, page: &mut DisplayList, view: AnyView, area: Rect) -> Result<(), PrintError> {
        let mut host = self.host(area.size);
        host.mount(view);
        page.push_transform(Transform::translate(area.origin.x, area.origin.y))?;
        page.append(&host.paint())?;
        page.pop_transform()?;
        Ok(())
    }
}

fn fit(host: &mut ViewHost, page: Size) -> f64 {
    let mut end = page.height;
    for _ in 0..MEASURE_PASSES {
        host.flush();
        host.layout();
        let tree = &host.inner.tree;
        let scroll = tree.children(tree.root()).and_then(<[NodeId]>::first);
        let content = scroll
            .and_then(|scroll| tree.children(*scroll))
            .and_then(<[NodeId]>::first)
            .and_then(|content| tree.bounds(*content));
        end = content.map_or(0.0, Rect::max_y);
        let wanted = end.max(page.height);
        if wanted == host.size().height {
            break;
        }
        host.resize(Size::new(page.width, wanted));
    }
    end
}

fn rules(inner: &Inner, page: f64) -> PageRules {
    let mut rules = PageRules::default();
    let mut waiting = vec![inner.tree.root()];
    while let Some(node) = waiting.pop() {
        if inner.tree.visible(node) != Some(true) {
            continue;
        }
        let Some(bounds) = inner.tree.bounds(node) else {
            continue;
        };
        let data = inner.nodes.get(&node);
        let children = inner.tree.children(node).unwrap_or_default();
        let whole = match data.map(|data| data.page).unwrap_or_default() {
            PageRule::Break => {
                rules.breaks.push(bounds.min_y());
                continue;
            }
            PageRule::Whole => true,
            PageRule::Free => {
                let text = data.is_some_and(|data| data.text);
                children.is_empty() && (!text || bounds.size.height <= page * SHORT_TEXT)
            }
        };
        if whole && bounds.size.height <= page {
            rules.whole.push(bounds.min_y()..bounds.max_y());
        } else {
            waiting.extend(children);
        }
    }
    rules
}
