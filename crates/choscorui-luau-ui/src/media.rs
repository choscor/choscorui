use crate::content::readable;
use crate::node::Node;
use crate::parse::{self, Parsed};
use choscorui::Runtime;
use choscorui::compose::view::{Binding, Cx, Live, Media, TextContent, Video, View};
use choscorui::core::{MediaSource, MediaStatus};
use choscorui_luau::Permissions;
use choscorui_luau::mlua::Value;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

type Told<T> = Option<Rc<dyn Fn(T)>>;

struct Picture {
    label: Live<TextContent>,
    controls: bool,
}

pub(crate) struct Player {
    source: Live<MediaSource>,
    picture: Option<Picture>,
    playing: Option<Binding<bool>>,
    position: Option<Binding<f64>>,
    volume: Option<Live<f64>>,
    muted: Option<Live<bool>>,
    rate: Option<Live<f64>>,
    repeats: bool,
    on_ready: Told<Option<f64>>,
    on_end: Told<()>,
    on_problem: Told<String>,
}

fn source(root: &Path, permissions: &Permissions, value: &Value) -> Parsed<MediaSource> {
    let text = parse::text(value)?;
    if text.starts_with("http://") || text.starts_with("https://") {
        return permissions
            .reachable(&text)
            .map(|()| MediaSource::Url(text))
            .map_err(|fault| fault.message);
    }
    if Path::new(&text).is_absolute() {
        return permissions
            .readable(&text)
            .map(MediaSource::File)
            .map_err(|fault| fault.message);
    }
    readable(root, value).map(|(_, path)| MediaSource::File(path))
}

fn speed(value: &Value) -> Parsed<f64> {
    let speed = parse::length(value)?;
    if speed == 0.0 || speed.is_infinite() {
        return Err(format!("expected a speed of more than 0, got {speed}"));
    }
    Ok(speed)
}

impl Player {
    pub fn of(node: &Node, pictured: bool) -> Option<Self> {
        let place = &node.place;
        let (root, permissions) = (place.script.root.clone(), place.script.permissions()?);
        Some(Self {
            source: place.part("source").live(
                &node.get("source"),
                MediaSource::File(PathBuf::new()),
                move |value| source(&root, &permissions, value),
            ),
            picture: pictured.then(|| Picture {
                label: node.label(),
                controls: node.optional("controls", parse::boolean).unwrap_or(true),
            }),
            playing: node.bound("playing", parse::boolean),
            position: node.bound("position", parse::length),
            volume: node.live_option("volume", 1.0, parse::share),
            muted: node.live_option("muted", false, parse::boolean),
            rate: node.live_option("speed", 1.0, speed),
            repeats: node.optional("repeats", parse::boolean) == Some(true),
            on_ready: node.handler("onReady"),
            on_end: node.handler("onEnd"),
            on_problem: node.handler("onProblem"),
        })
    }
}

fn follow<T: Clone + 'static>(
    cx: &mut Cx,
    media: &Media,
    value: Option<Live<T>>,
    apply: fn(&Media, T),
) {
    if let Some(value) = value {
        let media = media.clone();
        cx.effect(move || {
            let value = value.get();
            Runtime::untracked(|| apply(&media, value));
        });
    }
}

struct Listener {
    seen: RefCell<MediaStatus>,
    playing: Option<Binding<bool>>,
    position: Option<Binding<f64>>,
    repeats: bool,
    on_ready: Told<Option<f64>>,
    on_end: Told<()>,
    on_problem: Told<String>,
}

impl Listener {
    fn hear(&self, now: MediaStatus) {
        let before = self.seen.replace(now.clone());
        let repeating = self.repeats && now.ended;
        if let Some(playing) = &self.playing
            && before.playing != now.playing
            && !repeating
        {
            playing.set(now.playing);
        }
        if let Some(position) = &self.position
            && before.position != now.position
        {
            position.set(now.position);
        }
        if let Some(ready) = &self.on_ready
            && now.ready
            && !before.ready
        {
            ready(now.duration);
        }
        if let Some(end) = &self.on_end
            && now.ended
            && !before.ended
        {
            end(());
        }
        if let (Some(tell), Some(problem)) = (&self.on_problem, now.error)
            && before.error.as_ref() != Some(&problem)
        {
            tell(problem);
        }
    }

    fn position(&self) -> f64 {
        self.seen.borrow().position
    }
}

impl View for Player {
    fn mount(self, cx: &mut Cx) {
        let media = cx.media(self.source);
        media.set_repeats(self.repeats);
        follow(cx, &media, self.volume, Media::set_volume);
        follow(cx, &media, self.muted, Media::set_muted);
        follow(cx, &media, self.rate, Media::set_rate);
        let listener = Rc::new(Listener {
            seen: RefCell::default(),
            playing: self.playing,
            position: self.position,
            repeats: self.repeats,
            on_ready: self.on_ready,
            on_end: self.on_end,
            on_problem: self.on_problem,
        });
        follow(cx, &media, self.playing.map(live), |media, playing| {
            if playing {
                media.play();
            } else {
                media.pause();
            }
        });
        if let Some(position) = self.position {
            let (media, listener) = (media.clone(), listener.clone());
            cx.effect(move || {
                let wanted = position.get();
                if wanted != listener.position() {
                    Runtime::untracked(|| media.seek(wanted));
                }
            });
        }
        let status = media.clone();
        cx.effect(move || {
            let now = status.status();
            Runtime::untracked(|| listener.hear(now));
        });
        if let Some(picture) = self.picture {
            Video::new(&media, picture.label)
                .controls(picture.controls)
                .mount(cx);
        }
    }
}

fn live<T: Clone + PartialEq + Default + 'static>(binding: Binding<T>) -> Live<T> {
    Live::Computed(Rc::new(move || binding.get()))
}
