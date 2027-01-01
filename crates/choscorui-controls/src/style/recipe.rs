use super::{ControlKind, ControlSize, ResolvedStyle, Slot, Variant, VisualState, default};
use choscorui_core::{DesignTokens, RecipeSet};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct StyleQuery {
    pub kind: ControlKind,
    pub slot: Slot,
    pub variant: Variant,
    pub size: ControlSize,
    pub state: VisualState,
}

impl StyleQuery {
    pub fn new(kind: ControlKind, slot: Slot) -> Self {
        Self {
            kind,
            slot,
            variant: Variant::default(),
            size: ControlSize::Default,
            state: VisualState::NONE,
        }
    }

    #[must_use]
    pub fn variant(mut self, variant: impl Into<Variant>) -> Self {
        self.variant = variant.into();
        self
    }

    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub fn state(mut self, state: VisualState) -> Self {
        self.state = state;
        self
    }

    #[must_use]
    pub fn slot(mut self, slot: Slot) -> Self {
        self.slot = slot;
        self
    }
}

pub trait Recipe {
    fn resolve(&self, query: &StyleQuery, tokens: &DesignTokens) -> Option<ResolvedStyle>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultRecipe;

impl Recipe for DefaultRecipe {
    fn resolve(&self, query: &StyleQuery, tokens: &DesignTokens) -> Option<ResolvedStyle> {
        Some(default::resolve(query, tokens))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StyleCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub entries: usize,
}

const CACHE_LIMIT: usize = 8192;

#[derive(Default)]
pub struct Styles {
    recipes: HashMap<(RecipeSet, ControlKind), Rc<dyn Recipe>>,
    cache: RefCell<HashMap<(u64, StyleQuery), ResolvedStyle>>,
    hits: Cell<u64>,
    misses: Cell<u64>,
}

impl Styles {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_recipe(&mut self, set: RecipeSet, kind: ControlKind, recipe: Rc<dyn Recipe>) {
        self.recipes.insert((set, kind), recipe);
        self.cache.borrow_mut().clear();
    }

    pub fn recipe(&self, set: RecipeSet, kind: ControlKind) -> Option<Rc<dyn Recipe>> {
        self.recipes.get(&(set, kind)).cloned()
    }

    pub fn copy_set(&mut self, from: RecipeSet, to: RecipeSet) {
        let copies: Vec<_> = self
            .recipes
            .iter()
            .filter(|((set, _), _)| *set == from)
            .map(|((_, kind), recipe)| (*kind, recipe.clone()))
            .collect();
        for (kind, recipe) in copies {
            self.recipes.insert((to, kind), recipe);
        }
        self.cache.borrow_mut().clear();
    }

    pub fn remove_set(&mut self, set: RecipeSet) {
        self.recipes.retain(|(candidate, _), _| *candidate != set);
        self.cache.borrow_mut().clear();
    }

    pub fn clear_cache(&self) {
        self.cache.borrow_mut().clear();
    }

    pub fn remove_recipe(&mut self, set: RecipeSet, kind: ControlKind) -> bool {
        self.cache.borrow_mut().clear();
        self.recipes.remove(&(set, kind)).is_some()
    }

    pub fn resolve(&self, tokens: &DesignTokens, query: StyleQuery) -> ResolvedStyle {
        self.resolve_keyed(tokens.fingerprint(), tokens, query)
    }

    pub fn resolve_keyed(
        &self,
        key: u64,
        tokens: &DesignTokens,
        query: StyleQuery,
    ) -> ResolvedStyle {
        if let Some(style) = self.cache.borrow().get(&(key, query)) {
            self.hits.set(self.hits.get() + 1);
            return style.clone();
        }
        self.misses.set(self.misses.get() + 1);
        let style = self.compute(tokens, &query);
        let mut cache = self.cache.borrow_mut();
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        cache.insert((key, query), style.clone());
        style
    }

    fn compute(&self, tokens: &DesignTokens, query: &StyleQuery) -> ResolvedStyle {
        let custom = [tokens.recipes, RecipeSet::DEFAULT]
            .into_iter()
            .filter_map(|set| self.recipes.get(&(set, query.kind)))
            .find_map(|recipe| recipe.resolve(query, tokens));
        custom.unwrap_or_else(|| default::resolve(query, tokens))
    }

    pub fn stats(&self) -> StyleCacheStats {
        StyleCacheStats {
            hits: self.hits.get(),
            misses: self.misses.get(),
            entries: self.cache.borrow().len(),
        }
    }
}

impl std::fmt::Debug for Styles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Styles")
            .field("recipes", &self.recipes.len())
            .field("stats", &self.stats())
            .finish()
    }
}
