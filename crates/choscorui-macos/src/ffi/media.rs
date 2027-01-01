use super::appkit::{NSResponder, NSView};
use super::class::{Obj, objc_class};
use super::encode::encode_as;
use super::foundation::{NSObject, NSString, NsUrl};
use super::geometry::NSSize;
use super::msg::{Autoreleased, messages};
use super::retained::Retained;
use super::sdk::{c_functions, ffi_struct, sdk_const};
use std::ffi::c_void;
use std::ptr::NonNull;

#[link(name = "AVKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

objc_class!(NSError: NSObject);
objc_class!(AVPlayer: NSObject);
objc_class!(AVPlayerItem: NSObject);
objc_class!(AVPlayerView: NSView: NSResponder: NSObject);

ffi_struct! {
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    #[repr(packed(4))]
    pub(crate) struct CMTime = CMTime {
        value: i64,
        timescale: i32,
        flags: u32,
        epoch: i64,
    }
}

encode_as!(CMTime, "{?=qiIq}");

sdk_const! {
    pub(crate) ITEM_READY: isize = 1, sdk = AVPlayerItemStatusReadyToPlay;
    pub(crate) PLAYER_CONTROLS_NONE: isize = 0, sdk = AVPlayerViewControlsStyleNone;
    pub(crate) PLAYER_CONTROLS_INLINE: isize = 1, sdk = AVPlayerViewControlsStyleInline;
    pub(crate) PINNED_TO_TOP: usize = 8, sdk = NSViewMinYMargin;
}

messages! {
    pub(crate) SET_CLIPS_TO_BOUNDS: instance NSView, c"setClipsToBounds:", (bool) -> ();

    pub(crate) PLAYER_WITH_URL: class AVPlayer, c"playerWithURL:",
        (&Obj<NsUrl>) -> Autoreleased<AVPlayer>;
    pub(crate) PLAYER_PLAY: instance AVPlayer, c"play", () -> ();
    pub(crate) PLAYER_PAUSE: instance AVPlayer, c"pause", () -> ();
    pub(crate) PLAYER_RATE: instance AVPlayer, c"rate", () -> f32;
    pub(crate) SET_PLAYER_RATE: instance AVPlayer, c"setRate:", (f32) -> ();
    pub(crate) SET_DEFAULT_RATE: instance AVPlayer, c"setDefaultRate:", (f32) -> ();
    pub(crate) SET_PLAYER_VOLUME: instance AVPlayer, c"setVolume:", (f32) -> ();
    pub(crate) SET_PLAYER_MUTED: instance AVPlayer, c"setMuted:", (bool) -> ();
    pub(crate) PLAYER_TIME: instance AVPlayer, c"currentTime", () -> CMTime;
    pub(crate) PLAYER_SEEK: instance AVPlayer, c"seekToTime:", (CMTime) -> ();
    pub(crate) PLAYER_ITEM: instance AVPlayer, c"currentItem",
        () -> Option<&Obj<AVPlayerItem>>;
    pub(crate) ITEM_STATUS: instance AVPlayerItem, c"status", () -> isize;
    pub(crate) ITEM_DURATION: instance AVPlayerItem, c"duration", () -> CMTime;
    pub(crate) ITEM_SIZE: instance AVPlayerItem, c"presentationSize", () -> NSSize;
    pub(crate) ITEM_ERROR: instance AVPlayerItem, c"error", () -> Autoreleased<NSError>;
    pub(crate) ERROR_TEXT: instance NSError, c"localizedDescription",
        () -> Autoreleased<NSString>;
    pub(crate) SET_PLAYER: instance AVPlayerView, c"setPlayer:", (Option<&Obj<AVPlayer>>) -> ();
    pub(crate) SET_CONTROLS_STYLE: instance AVPlayerView, c"setControlsStyle:", (isize) -> ();
}

c_functions! {
    #[link(name = "CoreMedia", kind = "framework")]
    functions {
        safe fn CMTimeMakeWithSeconds(seconds: f64, timescale: i32) -> CMTime;
        safe fn CMTimeGetSeconds(time: CMTime) -> f64;
    }
}

const TIMESCALE: i32 = 60_000;

impl CMTime {
    pub(crate) fn from_seconds(seconds: f64) -> Self {
        CMTimeMakeWithSeconds(seconds, TIMESCALE)
    }

    pub(crate) fn seconds(self) -> Option<f64> {
        Some(CMTimeGetSeconds(self)).filter(|seconds| seconds.is_finite())
    }
}

#[derive(Clone)]
pub struct AppKitView(Retained<NSView>);

impl AppKitView {
    /// # Safety
    ///
    /// `view` must point to a live `NSView`, and the call must be on the main
    /// thread. The new value keeps its own reference to the view.
    pub unsafe fn from_raw(view: NonNull<c_void>) -> Self {
        // SAFETY: the caller promises a live view, and `retain` keeps it
        // alive for as long as the new value exists.
        Self(unsafe { view.cast::<Obj<NSView>>().as_ref() }.retain())
    }

    pub(crate) fn new(view: Retained<NSView>) -> Self {
        Self(view)
    }

    pub(crate) fn view(&self) -> &Obj<NSView> {
        &self.0
    }
}
