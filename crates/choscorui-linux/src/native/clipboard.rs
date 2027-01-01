use super::transfer::{self, Payload};
use super::{Display, Error};
use choscorui_core::{DragFormat, DragItem};
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

pub struct SystemClipboard {
    board: Board,
    _ui_thread: PhantomData<Rc<()>>,
}

enum Board {
    Display(Display),
    Temporary {
        payload: RefCell<Option<Payload>>,
        changes: Cell<u64>,
    },
}

impl SystemClipboard {
    pub(super) fn general(display: Display) -> Self {
        Self {
            board: Board::Display(display),
            _ui_thread: PhantomData,
        }
    }

    pub fn temporary() -> Self {
        Self {
            board: Board::Temporary {
                payload: RefCell::new(None),
                changes: Cell::new(0),
            },
            _ui_thread: PhantomData,
        }
    }

    pub fn write_text(&self, text: &str) -> Result<(), Error> {
        self.write(&[DragItem::Text(text.to_owned())])
    }

    pub fn write(&self, items: &[DragItem]) -> Result<(), Error> {
        let payload = transfer::encode(items)?;
        match &self.board {
            Board::Display(display) => display.set_selection(payload),
            Board::Temporary {
                payload: board,
                changes,
            } => {
                *board.borrow_mut() = Some(payload);
                changes.set(changes.get() + 1);
                Ok(())
            }
        }
    }

    pub fn formats(&self) -> Result<Vec<DragFormat>, Error> {
        Ok(match &self.board {
            Board::Display(display) => display.selection_formats(),
            Board::Temporary { payload, .. } => payload
                .borrow()
                .as_ref()
                .map(Payload::formats)
                .unwrap_or_default(),
        })
    }

    pub fn read(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, Error> {
        Ok(match &self.board {
            Board::Display(display) => display.read_selection(formats),
            Board::Temporary { payload, .. } => payload
                .borrow()
                .as_ref()
                .map(|payload| payload.read(formats))
                .unwrap_or_default(),
        })
    }

    pub fn changes(&self) -> u64 {
        match &self.board {
            Board::Display(display) => display.selection_changes(),
            Board::Temporary { changes, .. } => changes.get(),
        }
    }

    pub fn read_text(&self) -> Result<Option<String>, Error> {
        Ok(self
            .read(&[DragFormat::Text])?
            .into_iter()
            .find_map(|item| match item {
                DragItem::Text(text) => Some(text),
                _ => None,
            }))
    }
}
