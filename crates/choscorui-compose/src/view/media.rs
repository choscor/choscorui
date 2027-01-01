use super::animate::{Next, Ticker};
use super::host::{Cx, Inner};
use super::state::{IntoLive, State};
use choscorui_core::{MediaPlayer, MediaSource, MediaStatus, NativeContent};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const PLAYING_SECONDS: f64 = 0.1;
const PAUSED_SECONDS: f64 = 0.25;

#[derive(Clone, Copy)]
struct Wanted {
    playing: bool,
    volume: f64,
    muted: bool,
    rate: f64,
    repeats: bool,
}

struct Parts {
    player: RefCell<Option<Rc<dyn MediaPlayer>>>,
    status: State<MediaStatus>,
    loaded: State<u64>,
    turn: State<u64>,
    wanted: Cell<Wanted>,
    controls: Cell<bool>,
}

#[derive(Clone)]
pub struct Media(Rc<Parts>);

impl Parts {
    fn player(&self) -> Option<Rc<dyn MediaPlayer>> {
        self.player.borrow().clone()
    }

    fn seen(&self) -> MediaStatus {
        self.status.get_untracked().unwrap_or_default()
    }

    fn close(&self) {
        if let Some(player) = self.player.borrow_mut().take() {
            player.pause();
        }
    }

    fn open(&self, player: Result<Rc<dyn MediaPlayer>, String>) {
        self.close();
        let status = match player {
            Ok(player) => {
                let wanted = self.wanted.get();
                player.set_volume(wanted.volume);
                player.set_muted(wanted.muted);
                player.set_rate(wanted.rate);
                if wanted.playing {
                    player.play();
                }
                *self.player.borrow_mut() = Some(player);
                MediaStatus::default()
            }
            Err(error) => MediaStatus {
                error: Some(error),
                ..MediaStatus::default()
            },
        };
        self.status.set(status);
        self.loaded.update(|loaded| *loaded += 1);
        self.follow();
    }

    fn follow(&self) {
        self.turn.update(|turn| *turn += 1);
    }

    fn change(&self, change: impl FnOnce(&mut Wanted), apply: impl FnOnce(&dyn MediaPlayer)) {
        let mut wanted = self.wanted.get();
        change(&mut wanted);
        self.wanted.set(wanted);
        if let Some(player) = self.player() {
            apply(&*player);
        }
        self.follow();
    }
}

impl Ticker for Parts {
    fn tick(&self, inner: &mut Inner) -> Next {
        let Some(player) = self.player() else {
            return Next::Done;
        };
        let status = player.status();
        if status.ended && self.wanted.get().repeats {
            player.seek(0.0);
            player.play();
        }
        let wait = if status.playing || (!status.ready && status.error.is_none()) {
            Some(PLAYING_SECONDS)
        } else {
            self.controls.get().then_some(PAUSED_SECONDS)
        };
        if self.seen() != status {
            self.status.set(status);
        }
        wait.map_or(Next::Done, |wait| Next::At(inner.time + wait))
    }
}

impl Media {
    pub fn status(&self) -> MediaStatus {
        self.0.status.get()
    }

    pub fn play(&self) {
        let ended = self.0.seen().ended;
        self.0.change(
            |wanted| wanted.playing = true,
            |player| {
                if ended {
                    player.seek(0.0);
                }
                player.play();
            },
        );
    }

    pub fn pause(&self) {
        self.0
            .change(|wanted| wanted.playing = false, |player| player.pause());
    }

    pub fn toggle(&self) {
        if self.0.seen().playing {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn seek(&self, seconds: f64) {
        let end = self.0.seen().duration.unwrap_or(f64::MAX);
        if seconds.is_finite() {
            self.0.change(
                |_| (),
                |player| player.seek(seconds.clamp(0.0, end.max(0.0))),
            );
        }
    }

    pub fn set_volume(&self, volume: f64) {
        if volume.is_finite() {
            let volume = volume.clamp(0.0, 1.0);
            self.0.change(
                |wanted| wanted.volume = volume,
                |player| player.set_volume(volume),
            );
        }
    }

    pub fn set_muted(&self, muted: bool) {
        self.0.change(
            |wanted| wanted.muted = muted,
            |player| player.set_muted(muted),
        );
    }

    pub fn set_rate(&self, rate: f64) {
        if rate.is_finite() && rate > 0.0 {
            self.0
                .change(|wanted| wanted.rate = rate, |player| player.set_rate(rate));
        }
    }

    pub fn set_repeats(&self, repeats: bool) {
        self.0.change(|wanted| wanted.repeats = repeats, |_| ());
    }

    pub(super) fn picture(&self, controls: bool) -> Option<NativeContent> {
        let _ = self.0.loaded.get();
        self.0.controls.set(controls);
        self.0.player()?.picture(controls)
    }
}

impl Cx<'_> {
    pub fn media<M>(&mut self, source: impl IntoLive<MediaSource, M>) -> Media {
        let parts = Rc::new(Parts {
            player: RefCell::default(),
            status: self.state(MediaStatus::default()),
            loaded: self.state(0),
            turn: self.state(0),
            wanted: Cell::new(Wanted {
                playing: false,
                volume: 1.0,
                muted: false,
                rate: 1.0,
                repeats: false,
            }),
            controls: Cell::new(false),
        });
        let (services, log) = (self.env().services().clone(), self.env().log().clone());
        let opened = parts.clone();
        self.bind(source.into_live(), move |_, source| {
            let player = services.media_player(&source).map_err(|error| {
                log.warn(
                    "choscorui.media",
                    &format!("a media source did not open: {error}"),
                );
                error.to_string()
            });
            opened.open(player);
        });
        let (turn, ticker) = (parts.turn, parts.clone());
        self.react(move |inner| {
            let _ = turn.get();
            let ticker: Rc<dyn Ticker> = ticker.clone();
            inner.tick_from(&ticker, Next::Frame);
        });
        let (scope, closed) = (self.scope, parts.clone());
        self.inner
            .on_dispose(scope, Box::new(move |_: &mut Inner| closed.close()));
        Media(parts)
    }
}
