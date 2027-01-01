use crate::reactive::{Property, ReactiveError, Runtime};
use std::any::Any;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

struct Entry {
    generation: u32,
    value: Option<Box<dyn Any>>,
}

#[derive(Default)]
struct Slots {
    entries: Vec<Entry>,
    free: Vec<u32>,
    errors: Vec<ReactiveError>,
}

thread_local! {
    static SLOTS: RefCell<Slots> = RefCell::new(Slots::default());
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct SlotId {
    index: u32,
    generation: u32,
}

pub(crate) fn allocate(value: Box<dyn Any>) -> SlotId {
    SLOTS.with(|slots| {
        let mut slots = slots.borrow_mut();
        if let Some(index) = slots.free.pop() {
            let entry = &mut slots.entries[index as usize];
            entry.value = Some(value);
            SlotId {
                index,
                generation: entry.generation,
            }
        } else {
            let index = u32::try_from(slots.entries.len()).unwrap_or(u32::MAX);
            slots.entries.push(Entry {
                generation: 0,
                value: Some(value),
            });
            SlotId {
                index,
                generation: 0,
            }
        }
    })
}

pub(crate) fn free(slot: SlotId) {
    SLOTS.with(|slots| {
        let mut slots = slots.borrow_mut();
        if let Some(entry) = slots.entries.get_mut(slot.index as usize)
            && entry.generation == slot.generation
            && entry.value.is_some()
        {
            entry.value = None;
            entry.generation = entry.generation.wrapping_add(1);
            slots.free.push(slot.index);
        }
    });
}

fn read<T: Clone + 'static>(slot: SlotId) -> Result<T, ReactiveError> {
    SLOTS.with(|slots| {
        let slots = slots.borrow();
        slots
            .entries
            .get(slot.index as usize)
            .filter(|entry| entry.generation == slot.generation)
            .and_then(|entry| entry.value.as_ref())
            .and_then(|value| value.downcast_ref::<T>())
            .cloned()
            .ok_or(ReactiveError::Disposed)
    })
}

fn report(error: ReactiveError) {
    SLOTS.with(|slots| slots.borrow_mut().errors.push(error));
}

pub fn take_handle_errors() -> Vec<ReactiveError> {
    SLOTS.with(|slots| std::mem::take(&mut slots.borrow_mut().errors))
}

pub struct State<T> {
    slot: SlotId,
    _value: PhantomData<fn() -> T>,
}

impl<T> Clone for State<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for State<T> {}

impl<T> std::fmt::Debug for State<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State").field("slot", &self.slot).finish()
    }
}

impl<T> PartialEq for State<T> {
    fn eq(&self, other: &Self) -> bool {
        self.slot == other.slot
    }
}

impl<T: Clone + PartialEq + 'static> State<T> {
    pub(crate) fn new(property: Property<T>) -> Self {
        Self {
            slot: allocate(Box::new(property)),
            _value: PhantomData,
        }
    }

    pub(crate) fn slot(&self) -> SlotId {
        self.slot
    }

    fn property(&self) -> Result<Property<T>, ReactiveError> {
        read::<Property<T>>(self.slot)
    }

    pub fn try_get(&self) -> Result<T, ReactiveError> {
        self.property().map(|property| property.get())
    }

    pub fn get(&self) -> T
    where
        T: Default,
    {
        self.try_get().unwrap_or_else(|error| {
            report(error);
            T::default()
        })
    }

    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> Result<R, ReactiveError> {
        self.property().map(|property| property.with(read))
    }

    pub fn get_untracked(&self) -> Result<T, ReactiveError> {
        self.property().map(|property| property.get_untracked())
    }

    pub fn try_set(&self, value: T) -> Result<(), ReactiveError> {
        self.property().map(|property| property.set(value))
    }

    pub fn set(&self, value: T) {
        if let Err(error) = self.try_set(value) {
            report(error);
        }
    }

    pub fn update(&self, change: impl FnOnce(&mut T)) {
        match self.property() {
            Ok(property) => property.update(change),
            Err(error) => report(error),
        }
    }

    pub fn binding(&self) -> Binding<T> {
        Binding {
            source: BindingSource::State(*self),
        }
    }

    pub fn runtime(&self) -> Result<Runtime, ReactiveError> {
        self.property().map(|property| property.runtime().clone())
    }
}

pub struct Memo<T>(State<T>);

impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Memo<T> {}

impl<T> std::fmt::Debug for Memo<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Memo").field(&self.0).finish()
    }
}

impl<T: Clone + PartialEq + 'static> Memo<T> {
    pub(crate) fn new(property: Property<T>) -> Self {
        Self(State::new(property))
    }

    pub(crate) fn slot(&self) -> SlotId {
        self.0.slot
    }

    pub fn try_get(&self) -> Result<T, ReactiveError> {
        self.0.try_get()
    }

    pub fn get(&self) -> T
    where
        T: Default,
    {
        self.0.get()
    }

    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> Result<R, ReactiveError> {
        self.0.with(read)
    }
}

trait Source<T> {
    fn get(&self) -> Result<T, ReactiveError>;
    fn set(&self, value: T) -> Result<(), ReactiveError>;
}

struct Projection<S, U> {
    parent: Binding<S>,
    lens: Rc<dyn Fn(&mut S) -> &mut U>,
}

impl<S, U> Source<U> for Projection<S, U>
where
    S: Clone + PartialEq + 'static,
    U: Clone + PartialEq + 'static,
{
    fn get(&self) -> Result<U, ReactiveError> {
        let mut whole = self.parent.try_get()?;
        Ok((self.lens)(&mut whole).clone())
    }

    fn set(&self, value: U) -> Result<(), ReactiveError> {
        let mut whole = self.parent.try_get()?;
        *(self.lens)(&mut whole) = value;
        self.parent.try_set(whole)
    }
}

struct Custom<T> {
    get: Rc<dyn Fn() -> T>,
    set: Rc<dyn Fn(T)>,
}

impl<T> Source<T> for Custom<T> {
    fn get(&self) -> Result<T, ReactiveError> {
        Ok((self.get)())
    }

    fn set(&self, value: T) -> Result<(), ReactiveError> {
        (self.set)(value);
        Ok(())
    }
}

enum BindingSource<T> {
    State(State<T>),
    Slot(SlotId),
}

impl<T> Clone for BindingSource<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for BindingSource<T> {}

pub struct Binding<T> {
    source: BindingSource<T>,
}

impl<T> Clone for Binding<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Binding<T> {}

impl<T> std::fmt::Debug for Binding<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.source {
            BindingSource::State(state) => f.debug_tuple("Binding").field(&state).finish(),
            BindingSource::Slot(slot) => f.debug_tuple("Binding").field(&slot).finish(),
        }
    }
}

impl<T: Clone + PartialEq + 'static> Binding<T> {
    pub fn new(get: impl Fn() -> T + 'static, set: impl Fn(T) + 'static) -> Self {
        let source: Rc<dyn Source<T>> = Rc::new(Custom {
            get: Rc::new(get),
            set: Rc::new(set),
        });
        Self::owned(source)
    }

    fn owned(source: Rc<dyn Source<T>>) -> Self {
        let slot = allocate(Box::new(source));
        super::scope::own_slot(slot);
        Self {
            source: BindingSource::Slot(slot),
        }
    }

    pub fn try_get(&self) -> Result<T, ReactiveError> {
        match self.source {
            BindingSource::State(state) => state.try_get(),
            BindingSource::Slot(slot) => read::<Rc<dyn Source<T>>>(slot)?.get(),
        }
    }

    pub fn get(&self) -> T
    where
        T: Default,
    {
        self.try_get().unwrap_or_else(|error| {
            report(error);
            T::default()
        })
    }

    pub fn try_set(&self, value: T) -> Result<(), ReactiveError> {
        match self.source {
            BindingSource::State(state) => state.try_set(value),
            BindingSource::Slot(slot) => read::<Rc<dyn Source<T>>>(slot)?.set(value),
        }
    }

    pub fn set(&self, value: T) {
        if let Err(error) = self.try_set(value) {
            report(error);
        }
    }

    pub fn update(&self, change: impl FnOnce(&mut T)) {
        match self.try_get() {
            Ok(mut value) => {
                change(&mut value);
                self.set(value);
            }
            Err(error) => report(error),
        }
    }

    pub fn map<U>(self, lens: impl Fn(&mut T) -> &mut U + 'static) -> Binding<U>
    where
        U: Clone + PartialEq + 'static,
    {
        Binding::owned(Rc::new(Projection {
            parent: self,
            lens: Rc::new(lens),
        }))
    }
}

pub enum Live<T> {
    Value(T),
    Computed(Rc<dyn Fn() -> T>),
}

impl<T: Clone> Clone for Live<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Value(value) => Self::Value(value.clone()),
            Self::Computed(compute) => Self::Computed(compute.clone()),
        }
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Live<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Value(value) => f.debug_tuple("Value").field(value).finish(),
            Self::Computed(_) => f.write_str("Computed"),
        }
    }
}

impl<T: Clone + 'static> Live<T> {
    pub fn get(&self) -> T {
        match self {
            Self::Value(value) => value.clone(),
            Self::Computed(compute) => compute(),
        }
    }

    pub fn is_computed(&self) -> bool {
        matches!(self, Self::Computed(_))
    }

    pub fn map<U: 'static>(self, map: impl Fn(T) -> U + 'static) -> Live<U> {
        match self {
            Self::Value(value) => Live::Value(map(value)),
            Self::Computed(compute) => Live::Computed(Rc::new(move || map(compute()))),
        }
    }
}

pub struct Fixed;

pub struct Reading;

pub struct Handle;

pub trait IntoLive<T, M> {
    fn into_live(self) -> Live<T>;
}

impl<T, V: Into<T>> IntoLive<T, Fixed> for V {
    fn into_live(self) -> Live<T> {
        Live::Value(self.into())
    }
}

impl<T, R, F> IntoLive<T, Reading> for F
where
    F: Fn() -> R + 'static,
    R: Into<T>,
{
    fn into_live(self) -> Live<T> {
        Live::Computed(Rc::new(move || self().into()))
    }
}

impl<T> IntoLive<T, Handle> for Live<T> {
    fn into_live(self) -> Live<T> {
        self
    }
}

impl<T> IntoLive<T, Handle> for State<T>
where
    T: Clone + PartialEq + Default + 'static,
{
    fn into_live(self) -> Live<T> {
        Live::Computed(Rc::new(move || self.get()))
    }
}

impl<T> IntoLive<T, Handle> for Binding<T>
where
    T: Clone + PartialEq + Default + 'static,
{
    fn into_live(self) -> Live<T> {
        Live::Computed(Rc::new(move || self.get()))
    }
}

impl<T> IntoLive<T, Handle> for Memo<T>
where
    T: Clone + PartialEq + Default + 'static,
{
    fn into_live(self) -> Live<T> {
        Live::Computed(Rc::new(move || self.get()))
    }
}
