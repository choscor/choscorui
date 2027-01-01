use crate::ui::page::{Build, PageCx, column, section, stateful};
use choscorui::compose::t;
use choscorui::compose::view::{
    AnyView, Binding, Button, HStack, Progress, Switch, Text, VStack, View, ViewExt, WindowActions,
    WindowBar,
};
use choscorui::controls::ButtonVariant;
use choscorui::core::{
    Services, Space, TextPreset, TitleBar, WindowBackdrop, WindowLevel, WindowMaterial,
};
use choscorui::prelude::{Scene, WindowEnv, WindowOptions};

fn action(
    label: &'static str,
    window: &WindowActions,
    run: impl Fn(&WindowActions) + 'static,
) -> AnyView {
    let window = window.clone();
    Button::new(t!(label), move || run(&window))
        .variant(ButtonVariant::Outline)
        .into_any()
}

fn state() -> AnyView {
    stateful(|cx| {
        let window = cx.env().window().clone();
        let size = window.clone();
        VStack::new((
            Text::new(move || {
                let state = size.state();
                let pixel = |value: f64| format!("{value:.0}");
                t!(
                    "window.state",
                    width = pixel(state.content.width),
                    height = pixel(state.content.height),
                    x = pixel(state.frame.min_x()),
                    y = pixel(state.frame.min_y())
                )
            })
            .text_style(TextPreset::Muted),
            HStack::new((
                action("window.center", &window, WindowActions::center),
                action("window.minimize", &window, WindowActions::minimize),
                action("window.zoom", &window, WindowActions::zoom),
                action("window.full_screen", &window, |window| {
                    window.set_full_screen(!window.state().full_screen);
                }),
            ))
            .spacing(Space::S2),
        ))
    })
}

fn style() -> AnyView {
    stateful(|cx| {
        let window = cx.env().window().clone();
        let mut switch = |label: &'static str,
                          read: fn(&WindowActions) -> bool,
                          write: fn(&WindowActions, bool)| {
            let on = cx.state(read(&window));
            let window = window.clone();
            Switch::new(
                t!(label),
                Binding::new(
                    move || on.get(),
                    move |value| {
                        write(&window, value);
                        on.set(read(&window));
                    },
                ),
            )
        };
        VStack::new((
            switch(
                "window.overlay",
                |window| window.style().title_bar == TitleBar::Overlay,
                |window, on| {
                    window.restyle(|style| {
                        style.title_bar = if on {
                            TitleBar::Overlay
                        } else {
                            TitleBar::Standard
                        };
                    });
                },
            ),
            switch(
                "window.on_top",
                |window| window.style().level == WindowLevel::Topmost,
                |window, on| {
                    window.restyle(|style| {
                        style.level = if on {
                            WindowLevel::Topmost
                        } else {
                            WindowLevel::Normal
                        };
                    });
                },
            ),
            switch(
                "window.see_through",
                |window| window.style().opacity < 1.0,
                |window, on| {
                    window.restyle(|style| style.opacity = if on { 0.8 } else { 1.0 });
                },
            ),
        ))
    })
}

fn panel() -> impl View {
    stateful(|cx| {
        let window = cx.env().window().clone();
        VStack::new((
            WindowBar::new(Text::new(t!("window.panel"))),
            Button::new(t!("window.close"), move || window.close()),
        ))
    })
}

fn children() -> AnyView {
    stateful(|cx| {
        let open = |label: &'static str, modal: bool| {
            let env = cx.env().clone();
            Button::new(t!(label), move || {
                let options = WindowOptions::new(env.text("window.panel", &[]), 260.0, 160.0)
                    .title_bar(TitleBar::Overlay)
                    .backdrop(WindowBackdrop::Material(WindowMaterial::Popover))
                    .resizable(false);
                let scene = Scene::new(options, panel).id(label);
                let scene = match env.window_id() {
                    Some(parent) if modal => scene.modal_to(parent),
                    Some(parent) => scene.child_of(parent),
                    None => scene,
                };
                env.open_window(scene);
            })
            .variant(ButtonVariant::Outline)
        };
        HStack::new((
            open("window.open_panel", false),
            open("window.open_modal", true),
        ))
        .spacing(Space::S2)
    })
}

fn show_count(services: &Services, count: u32) {
    let text = (count > 0).then(|| count.to_string());
    let _ = services.set_badge(text.as_deref());
    let _ = services.set_progress((count > 0).then(|| f64::from(count) / 10.0));
}

fn icon() -> AnyView {
    stateful(|cx| {
        let services = cx.env().services().clone();
        let supported = services.capabilities().app_icon.is_supported();
        let count = cx.state(0_u32);
        let change = move |label: &'static str, next: fn(u32) -> u32| {
            let services = services.clone();
            Button::new(t!(label), move || {
                count.set(next(count.get()));
                show_count(&services, count.get());
            })
            .variant(ButtonVariant::Outline)
            .disabled(!supported)
        };
        VStack::new((
            Progress::new(t!("window.icon"), move || count.get() * 10),
            HStack::new((
                change("window.add", |count| (count + 1).min(10)),
                change("window.clear", |_| 0),
            ))
            .spacing(Space::S2),
        ))
    })
}

fn window(_: &PageCx) -> AnyView {
    column((
        section(t!("window.position"), state()),
        section(t!("window.style"), style()),
        section(t!("window.children"), children()),
        section(t!("window.icon"), icon()),
    ))
}

pub fn page(id: &str) -> Option<Build> {
    Some(match id {
        "window" => window,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use crate::ui::pages::tests::Harness;
    use choscorui::compose::view::{WindowAction, WindowActions};
    use choscorui::core::{DesignTokens, SemanticAction, WindowCommand, WindowLevel};

    #[test]
    fn the_page_sends_window_commands() {
        let window = WindowActions::new();
        let mut env = Harness::env("en");
        env.set_window(window.clone());
        let mut page = Harness::with_env("window", DesignTokens::light(), env, true);
        assert!(page.act("Center", SemanticAction::Activate));
        assert!(page.act("Keep on top", SemanticAction::Activate));
        assert_eq!(window.style().level, WindowLevel::Topmost);
        let sent = window.take();
        assert_eq!(sent[0], WindowAction::Run(WindowCommand::Center));
        assert_eq!(
            sent[1],
            WindowAction::Run(WindowCommand::Restyle(window.style()))
        );
    }
}
