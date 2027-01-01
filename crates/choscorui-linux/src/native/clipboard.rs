use super::transfer::{self, Payload};
use super::{Display, Error};
use choscorui_core::{DragFormat, DragItem};
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

pub struct SystemClipboard {
    board: Board,
    _ui_thread: PhantomData<Rc<()>>,
}

enum Board {
    Display(Display),
    Temporary(RefCell<Option<Payload>>),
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
            board: Board::Temporary(RefCell::new(None)),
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
            Board::Temporary(board) => {
                *board.borrow_mut() = Some(payload);
                Ok(())
            }
        }
    }

    pub fn formats(&self) -> Result<Vec<DragFormat>, Error> {
        Ok(match &self.board {
            Board::Display(display) => display.selection_formats(),
            Board::Temporary(board) => board
                .borrow()
                .as_ref()
                .map(Payload::formats)
                .unwrap_or_default(),
        })
    }

    pub fn read(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, Error> {
        Ok(match &self.board {
            Board::Display(display) => display.read_selection(formats),
            Board::Temporary(board) => board
                .borrow()
                .as_ref()
                .map(|payload| payload.read(formats))
                .unwrap_or_default(),
        })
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
