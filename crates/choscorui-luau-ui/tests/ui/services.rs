use crate::harness::{Folder, PRELUDE, Running, open_in};
use choscorui::compose::view::Env;
use choscorui::core::{
    AlertKind, AlertRequest, AppInfo, AppUsage, Awake, BackendCapabilities, DesktopEvent,
    DisplayCommand, DragFormat, DragItem, FontFamily, KeepAwake, Log, LogFile, LogFileOptions,
    LogLevel, LogSink, MediaPlayer, MediaSource, MediaStatus, NativeContent, PowerState, PrintJob,
    Rect, ServiceBackend, ServiceError, Services, Support,
};
use choscorui_luau::{Feature, Permissions};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Deck {
    status: RefCell<MediaStatus>,
    calls: RefCell<Vec<String>>,
}

impl MediaPlayer for Deck {
    fn status(&self) -> MediaStatus {
        self.status.borrow().clone()
    }

    fn play(&self) {
        self.status.borrow_mut().playing = true;
    }

    fn pause(&self) {
        self.status.borrow_mut().playing = false;
    }

    fn seek(&self, seconds: f64) {
        self.status.borrow_mut().position = seconds;
        self.calls.borrow_mut().push(format!("seek {seconds}"));
    }

    fn set_volume(&self, volume: f64) {
        self.calls.borrow_mut().push(format!("volume {volume}"));
    }

    fn set_muted(&self, _muted: bool) {}

    fn set_rate(&self, _rate: f64) {}

    fn picture(&self, controls: bool) -> Option<NativeContent> {
        Some(NativeContent::new(controls))
    }
}

#[derive(Default)]
struct Machine {
    deck: Rc<Deck>,
    opened: RefCell<Vec<MediaSource>>,
    clipboard: RefCell<Vec<DragItem>>,
    removed: RefCell<Vec<PathBuf>>,
    claimed: RefCell<Vec<String>>,
    shared: RefCell<Vec<DragItem>>,
    recent: RefCell<Vec<PathBuf>>,
    awake: Rc<Cell<i32>>,
    alerts: RefCell<Vec<AlertRequest>>,
    printed: RefCell<Vec<PrintJob>>,
    events: RefCell<Vec<DesktopEvent>>,
}

impl ServiceBackend for Machine {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("machine");
        capabilities.open_urls = Support::Supported;
        for support in [
            &mut capabilities.clipboard,
            &mut capabilities.media,
            &mut capabilities.printing,
            &mut capabilities.alerts,
            &mut capabilities.trash,
            &mut capabilities.font_files,
            &mut capabilities.sharing,
            &mut capabilities.recent_files,
            &mut capabilities.power,
            &mut capabilities.authentication,
        ] {
            *support = Support::Supported;
        }
        capabilities
    }

    fn media_player(&self, source: &MediaSource) -> Result<Rc<dyn MediaPlayer>, ServiceError> {
        self.opened.borrow_mut().push(source.clone());
        Ok(self.deck.clone())
    }

    fn clipboard(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, ServiceError> {
        let mut items = self.clipboard.borrow().clone();
        items.retain(|item| formats.contains(&item.format()));
        Ok(items)
    }

    fn set_clipboard(&self, items: &[DragItem]) -> Result<(), ServiceError> {
        *self.clipboard.borrow_mut() = items.to_vec();
        Ok(())
    }

    fn clipboard_changes(&self) -> Result<u64, ServiceError> {
        Ok(7)
    }

    fn add_font_file(&self, path: &Path) -> Result<Vec<FontFamily>, ServiceError> {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        Ok(vec![FontFamily::named(&name)])
    }

    fn trash(&self, path: &Path) -> Result<(), ServiceError> {
        self.removed.borrow_mut().push(path.to_owned());
        Ok(())
    }

    fn share(&self, items: &[DragItem], from: Rect) -> Result<(), ServiceError> {
        assert!(!from.is_empty());
        *self.shared.borrow_mut() = items.to_vec();
        Ok(())
    }

    fn add_recent_file(&self, path: &Path) -> Result<(), ServiceError> {
        self.recent.borrow_mut().push(path.to_owned());
        Ok(())
    }

    fn recent_files(&self) -> Result<Vec<PathBuf>, ServiceError> {
        Ok(self.recent.borrow().clone())
    }

    fn clear_recent_files(&self) -> Result<(), ServiceError> {
        self.recent.borrow_mut().clear();
        Ok(())
    }

    fn power(&self) -> Result<PowerState, ServiceError> {
        Ok(PowerState {
            on_battery: true,
            charge: Some(0.5),
            ..PowerState::default()
        })
    }

    fn idle_time(&self) -> Result<Duration, ServiceError> {
        Ok(Duration::from_millis(1500))
    }

    fn keep_awake(&self, awake: Awake, _reason: &str) -> Result<KeepAwake, ServiceError> {
        assert_eq!(awake, Awake::Display);
        self.awake.set(self.awake.get() + 1);
        let count = self.awake.clone();
        Ok(KeepAwake::new(move || count.set(count.get() - 1)))
    }

    fn authenticate(&self, _reason: &str) -> Result<(), ServiceError> {
        let granted = DesktopEvent::Authenticated { granted: true };
        self.events.borrow_mut().push(granted);
        Ok(())
    }

    fn alert(&self, request: &AlertRequest) -> Result<usize, ServiceError> {
        self.alerts.borrow_mut().push(request.clone());
        Ok(1)
    }

    fn pdf(&self, job: &PrintJob) -> Result<Vec<u8>, ServiceError> {
        self.printed.borrow_mut().push(job.clone());
        Ok(b"%PDF".to_vec())
    }

    fn print(&self, job: &PrintJob) -> Result<bool, ServiceError> {
        self.pdf(job).map(|_| true)
    }

    fn app_usage(&self) -> Option<AppUsage> {
        Some(AppUsage {
            cpu: Duration::from_millis(1500),
            memory: 2048,
            peak_memory: 4096,
        })
    }

    fn app_info(&self) -> AppInfo {
        AppInfo {
            version: Some("1.2".to_owned()),
            ..AppInfo::default()
        }
    }

    fn claim_links(&self, scheme: &str) -> Result<(), ServiceError> {
        self.claimed.borrow_mut().push(scheme.to_owned());
        Ok(())
    }

    fn claims_links(&self, scheme: &str) -> Result<bool, ServiceError> {
        Ok(self
            .claimed
            .borrow()
            .iter()
            .any(|claimed| claimed == scheme))
    }

    fn take_events(&self) -> Vec<DesktopEvent> {
        self.events.take()
    }
}

struct Desk {
    app: Running,
    machine: Rc<Machine>,
    services: Services,
}

fn desk(body: &str, permissions: Permissions) -> Desk {
    desk_in(body, permissions, Env::default())
}

fn desk_in(body: &str, permissions: Permissions, mut env: Env) -> Desk {
    let machine: Rc<Machine> = Rc::default();
    let services = Services::new(machine.clone());
    env.set_services(services.clone());
    let source = format!(
        "{PRELUDE}local desktop = require(\"@choscorui/desktop\")\nlocal result = ui.state(\"\")\n{body}"
    );
    let folder = Folder::with(&[("main.luau", &source), ("film.mp4", "")]);
    let app = open_in(folder, |app| app.permissions(permissions), env).expect("the app opens");
    Desk {
        app,
        machine,
        services,
    }
}

fn action(body: &str, permissions: Permissions) -> Desk {
    let source = format!(
        "return App(function() return VStack({{ Text(result), Button('go', function()
	local _, value = pcall(function() {body} end)
	result.value = tostring(value)
end) }}) end, {{ onSleep = function() result.value = 'slept' end, onWake = function() result.value = 'woke' end }})"
    );
    let mut desk = desk(&source, permissions);
    desk.app.press("go");
    desk.wait(|app| !app.texts()[0].is_empty());
    desk
}

impl Desk {
    #[track_caller]
    fn wait(&mut self, mut ready: impl FnMut(&mut Running) -> bool) {
        let start = Instant::now();
        while !ready(&mut self.app) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "it never ends: {:?} {:?}",
                self.app.texts(),
                self.app.errors()
            );
            std::thread::sleep(Duration::from_millis(2));
            self.services.poll();
            self.app.ui.update();
        }
    }

    fn said(&mut self) -> String {
        self.app.texts()[0].clone()
    }
}

#[test]
fn rich_content_goes_to_the_clipboard_and_back() {
    let mut desk = action(
        "desktop.copyContent({ text = 'hi', html = '<b>hi</b>' })
		local back = desktop.pasteContent()
		return `{back.text} {back.html} {back.url} {desktop.clipboardChanges()} {desktop.about().version}`",
        Permissions::none(),
    );
    assert_eq!(desk.said(), "hi <b>hi</b> nil 7 1.2");
    desk.app.assert_clean();
}

#[test]
fn a_script_reads_its_usage_and_the_last_crash() {
    let folder = Folder::with(&[]);
    let path = folder.0.join("app.log");
    let log = || {
        let file = LogFile::open(&path, LogFileOptions::default()).unwrap();
        Log::new([(LogLevel::Info, Box::new(file) as Box<dyn LogSink>)])
    };
    log().error("choscorui.panic", "lost the file");
    let source = r#"return App(function() return Text(function()
	local usage, crash = desktop.usage(), desktop.lastCrash()
	return `{usage.cpu} {usage.memory} {usage.peakMemory} {crash.message} {#crash.records}`
end) end)"#;
    let mut env = Env::default();
    env.set_log(log());
    let mut desk = desk_in(source, Permissions::none(), env);
    assert_eq!(desk.said(), "1.5 2048 4096 lost the file 1");
    desk.app.assert_clean();
}

#[test]
fn a_file_goes_to_the_trash_only_where_the_app_can_write() {
    let data = Folder::with(&[("old.txt", "old")]);
    let path = data.0.join("old.txt").canonicalize().expect("it exists");
    let trash = format!("desktop.trash({path:?})");
    let mut refused = action(&trash, Permissions::none().allow_read(&data.0));
    assert!(refused.said().contains("not allowed to change"));
    assert!(refused.machine.removed.borrow().is_empty());
    let allowed = action(&trash, Permissions::none().allow_write(&data.0));
    assert_eq!(
        *allowed.machine.removed.borrow(),
        std::slice::from_ref(&path)
    );
    let mut recent = action(
        &format!(
            "desktop.addRecentFile({path:?}) local files = desktop.recentFiles() desktop.clearRecentFiles() return `{{#files}} {{#desktop.recentFiles()}}`"
        ),
        Permissions::none().allow_read(&data.0),
    );
    assert_eq!(recent.said(), "1 0");
}

#[test]
fn a_font_file_of_the_app_sets_the_text_of_a_view() {
    let data = Folder::with(&[("Brand.ttf", "")]);
    let path = data.0.join("Brand.ttf").canonicalize().expect("it exists");
    let body = format!(
        r#"
local family = ui.state("system")
return App(function()
	return VStack({{
		Button("add", function() family.value = desktop.addFont({path:?})[1] end),
		Text("brand"):fontFamily(family),
		Text("code"):fontFamily("mono"),
	}})
end)"#
    );
    let mut desk = desk(&body, Permissions::none().allow_read(&data.0));
    desk.app.press("add");
    let drawn: Vec<(String, String)> = desk
        .app
        .paint()
        .into_iter()
        .filter_map(|command| match command {
            DisplayCommand::DrawText {
                text, font_family, ..
            } => Some((text, font_family)),
            _ => None,
        })
        .collect();
    let expected = [
        ("add", "system-ui"),
        ("brand", "Brand"),
        ("code", "ui-monospace"),
    ];
    assert_eq!(
        drawn,
        expected.map(|(text, family)| (text.to_owned(), family.to_owned()))
    );
    desk.app.assert_clean();
}

#[test]
fn the_computer_stays_awake_until_the_app_lets_it_sleep() {
    let mut desk = action(
        "local sleep = desktop.keepAwake('a film', 'display')
		result.value = 'awake'
		require('@choscorui/task').sleep(0.05)
		sleep()
		local power = desktop.power()
		return `{power.onBattery} {power.charge} {desktop.idleTime()}`",
        Permissions::none(),
    );
    assert_eq!(desk.said(), "awake");
    assert_eq!(desk.machine.awake.get(), 1);
    desk.wait(|app| app.texts()[0] == "true 0.5 1.5");
    assert_eq!(desk.machine.awake.get(), 0);
    for (event, said) in [
        (DesktopEvent::Sleeping, "slept"),
        (DesktopEvent::Woke, "woke"),
    ] {
        desk.machine.events.borrow_mut().push(event);
        desk.wait(|app| app.texts()[0] == said);
    }
    desk.app.assert_clean();
}

#[test]
fn an_alert_and_an_identity_check_return_their_answers() {
    let mut desk = action(
        "local answer = desktop.alert({ message = 'Delete?', detail = 'For ever', kind = 'critical', buttons = { 'Keep', 'Delete' } })
		return `{answer} {desktop.authenticate('open the notes')}`",
        Permissions::none(),
    );
    assert_eq!(desk.said(), "2 true");
    let asked = AlertRequest::new("Delete?", ["Keep", "Delete"])
        .kind(AlertKind::Critical)
        .detail("For ever");
    assert_eq!(*desk.machine.alerts.borrow(), [asked]);
    desk.app.assert_clean();
}

#[test]
fn a_view_prints_on_pages_with_a_footer() {
    let paper = "{ title = 'Report', paper = 'a4', margins = 40, content = function()
		local rows = {}
		for index = 1, 80 do table.insert(rows, Text(`row {index}`)) end
		return VStack(rows)
	end, footer = function(page, pages) return Text(`page {page} of {pages}`) end }";
    let mut desk = action(
        &format!(
            "local paper = {paper} return `{{desktop.print(paper)}} {{buffer.tostring(desktop.pdf(paper))}}`"
        ),
        Permissions::none(),
    );
    assert_eq!(desk.said(), "true %PDF");
    let printed = desk.machine.printed.borrow();
    let pages = &printed[0].pages;
    assert_eq!(printed[0].title, "Report");
    assert!(pages.len() > 1);
    let texts: Vec<String> = pages
        .iter()
        .flat_map(|page| page.commands())
        .filter_map(|command| match command {
            DisplayCommand::DrawText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    for wanted in ["row 1", "row 80", &format!("page 1 of {}", pages.len())] {
        assert!(texts.iter().any(|text| text == wanted), "{wanted}");
    }
    drop(printed);
    desk.app.assert_clean();
}

#[test]
fn a_page_break_starts_a_new_page() {
    let mut desk = action(
        "return tostring(desktop.print({ content = function() return VStack({ Text('one'), ui.PageBreak(), Text('two') }) end }))",
        Permissions::none(),
    );
    assert_eq!(desk.said(), "true");
    assert_eq!(desk.machine.printed.borrow()[0].pages.len(), 2);
    desk.app.assert_clean();
}

#[test]
fn a_share_button_gives_its_content_now() {
    let mut desk = desk(
        "local name = ui.state('old')
return App(function()
	return VStack({
		ui.ShareButton('Share', function() return { text = name.value, url = 'https://example.com' } end),
		Button('rename', function() name.value = 'new' end),
	})
end)",
        Permissions::none(),
    );
    desk.app.press("rename");
    desk.app.press("Share");
    assert_eq!(
        *desk.machine.shared.borrow(),
        [
            DragItem::Text("new".to_owned()),
            DragItem::Url("https://example.com".to_owned())
        ]
    );
}

#[test]
fn a_video_and_its_states_follow_each_other() {
    let mut desk = desk(
        "return App(function()
	local playing, at, volume, log = ui.state(false), ui.state(0), ui.state(0.5), ui.state('')
	return VStack({
		Text(function() return `{playing.value} {at.value} {log.value}` end),
		ui.Checkbox('play', playing),
		Button('skip', function() at.value = 30 end),
		Button('loud', function() volume.value = 1 end),
		ui.Video('film.mp4', 'Film', {
			playing = playing,
			position = at,
			volume = volume,
			onReady = function(length) log.value ..= `ready {length} ` end,
			onEnd = function() log.value ..= 'end ' end,
		}),
	})
end)",
        Permissions::none(),
    );
    let film = desk
        .app
        .folder
        .0
        .join("film.mp4")
        .canonicalize()
        .expect("it exists");
    assert_eq!(*desk.machine.opened.borrow(), [MediaSource::File(film)]);
    let deck = desk.machine.deck.clone();
    let mut time = 0.0;
    let mut tick = |desk: &mut Desk| {
        for _ in 0..3 {
            time += 0.5;
            desk.app.host().advance(time);
            desk.app.ui.update();
        }
        desk.said()
    };
    desk.app.press("play");
    {
        let mut status = deck.status.borrow_mut();
        (status.ready, status.duration) = (true, Some(60.0));
    }
    assert_eq!(tick(&mut desk), "true 0 ready 60 ");
    desk.app.press("skip");
    desk.app.press("loud");
    assert_eq!(tick(&mut desk), "true 30 ready 60 ");
    assert_eq!(
        *deck.calls.borrow(),
        ["volume 1", "volume 0.5", "seek 30", "volume 1"]
    );
    {
        let mut status = deck.status.borrow_mut();
        (status.playing, status.ended, status.position) = (false, true, 60.0);
    }
    assert_eq!(tick(&mut desk), "false 60 ready 60 end ");
    desk.app.assert_clean();
}

#[test]
fn a_remote_film_needs_permission_for_its_host() {
    let body = "return App(function() return ui.Audio('https://media.example.com/a.mp3') end)";
    let refused = desk(body, Permissions::none());
    let errors = refused.app.errors();
    assert!(
        errors[0].contains("not allowed to connect to media.example.com"),
        "{errors:?}"
    );
    let allowed = desk(body, Permissions::none().allow_host("media.example.com"));
    allowed.app.assert_clean();
    let url = "https://media.example.com/a.mp3".to_owned();
    assert_eq!(*allowed.machine.opened.borrow(), [MediaSource::Url(url)]);
}

#[test]
fn developer_tools_open_only_when_the_app_allows_them() {
    for allowed in [false, true] {
        let mut desk = desk(
            &format!(
                "return App(function() return Text('x') end, {{ developerTools = {allowed} }})"
            ),
            Permissions::none(),
        );
        desk.app.key(
            choscorui::core::Key::Character('i'),
            choscorui::controls::ShortcutModifiers {
                command: true,
                option: true,
                ..Default::default()
            },
        );
        assert_eq!(desk.app.host().is_inspecting(), allowed);
    }
}

#[test]
fn an_app_claims_its_links_and_gets_what_the_user_opens() {
    let source = "local fs = require('@choscorui/fs')
return App(function() return VStack({ Text(result), Button('claim', function()
	local before = desktop.claimsLinks('notes')
	local ok = pcall(desktop.claimLinks, 'notes')
	result.value = `{before} {ok} {desktop.claimsLinks('notes')}`
end) }) end, { onOpen = function(opened)
	result.value = `{opened.links[1]} {opened.files[1] and fs.readText(opened.files[1])}`
end })";
    let mut refused = desk(source, Permissions::none());
    refused.app.press("claim");
    refused.wait(|app| !app.texts()[0].is_empty());
    assert_eq!(refused.said(), "false false false");

    let mut desk = desk(source, Permissions::none().allow(Feature::Links));
    desk.app.press("claim");
    desk.wait(|app| !app.texts()[0].is_empty());
    assert_eq!(desk.said(), "false true true");
    let link = DesktopEvent::OpenUrls(vec!["notes:7".to_owned()]);
    desk.machine.events.borrow_mut().push(link);
    desk.wait(|app| app.texts()[0].starts_with("notes:7"));
    let file = desk.app.folder.0.join("seven.txt");
    std::fs::write(&file, "seven").unwrap();
    let file = DesktopEvent::OpenFiles(vec![file]);
    desk.machine.events.borrow_mut().push(file);
    desk.wait(|app| app.texts()[0] == "nil seven");
    desk.app.assert_clean();
}
