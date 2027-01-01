use crate::desktop::{existing_file_url, ns_url};
use crate::ffi::appkit::INIT_WITH_FRAME;
use crate::ffi::foundation::string;
use crate::ffi::geometry::NSRect;
use crate::ffi::media::{
    AVPlayer, AVPlayerView, CMTime, ERROR_TEXT, ITEM_DURATION, ITEM_ERROR, ITEM_READY, ITEM_SIZE,
    ITEM_STATUS, PLAYER_CONTROLS_INLINE, PLAYER_CONTROLS_NONE, PLAYER_ITEM, PLAYER_PAUSE,
    PLAYER_PLAY, PLAYER_RATE, PLAYER_SEEK, PLAYER_TIME, PLAYER_WITH_URL, SET_CONTROLS_STYLE,
    SET_DEFAULT_RATE, SET_PLAYER, SET_PLAYER_MUTED, SET_PLAYER_RATE, SET_PLAYER_VOLUME,
};
use crate::ffi::retained::{Retained, alloc};
use crate::native_view::AppKitView;
use crate::{DesktopError, Pool};
use choscorui_core::{MediaPlayer, MediaSource, MediaStatus, NativeContent, Size};
use std::rc::Rc;

const END_SLACK: f64 = 0.05;

struct NativePlayer(Retained<AVPlayer>);

pub fn media_player(source: &MediaSource) -> Result<Rc<dyn MediaPlayer>, DesktopError> {
    let _pool = Pool::new()?;
    let url = match source {
        MediaSource::File(path) => existing_file_url(path)?,
        MediaSource::Url(url) => ns_url(url)?,
    };
    let player = PLAYER_WITH_URL
        .class_send((&url,))?
        .ok_or(DesktopError::AppKitUnavailable)?;
    Ok(Rc::new(NativePlayer(player)))
}

fn picture(player: &NativePlayer, controls: bool) -> Option<NativeContent> {
    let _pool = Pool::new().ok()?;
    let view = INIT_WITH_FRAME.init(alloc::<AVPlayerView>().ok()?, (NSRect::default(),))?;
    SET_PLAYER.send(&view, (Some(&player.0),));
    let style = if controls {
        PLAYER_CONTROLS_INLINE
    } else {
        PLAYER_CONTROLS_NONE
    };
    SET_CONTROLS_STYLE.send(&view, (style,));
    Some(NativeContent::new(AppKitView::new(view.into_super())))
}

impl MediaPlayer for NativePlayer {
    fn status(&self) -> MediaStatus {
        let _pool = Pool::new();
        let mut status = MediaStatus {
            playing: PLAYER_RATE.send(&self.0, ()) != 0.0,
            position: PLAYER_TIME.send(&self.0, ()).seconds().unwrap_or(0.0),
            ..MediaStatus::default()
        };
        if let Some(item) = PLAYER_ITEM.send(&self.0, ()) {
            status.ready = ITEM_STATUS.send(item, ()) == ITEM_READY;
            status.duration = ITEM_DURATION.send(item, ()).seconds();
            let size = ITEM_SIZE.send(item, ());
            status.size =
                (size.width > 0.0 && size.height > 0.0).then(|| Size::new(size.width, size.height));
            status.error = ITEM_ERROR
                .send(item, ())
                .and_then(|error| ERROR_TEXT.send(&error, ()))
                .and_then(|text| string(&text));
        }
        status.ended = !status.playing
            && status
                .duration
                .is_some_and(|end| end > 0.0 && status.position >= end - END_SLACK);
        status
    }

    fn play(&self) {
        PLAYER_PLAY.send(&self.0, ());
    }

    fn pause(&self) {
        PLAYER_PAUSE.send(&self.0, ());
    }

    fn seek(&self, seconds: f64) {
        PLAYER_SEEK.send(&self.0, (CMTime::from_seconds(seconds),));
    }

    fn set_volume(&self, volume: f64) {
        SET_PLAYER_VOLUME.send(&self.0, (volume as f32,));
    }

    fn set_muted(&self, muted: bool) {
        SET_PLAYER_MUTED.send(&self.0, (muted,));
    }

    fn set_rate(&self, rate: f64) {
        let rate = rate as f32;
        SET_DEFAULT_RATE.send(&self.0, (rate,));
        if PLAYER_RATE.send(&self.0, ()) != 0.0 {
            SET_PLAYER_RATE.send(&self.0, (rate,));
        }
    }

    fn picture(&self, controls: bool) -> Option<NativeContent> {
        picture(self, controls)
    }
}
