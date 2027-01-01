use super::{Application, MenuRole, Pool, WindowEvent, window_queues};
use crate::ffi::Obj;
use crate::ffi::appkit::{
    ARRANGE_IN_FRONT, ChoscoruiV2ContentView, ChoscoruiV2WindowDelegate, EDIT_COPY, EDIT_CUT,
    EDIT_PASTE, EDIT_REDO, EDIT_SELECT_ALL, EDIT_UNDO, HIDE, HIDE_OTHERS, NSWindow, PERFORM_CLOSE,
    PERFORM_MINIATURIZE, PERFORM_ZOOM, QUIT_CHOSEN, SEND_ACTION, SHOW_ABOUT_PANEL,
    TOGGLE_FULL_SCREEN, UNHIDE_ALL, VIEW_WINDOW,
};
use crate::ffi::class::Sel;
use crate::ffi::foundation::NSObject;

pub(crate) fn action(role: MenuRole) -> Option<Sel> {
    Some(match role {
        MenuRole::About => SHOW_ABOUT_PANEL.selector(),
        MenuRole::Hide => HIDE.selector(),
        MenuRole::HideOthers => HIDE_OTHERS.selector(),
        MenuRole::ShowAll => UNHIDE_ALL.selector(),
        MenuRole::Quit => QUIT_CHOSEN.selector(),
        MenuRole::Undo => EDIT_UNDO.selector(),
        MenuRole::Redo => EDIT_REDO.selector(),
        MenuRole::Cut => EDIT_CUT.selector(),
        MenuRole::Copy => EDIT_COPY.selector(),
        MenuRole::Paste => EDIT_PASTE.selector(),
        MenuRole::SelectAll => EDIT_SELECT_ALL.selector(),
        MenuRole::CloseWindow => PERFORM_CLOSE.selector(),
        MenuRole::Minimize => PERFORM_MINIATURIZE.selector(),
        MenuRole::Zoom => PERFORM_ZOOM.selector(),
        MenuRole::FullScreen => TOGGLE_FULL_SCREEN.selector(),
        MenuRole::BringAllToFront => ARRANGE_IN_FRONT.selector(),
        _ => return None,
    })
}

impl Application {
    pub fn perform_role(&self, role: MenuRole) -> bool {
        let Ok(_pool) = Pool::new() else {
            return false;
        };
        action(role).is_some_and(|action| SEND_ACTION.send(self.application, (action, None, None)))
    }
}

fn push(window: &Obj<NSWindow>, event: WindowEvent) -> bool {
    let queue = window_queues().lock().unwrap().get(&window.addr()).cloned();
    let Some(queue) = queue else {
        return false;
    };
    queue.lock().unwrap().push_back(event);
    true
}

pub(crate) fn window_should_close(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    window: Option<&Obj<NSWindow>>,
) -> bool {
    window.is_none_or(|window| !push(window, WindowEvent::CloseRequested))
}

fn edit(view: &Obj<ChoscoruiV2ContentView>, role: MenuRole) {
    if let Some(window) = VIEW_WINDOW.send(view, ()) {
        push(window, WindowEvent::Menu(role));
    }
}

pub(crate) fn view_undo(view: &Obj<ChoscoruiV2ContentView>, _: Option<&Obj<NSObject>>) {
    edit(view, MenuRole::Undo);
}

pub(crate) fn view_redo(view: &Obj<ChoscoruiV2ContentView>, _: Option<&Obj<NSObject>>) {
    edit(view, MenuRole::Redo);
}

pub(crate) fn view_cut(view: &Obj<ChoscoruiV2ContentView>, _: Option<&Obj<NSObject>>) {
    edit(view, MenuRole::Cut);
}

pub(crate) fn view_copy(view: &Obj<ChoscoruiV2ContentView>, _: Option<&Obj<NSObject>>) {
    edit(view, MenuRole::Copy);
}

pub(crate) fn view_paste(view: &Obj<ChoscoruiV2ContentView>, _: Option<&Obj<NSObject>>) {
    edit(view, MenuRole::Paste);
}

pub(crate) fn view_select_all(view: &Obj<ChoscoruiV2ContentView>, _: Option<&Obj<NSObject>>) {
    edit(view, MenuRole::SelectAll);
}
