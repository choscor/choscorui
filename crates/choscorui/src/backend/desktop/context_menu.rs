use super::menus::{command_states, menu_items};
use super::{NativeWindow, shortcut_modifiers, standard};
use crate::backend::system::{ContextMenu, Window, WindowEvent};
use crate::{AppContext, WindowId};
use choscorui_compose::view::{DropdownMenu, ViewHost};
use choscorui_controls::CommandId;
use choscorui_core::{KeyConvention, MenuCommandId, Point, PointerEvent, Rect, Size};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const FRAME_WAIT: Duration = Duration::from_millis(16);
const MEASURE_AREA: Size = Size::new(4096.0, 4096.0);

pub(super) fn show(
    context: &mut AppContext,
    id: WindowId,
    menu: &ContextMenu,
    at: Point,
) -> Option<MenuCommandId> {
    let spec = menu.spec();
    let chosen: Rc<Cell<Option<CommandId>>> = Rc::default();
    let dismissed: Rc<Cell<bool>> = Rc::default();
    let mut host = ViewHost::new(
        MEASURE_AREA,
        context.current,
        context.env.clone(),
        context.runtime.clone(),
        context.text.clone(),
    );
    host.set_feedback(context.platform.feedback());
    host.set_key_convention(KeyConvention::Pc);
    host.set_accessibility(context.env.system_appearance().accessibility);
    let states = command_states(&spec.entries);
    let (choice, dismiss) = (chosen.clone(), dismissed.clone());
    host.mount(
        DropdownMenu::new(spec.title.clone(), menu_items(&spec.entries))
            .with(move |mut control| {
                for (command, state) in &states {
                    let _ = control.set_command(*command, *state);
                }
                control
            })
            .on_command(move |command| choice.set(Some(command)))
            .on_dismiss(move || dismiss.set(true)),
    );
    host.layout();
    let node = host.find(&spec.title)?;
    let natural = host.tree().bounds(node)?.size;
    let limit = (context.services().screens().iter())
        .map(|screen| screen.usable.size.height)
        .filter(|height| *height > 0.0)
        .reduce(f64::min)
        .unwrap_or(natural.height);
    let size = Size::new(natural.width, natural.height.min(limit));
    host.resize(size);
    host.focus(Some(node));
    let parent = context
        .windows
        .iter()
        .find(|entry| entry.id == id)
        .map(|entry| &entry.native.window)?;
    let popup = parent
        .open_popup(Rect::new(at, Size::new(1.0, 1.0)), size)
        .ok()?;
    popup.show();
    present(&mut host, &popup, context.elapsed().as_secs_f64());
    while chosen.get().is_none() && !dismissed.get() && !popup.is_closed() {
        if context.platform.wait(FRAME_WAIT).is_err() {
            break;
        }
        let Some(index) = context.index(id) else {
            break;
        };
        let open = deliver(&popup, &mut host);
        if !redirect(&mut context.windows[index].native, &mut host) || !open {
            break;
        }
        present(&mut host, &popup, context.elapsed().as_secs_f64());
    }
    popup.close();
    let command = chosen.get()?;
    if let Some(role) = standard::role(command) {
        context.env.app().perform(role);
        return None;
    }
    let command = MenuCommandId(command.0);
    menu.perform_action(command)
        .ok()
        .filter(|&enabled| enabled)
        .map(|_| command)
}

fn deliver(popup: &Window, host: &mut ViewHost) -> bool {
    for event in popup.take_events() {
        match event {
            WindowEvent::Closing => return false,
            WindowEvent::Resized { size, .. } => host.resize(size),
            WindowEvent::Pointer {
                event,
                modifiers,
                details,
            } => host.pointer_with(event, shortcut_modifiers(modifiers), details),
            WindowEvent::Key { event, modifiers } => {
                host.key(event, shortcut_modifiers(modifiers));
            }
            _ => {}
        }
    }
    true
}

fn redirect(parent: &mut NativeWindow, host: &mut ViewHost) -> bool {
    let mut open = true;
    for event in parent.window.take_events() {
        match event {
            WindowEvent::Key { event, modifiers } => {
                host.key(event, shortcut_modifiers(modifiers));
            }
            WindowEvent::Pointer {
                event: PointerEvent::Down { .. },
                ..
            } => open = false,
            WindowEvent::CloseRequested | WindowEvent::Closing => {
                parent.waiting.push(event);
                open = false;
            }
            event => parent.waiting.push(event),
        }
    }
    open
}

fn present(host: &mut ViewHost, popup: &Window, now: f64) {
    host.advance(now);
    if host.needs_frame() {
        host.layout();
        popup.set_display_list(host.paint());
        let _ = popup.set_cursor(host.cursor());
    }
}
