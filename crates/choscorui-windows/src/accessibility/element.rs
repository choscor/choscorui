use super::{Model, Refusal, TextRange};
use crate::ffi::automation as id;
use crate::ffi::window::Hwnd;
use choscorui_core::{
    AccessibleNode, AccessibleTable, AccessibleTree, Rect, SemanticAction, SemanticEntry,
    SemanticRange, SemanticRelation, SemanticRole, semantic_text,
};
use std::ops::Range;
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct Element {
    model: Rc<Model>,
    node: Option<u64>,
}

impl std::fmt::Debug for Element {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Element").field(&self.node).finish()
    }
}

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.model, &other.model) && self.node == other.node
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Nothing,
    Bool(bool),
    Int(i32),
    Real(f64),
    Text(String),
    Element(Element),
    Elements(Vec<Element>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    Parent,
    Next,
    Previous,
    First,
    Last,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Pattern {
    Invoke,
    Toggle,
    ExpandCollapse,
    SelectionItem,
    Selection,
    RangeValue,
    Value,
    Grid,
    GridItem,
    Table,
    TableItem,
    Text,
}

fn control_type(role: SemanticRole) -> i32 {
    match role {
        SemanticRole::Button | SemanticRole::Switch => id::UIA_ButtonControlTypeId,
        SemanticRole::Checkbox => id::UIA_CheckBoxControlTypeId,
        SemanticRole::RadioButton => id::UIA_RadioButtonControlTypeId,
        SemanticRole::TextField | SemanticRole::PasswordField | SemanticRole::SearchField => {
            id::UIA_EditControlTypeId
        }
        SemanticRole::StaticText => id::UIA_TextControlTypeId,
        SemanticRole::List => id::UIA_ListControlTypeId,
        SemanticRole::ListItem => id::UIA_ListItemControlTypeId,
        SemanticRole::Slider => id::UIA_SliderControlTypeId,
        SemanticRole::SpinButton => id::UIA_SpinnerControlTypeId,
        SemanticRole::ProgressIndicator => id::UIA_ProgressBarControlTypeId,
        SemanticRole::Tab => id::UIA_TabItemControlTypeId,
        SemanticRole::TabList => id::UIA_TabControlTypeId,
        SemanticRole::Table => id::UIA_DataGridControlTypeId,
        SemanticRole::Row | SemanticRole::Cell => id::UIA_DataItemControlTypeId,
        SemanticRole::ColumnHeader => id::UIA_HeaderItemControlTypeId,
        SemanticRole::Tree => id::UIA_TreeControlTypeId,
        SemanticRole::TreeItem => id::UIA_TreeItemControlTypeId,
        SemanticRole::Menu => id::UIA_MenuControlTypeId,
        SemanticRole::MenuBar => id::UIA_MenuBarControlTypeId,
        SemanticRole::MenuItem | SemanticRole::MenuBarItem => id::UIA_MenuItemControlTypeId,
        SemanticRole::ComboBox | SemanticRole::PopUpButton => id::UIA_ComboBoxControlTypeId,
        SemanticRole::Tooltip => id::UIA_ToolTipControlTypeId,
        SemanticRole::Toolbar => id::UIA_ToolBarControlTypeId,
        SemanticRole::StatusBar => id::UIA_StatusBarControlTypeId,
        SemanticRole::Image => id::UIA_ImageControlTypeId,
        SemanticRole::Link => id::UIA_HyperlinkControlTypeId,
        SemanticRole::ScrollBar => id::UIA_ScrollBarControlTypeId,
        SemanticRole::Group | SemanticRole::RadioGroup => id::UIA_GroupControlTypeId,
        SemanticRole::Application
        | SemanticRole::Window
        | SemanticRole::ScrollArea
        | SemanticRole::TabPanel
        | SemanticRole::Dialog => id::UIA_PaneControlTypeId,
    }
}

fn aria_role(role: SemanticRole) -> Option<&'static str> {
    match role {
        SemanticRole::SearchField => Some("searchbox"),
        SemanticRole::Switch => Some("switch"),
        SemanticRole::RadioGroup => Some("radiogroup"),
        SemanticRole::TabPanel => Some("tabpanel"),
        _ => None,
    }
}

fn holds_selection(role: SemanticRole) -> bool {
    matches!(
        role,
        SemanticRole::List
            | SemanticRole::Tree
            | SemanticRole::Table
            | SemanticRole::TabList
            | SemanticRole::RadioGroup
    )
}

pub(super) fn is_selected(entry: &SemanticEntry) -> Option<bool> {
    let state = &entry.node.state;
    match entry.node.role {
        SemanticRole::RadioButton => state.selected.or(state.checked),
        _ => state.selected,
    }
}

fn is_toggled(entry: &SemanticEntry) -> Option<bool> {
    let choice = entry.node.role == SemanticRole::RadioButton;
    entry.node.state.checked.filter(|_| !choice)
}

fn can_expand(entry: &SemanticEntry) -> bool {
    let node = &entry.node;
    let opens = matches!(
        node.role,
        SemanticRole::ComboBox | SemanticRole::PopUpButton | SemanticRole::MenuBarItem
    );
    opens || node.state.expanded.is_some() || node.actions.contains(&SemanticAction::Expand)
}

fn has_value(entry: &SemanticEntry) -> bool {
    entry.node.state.range.is_none() && (entry.node.text.is_some() || entry.node.value.is_some())
}

fn is_read_only(entry: &SemanticEntry) -> bool {
    let node = &entry.node;
    node.state.read_only || !node.actions.contains(&SemanticAction::SetValue)
}

fn toggle_state(entry: &SemanticEntry) -> Value {
    is_toggled(entry).map_or(Value::Nothing, |on| Value::Int(i32::from(on)))
}

fn expand_state(entry: &SemanticEntry) -> Value {
    if can_expand(entry) {
        Value::Int(i32::from(entry.node.state.expanded == Some(true)))
    } else {
        Value::Nothing
    }
}

pub(super) fn observed(entry: &SemanticEntry) -> [(i32, Value); 11] {
    let node = &entry.node;
    let range = node.state.range;
    let value = match &node.value {
        Some(value) if has_value(entry) => Value::Text(value.clone()),
        _ => Value::Nothing,
    };
    [
        (id::UIA_NamePropertyId, Value::Text(node.name.clone())),
        (
            id::UIA_HelpTextPropertyId,
            Value::Text(node.description.clone()),
        ),
        (
            id::UIA_ControlTypePropertyId,
            Value::Int(control_type(node.role)),
        ),
        (
            id::UIA_IsEnabledPropertyId,
            Value::Bool(!node.state.disabled),
        ),
        (
            id::UIA_IsDataValidForFormPropertyId,
            Value::Bool(!node.state.invalid),
        ),
        (id::UIA_ValueValuePropertyId, value),
        (
            id::UIA_ValueIsReadOnlyPropertyId,
            Value::Bool(is_read_only(entry)),
        ),
        (
            id::UIA_RangeValueValuePropertyId,
            range.map_or(Value::Nothing, |range| Value::Real(range.value)),
        ),
        (id::UIA_ToggleToggleStatePropertyId, toggle_state(entry)),
        (
            id::UIA_ExpandCollapseExpandCollapseStatePropertyId,
            expand_state(entry),
        ),
        (
            id::UIA_SelectionItemIsSelectedPropertyId,
            is_selected(entry).map_or(Value::Nothing, Value::Bool),
        ),
    ]
}

fn is_focusable(entry: &SemanticEntry) -> bool {
    let takes = |action: &SemanticAction| {
        matches!(
            action,
            SemanticAction::Activate | SemanticAction::Focus | SemanticAction::SetValue
        )
    };
    entry.focused || entry.node.actions.iter().any(takes)
}

fn grid_place(tree: &AccessibleTree, cell: u64) -> Option<(u64, [i32; 2])> {
    let row = tree.node(cell)?.parent?;
    let row_node = tree.node(row)?;
    let table = row_node.parent?;
    let table_node = tree.node(table)?;
    if row_node.entry.node.role != SemanticRole::Row
        || table_node.entry.node.role != SemanticRole::Table
    {
        return None;
    }
    let number = AccessibleTable::new(tree, table_node).row_number(row)?;
    let column = row_node.children.iter().position(|child| *child == cell)?;
    Some((table, [number, column].map(count)))
}

fn count(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

impl Element {
    pub(super) fn new(model: &Rc<Model>, node: Option<u64>) -> Self {
        Self {
            model: Rc::clone(model),
            node,
        }
    }

    fn sibling(&self, node: u64) -> Self {
        Self::new(&self.model, Some(node))
    }

    fn siblings(&self, nodes: impl IntoIterator<Item = u64>) -> Vec<Self> {
        nodes.into_iter().map(|node| self.sibling(node)).collect()
    }

    pub(crate) fn is_root(&self) -> bool {
        self.node.is_none()
    }

    pub(crate) fn root(&self) -> Self {
        Self::new(&self.model, None)
    }

    pub(crate) fn hwnd(&self) -> Option<Hwnd> {
        self.model.hwnd()
    }

    fn read<T>(
        &self,
        read: impl FnOnce(&AccessibleTree, &AccessibleNode) -> T,
    ) -> Result<T, Refusal> {
        let tree = self.model.tree.borrow();
        let node = self.node.and_then(|node| tree.node(node));
        let node = node.filter(|_| self.model.shared().is_some());
        Ok(read(&tree, node.ok_or(Refusal::Gone)?))
    }

    pub(crate) fn property(&self, property: i32) -> Result<Value, Refusal> {
        if self.is_root() {
            return Ok(Value::Nothing);
        }
        self.read(|tree, node| self.value_of(tree, node, property))
    }

    fn value_of(&self, tree: &AccessibleTree, node: &AccessibleNode, property: i32) -> Value {
        let entry = &node.entry;
        let semantic = &entry.node;
        let related = |kind: fn(SemanticRelation) -> Option<choscorui_core::NodeId>| {
            let targets = semantic.relations.iter().filter_map(|found| kind(*found));
            self.siblings(targets.filter_map(|target| tree.identity(target)))
        };
        let list = |found: Vec<Self>| {
            if found.is_empty() {
                Value::Nothing
            } else {
                Value::Elements(found)
            }
        };
        match property {
            id::UIA_FrameworkIdPropertyId => Value::Text("ChoscorUI".to_owned()),
            id::UIA_HasKeyboardFocusPropertyId => Value::Bool(entry.focused),
            id::UIA_IsKeyboardFocusablePropertyId => Value::Bool(is_focusable(entry)),
            id::UIA_IsControlElementPropertyId | id::UIA_IsContentElementPropertyId => {
                Value::Bool(!semantic.state.hidden)
            }
            id::UIA_IsPasswordPropertyId => {
                Value::Bool(semantic.role == SemanticRole::PasswordField)
            }
            id::UIA_IsOffscreenPropertyId => Value::Bool(self.is_off_screen(entry)),
            id::UIA_IsDialogPropertyId => Value::Bool(semantic.role == SemanticRole::Dialog),
            id::UIA_AriaRolePropertyId => {
                aria_role(semantic.role).map_or(Value::Nothing, |role| Value::Text(role.to_owned()))
            }
            id::UIA_LabeledByPropertyId => related(|relation| match relation {
                SemanticRelation::LabelledBy(target) => Some(target),
                _ => None,
            })
            .pop()
            .map_or(Value::Nothing, Value::Element),
            id::UIA_DescribedByPropertyId => list(related(|relation| match relation {
                SemanticRelation::DescribedBy(target) => Some(target),
                _ => None,
            })),
            id::UIA_ControllerForPropertyId => list(related(|relation| match relation {
                SemanticRelation::Controls(target) => Some(target),
                _ => None,
            })),
            id::UIA_PositionInSetPropertyId => entry
                .item_index
                .map_or(Value::Nothing, |index| Value::Int(count(index + 1))),
            id::UIA_SizeOfSetPropertyId => node
                .parent
                .filter(|_| entry.item_index.is_some())
                .and_then(|parent| tree.node(parent)?.entry.collection)
                .map_or(Value::Nothing, |list| Value::Int(count(list.item_count))),
            _ => observed(entry)
                .into_iter()
                .find(|(known, _)| *known == property)
                .map_or(Value::Nothing, |(_, value)| value),
        }
    }

    fn is_off_screen(&self, entry: &SemanticEntry) -> bool {
        let window = self.model.shared();
        let seen = window
            .is_some_and(|window| window.visible.get() && window.bounds().intersects(entry.bounds));
        entry.node.state.hidden || !seen
    }

    pub(crate) fn has(&self, pattern: Pattern) -> bool {
        self.read(|tree, node| {
            let entry = &node.entry;
            let semantic = &entry.node;
            let in_grid = || {
                self.node
                    .is_some_and(|cell| grid_place(tree, cell).is_some())
            };
            match pattern {
                Pattern::Invoke => {
                    semantic.actions.contains(&SemanticAction::Activate)
                        && is_toggled(entry).is_none()
                        && is_selected(entry).is_none()
                }
                Pattern::Toggle => is_toggled(entry).is_some(),
                Pattern::ExpandCollapse => can_expand(entry),
                Pattern::SelectionItem => is_selected(entry).is_some(),
                Pattern::Selection => holds_selection(semantic.role),
                Pattern::RangeValue => semantic.state.range.is_some(),
                Pattern::Value => has_value(entry),
                Pattern::Grid | Pattern::Table => semantic.role == SemanticRole::Table,
                Pattern::GridItem | Pattern::TableItem => in_grid(),
                Pattern::Text => semantic.text.is_some(),
            }
        })
        .unwrap_or(false)
    }

    pub(crate) fn step(&self, step: Step) -> Result<Option<Self>, Refusal> {
        if self.model.shared().is_none() {
            return Err(Refusal::Gone);
        }
        let tree = self.model.tree.borrow();
        let found = match (step, self.node) {
            (Step::First, node) => tree.children(node).first().copied(),
            (Step::Last, node) => tree.children(node).last().copied(),
            (_, None) => None,
            (_, Some(node)) => {
                let parent = tree.node(node).ok_or(Refusal::Gone)?.parent;
                if step == Step::Parent {
                    return Ok(Some(Self::new(&self.model, parent)));
                }
                let level = tree.children(parent);
                let place = level.iter().position(|known| *known == node);
                let place = place.and_then(|place| match step {
                    Step::Next => place.checked_add(1),
                    _ => place.checked_sub(1),
                });
                place.and_then(|place| level.get(place).copied())
            }
        };
        Ok(found.map(|node| self.sibling(node)))
    }

    pub(crate) fn runtime_id(&self) -> Option<[i32; 2]> {
        let node = self.node?;
        Some([node as i32, (node >> 32) as i32])
    }

    pub(crate) fn bounds(&self) -> Result<[f64; 4], Refusal> {
        if self.is_root() {
            return Ok([0.0; 4]);
        }
        let bounds: Rect = self.read(|_, node| node.entry.bounds)?;
        self.model.on_screen(bounds).ok_or(Refusal::Gone)
    }

    pub(crate) fn at(&self, x: f64, y: f64) -> Option<Self> {
        let point = self.model.in_window(x, y)?;
        let found = self.model.tree.borrow().deepest(None, point);
        found.map(|node| self.sibling(node))
    }

    pub(crate) fn focused(&self) -> Option<Self> {
        let focused = self.model.tree.borrow().focused;
        focused.map(|node| self.sibling(node))
    }

    fn act(&self, action: SemanticAction, value: Option<String>) -> Result<(), Refusal> {
        let node = self.node.ok_or(Refusal::Invalid)?;
        self.model.request(node, action, value)
    }

    fn act_first(&self, actions: &[SemanticAction]) -> Result<(), Refusal> {
        let known = self.read(|_, node| node.entry.node.actions.clone())?;
        let action = actions.iter().find(|action| known.contains(action));
        self.act(*action.ok_or(Refusal::Invalid)?, None)
    }

    pub(crate) fn focus(&self) -> Result<(), Refusal> {
        if self.is_root() {
            return Ok(());
        }
        self.act(SemanticAction::Focus, None)
    }

    pub(crate) fn activate(&self) -> Result<(), Refusal> {
        self.act(SemanticAction::Activate, None)
    }

    pub(crate) fn show_menu(&self) -> Result<(), Refusal> {
        self.act(SemanticAction::ShowMenu, None)
    }

    pub(crate) fn set_expanded(&self, expanded: bool) -> Result<(), Refusal> {
        if self.read(|_, node| node.entry.node.state.expanded == Some(expanded))? {
            return Ok(());
        }
        self.act_first(&if expanded {
            [
                SemanticAction::Expand,
                SemanticAction::ShowMenu,
                SemanticAction::Activate,
            ]
        } else {
            [
                SemanticAction::Collapse,
                SemanticAction::Dismiss,
                SemanticAction::Activate,
            ]
        })
    }

    pub(crate) fn set_value(&self, value: String) -> Result<(), Refusal> {
        if self.read(|_, node| node.entry.node.state.read_only)? {
            return Err(Refusal::Invalid);
        }
        self.act(SemanticAction::SetValue, Some(value))
    }

    pub(crate) fn value(&self) -> Result<String, Refusal> {
        self.read(|_, node| node.entry.node.value.clone().unwrap_or_default())
    }

    pub(crate) fn is_read_only(&self) -> Result<bool, Refusal> {
        self.read(|_, node| is_read_only(&node.entry))
    }

    pub(crate) fn range(&self) -> Result<SemanticRange, Refusal> {
        self.read(|_, node| node.entry.node.state.range)?
            .ok_or(Refusal::Invalid)
    }

    pub(crate) fn is_toggled(&self) -> Result<bool, Refusal> {
        self.read(|_, node| is_toggled(&node.entry) == Some(true))
    }

    pub(crate) fn is_expanded(&self) -> Result<bool, Refusal> {
        self.read(|_, node| node.entry.node.state.expanded == Some(true))
    }

    pub(crate) fn is_selected(&self) -> Result<bool, Refusal> {
        self.read(|_, node| is_selected(&node.entry) == Some(true))
    }

    pub(crate) fn select(&self) -> Result<(), Refusal> {
        if self.is_selected()? {
            return Ok(());
        }
        self.activate()
    }

    pub(crate) fn selection_container(&self) -> Result<Option<Self>, Refusal> {
        self.read(|tree, node| {
            let mut parent = node.parent;
            while let Some(above) = parent.and_then(|parent| tree.node(parent)) {
                if holds_selection(above.entry.node.role) {
                    return parent.map(|parent| self.sibling(parent));
                }
                parent = above.parent;
            }
            None
        })
    }

    pub(crate) fn selection(&self) -> Result<Vec<Self>, Refusal> {
        self.read(|tree, node| {
            let chosen = node.children.iter().copied().filter(|child| {
                let child = tree.node(*child);
                child.is_some_and(|child| is_selected(&child.entry) == Some(true))
            });
            self.siblings(chosen)
        })
    }

    pub(crate) fn grid_size(&self) -> Result<[i32; 2], Refusal> {
        self.read(|tree, node| {
            let table = AccessibleTable::new(tree, node);
            [table.row_count(), table.columns].map(count)
        })
    }

    pub(crate) fn grid_cell(&self, row: i32, column: i32) -> Result<Option<Self>, Refusal> {
        let [rows, columns] = self.grid_size()?;
        if !(0..rows).contains(&row) || !(0..columns).contains(&column) {
            return Err(Refusal::Invalid);
        }
        self.read(|tree, node| {
            let table = AccessibleTable::new(tree, node);
            let cell = table.cell(row as usize, column as usize);
            cell.map(|cell| self.sibling(cell))
        })
    }

    pub(crate) fn grid_place(&self) -> Result<(Self, [i32; 2]), Refusal> {
        let tree = self.model.tree.borrow();
        let place = self.node.and_then(|cell| grid_place(&tree, cell));
        let (table, place) = place.ok_or(Refusal::Gone)?;
        Ok((self.sibling(table), place))
    }

    pub(crate) fn column_headers(&self) -> Result<Vec<Self>, Refusal> {
        self.read(|tree, node| {
            let table = AccessibleTable::new(tree, node);
            self.siblings(table.headers.iter().copied())
        })
    }

    pub(super) fn text(&self) -> Result<String, Refusal> {
        self.read(|_, node| {
            let text = semantic_text::content(&node.entry);
            text.unwrap_or_default().to_owned()
        })
    }

    pub(crate) fn whole_text(&self) -> Result<TextRange, Refusal> {
        let length = semantic_text::char_count(&self.text()?);
        Ok(TextRange::new(self.clone(), 0..length))
    }

    pub(crate) fn selected_text(&self) -> Result<TextRange, Refusal> {
        let selection: Option<Range<usize>> =
            self.read(|_, node| semantic_text::selection(&node.entry))?;
        Ok(TextRange::new(self.clone(), selection.unwrap_or(0..0)))
    }
}
