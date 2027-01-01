#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum Category {
    Static,
    Inputs,
    Selection,
    Range,
    Text,
    DateTime,
    Data,
    Containers,
    Navigation,
    Popups,
    Dialogs,
    Shell,
    Recipes,
    System,
}

impl Category {
    #[cfg(test)]
    pub const ALL: [Category; 14] = [
        Self::Static,
        Self::Inputs,
        Self::Selection,
        Self::Range,
        Self::Text,
        Self::DateTime,
        Self::Data,
        Self::Containers,
        Self::Navigation,
        Self::Popups,
        Self::Dialogs,
        Self::Shell,
        Self::Recipes,
        Self::System,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Inputs => "inputs",
            Self::Selection => "selection",
            Self::Range => "range",
            Self::Text => "text",
            Self::DateTime => "datetime",
            Self::Data => "data",
            Self::Containers => "containers",
            Self::Navigation => "navigation",
            Self::Popups => "popups",
            Self::Dialogs => "dialogs",
            Self::Shell => "shell",
            Self::Recipes => "recipes",
            Self::System => "system",
        }
    }
}

pub struct PageInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub category: Category,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageState {
    pub canvas_zoom: f64,
    pub dock: String,
}

impl Default for PageState {
    fn default() -> Self {
        Self {
            canvas_zoom: 1.0,
            dock: String::new(),
        }
    }
}
