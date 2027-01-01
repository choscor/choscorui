use crate::{Rect, SemanticCollection, SemanticNode, SemanticRole, SemanticState};

const ITEM_KEY: u64 = 1 << 48;

#[derive(Clone, Debug, PartialEq)]
pub struct SemanticPart {
    pub key: u64,
    pub parent: Option<usize>,
    pub bounds: Rect,
    pub node: SemanticNode,
    pub collection: Option<SemanticCollection>,
    pub item_index: Option<usize>,
}

impl SemanticPart {
    pub fn item(&mut self, index: usize) -> &mut Self {
        self.item_index = Some(index);
        self.key = ITEM_KEY | index as u64;
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SemanticParts {
    parts: Vec<SemanticPart>,
    focused: Option<usize>,
    collection: Option<SemanticCollection>,
}

impl SemanticParts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(
        &mut self,
        parent: Option<usize>,
        role: SemanticRole,
        name: &str,
        bounds: Rect,
    ) -> &mut SemanticPart {
        let key = self.parts.len();
        self.parts.push(SemanticPart {
            key: key as u64,
            parent: parent.filter(|parent| *parent < key),
            bounds,
            node: SemanticNode {
                role,
                name: name.to_owned(),
                description: String::new(),
                value: None,
                state: SemanticState::default(),
                relations: Vec::new(),
                actions: Vec::new(),
                text: None,
            },
            collection: None,
            item_index: None,
        });
        &mut self.parts[key]
    }

    pub fn set_focused(&mut self, position: Option<usize>) {
        self.focused = position.filter(|position| *position < self.parts.len());
    }

    pub fn focused(&self) -> Option<usize> {
        self.focused
    }

    pub fn set_collection(&mut self, collection: SemanticCollection) {
        self.collection = Some(collection);
    }

    pub fn collection(&self) -> Option<SemanticCollection> {
        self.collection
    }

    pub fn parts(&self) -> &[SemanticPart] {
        &self.parts
    }

    pub fn len(&self) -> usize {
        self.parts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn disable(&mut self) {
        for part in &mut self.parts {
            part.node.state.disabled = true;
            part.node.actions.clear();
        }
    }

    pub fn get(&self, key: u64) -> Option<&SemanticPart> {
        self.parts.iter().find(|part| part.key == key)
    }

    pub(crate) fn focused_key(&self) -> Option<u64> {
        self.focused
            .and_then(|position| self.parts.get(position))
            .map(|part| part.key)
    }
}
