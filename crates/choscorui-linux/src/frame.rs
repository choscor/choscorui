#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameToken(u64);

impl FrameToken {
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameError {
    AlreadyPending(FrameToken),
    UnknownCallback(FrameToken),
    UnknownSerial(u32),
}

#[derive(Debug, Default)]
pub struct FrameScheduler {
    next: u64,
    pending: Option<FrameToken>,
}

impl FrameScheduler {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next: 1,
            pending: None,
        }
    }

    pub fn request(&mut self) -> Result<FrameToken, FrameError> {
        if let Some(token) = self.pending {
            return Err(FrameError::AlreadyPending(token));
        }
        let token = FrameToken(self.next);
        self.next = self.next.wrapping_add(1).max(1);
        self.pending = Some(token);
        Ok(token)
    }

    pub fn presented(&mut self, token: FrameToken) -> Result<(), FrameError> {
        if self.pending != Some(token) {
            return Err(FrameError::UnknownCallback(token));
        }
        self.pending = None;
        Ok(())
    }

    #[must_use]
    pub const fn is_pending(&self) -> bool {
        self.pending.is_some()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MscRequest {
    pub serial: u32,
    pub target_msc: u64,
}

#[derive(Debug, Default)]
pub struct PresentFrames {
    frames: FrameScheduler,
    pending: Option<(FrameToken, u32)>,
    msc: Option<u64>,
}

impl PresentFrames {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            frames: FrameScheduler::new(),
            pending: None,
            msc: None,
        }
    }

    pub fn request(&mut self) -> Result<MscRequest, FrameError> {
        let token = self.frames.request()?;
        let serial = (token.0 & u64::from(u32::MAX)) as u32;
        self.pending = Some((token, serial));
        Ok(MscRequest {
            serial,
            target_msc: self.msc.map_or(0, |msc| msc.wrapping_add(1)),
        })
    }

    pub fn complete(&mut self, serial: u32, msc: u64) -> Result<(), FrameError> {
        match self.pending {
            Some((token, pending)) if pending == serial => {
                self.frames.presented(token)?;
                self.pending = None;
                self.msc = Some(self.msc.map_or(msc, |latest| latest.max(msc)));
                Ok(())
            }
            _ => Err(FrameError::UnknownSerial(serial)),
        }
    }

    pub fn cancel(&mut self) {
        if let Some((token, _)) = self.pending.take() {
            let _ = self.frames.presented(token);
        }
    }

    #[must_use]
    pub const fn is_pending(&self) -> bool {
        self.pending.is_some()
    }
}
