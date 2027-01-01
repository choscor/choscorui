use super::transfer;
use super::types::Error;
use crate::ffi::clipboard::{Clipboard, sequence_number};
use crate::ffi::window::Hwnd;
use choscorui_core::{DragFormat, DragItem};

pub struct SystemClipboard {
    owner: Hwnd,
}

impl SystemClipboard {
    pub(super) fn new(owner: Hwnd) -> Self {
        Self { owner }
    }

    fn open(&self) -> Result<Clipboard, Error> {
        Clipboard::open(self.owner).ok_or(Error::ClipboardBusy)
    }

    pub fn write(&self, items: &[DragItem]) -> Result<(), Error> {
        let payload = transfer::encode(items)?;
        let clipboard = self.open()?;
        let written = clipboard.clear()
            && payload
                .iter()
                .all(|(kind, bytes)| clipboard.set(*kind, bytes));
        written.then_some(()).ok_or(Error::ClipboardBusy)
    }

    pub fn read(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, Error> {
        let clipboard = self.open()?;
        Ok(transfer::read(formats, |kind| {
            clipboard.has(kind).then(|| clipboard.get(kind)).flatten()
        }))
    }

    pub fn changes(&self) -> u64 {
        u64::from(sequence_number())
    }
}
