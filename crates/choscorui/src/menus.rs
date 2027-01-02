use crate::backend::NativeMenu;
use crate::{AppContext, AppError};
use choscorui_compose::LoweredMenus;
use choscorui_compose::Subscription;
use choscorui_compose::view::CommandMenu;
use choscorui_controls::EditCommand;
use choscorui_core::{LogLevel, LogRecord, MenuBarModel, MenuCommandId, MenuError, MenuRole};
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

pub(crate) type Menus = Box<dyn Fn() -> Vec<CommandMenu>>;

pub(crate) struct Commands {
    pending: Rc<RefCell<Option<Result<LoweredMenus, MenuError>>>>,
    current: Option<LoweredMenus>,
    pub(crate) native: Option<NativeMenu>,
    panics: usize,
    _subscription: Subscription,
}

impl Commands {
    pub(crate) fn new(context: &AppContext, menus: Menus) -> Self {
        let pending: Rc<RefCell<Option<Result<LoweredMenus, MenuError>>>> = Rc::default();
        let slot = pending.clone();
        let env = context.env.clone();
        let subscription = context.runtime.effect(move || {
            *slot.borrow_mut() = Some(LoweredMenus::lower(&menus(), &env));
        });
        Self {
            pending,
            current: None,
            native: None,
            panics: 0,
            _subscription: subscription,
        }
    }
}

impl AppContext {
    pub fn menu_bar(&self) -> Option<&MenuBarModel> {
        let commands = self.commands.as_ref()?;
        commands.native.as_ref()?;
        commands.current.as_ref().map(LoweredMenus::model)
    }

    pub fn choose(&mut self, command: MenuCommandId) -> bool {
        let chosen = self
            .commands
            .as_ref()
            .and_then(|commands| commands.native.as_ref())
            .is_some_and(|native| native.perform(command));
        self.run_commands();
        chosen
    }

    pub fn menu_panic_count(&self) -> usize {
        self.commands.as_ref().map_or(0, |commands| commands.panics)
    }

    pub(crate) fn install_menu(&mut self) -> Result<(), AppError> {
        let Some(commands) = &mut self.commands else {
            return Ok(());
        };
        let Some(lowered) = commands.pending.borrow_mut().take() else {
            return Ok(());
        };
        let lowered = lowered.map_err(AppError::Menu)?;
        if commands.native.is_none() && lowered.model().menus().is_empty() {
            return Ok(());
        }
        let native = self
            .platform
            .install_menu(lowered.model().clone())
            .map_err(AppError::Menu)?;
        commands.native = Some(native);
        commands.current = Some(lowered);
        Ok(())
    }

    pub(crate) fn run_commands(&mut self) {
        let Some(commands) = &mut self.commands else {
            return;
        };
        let (Some(native), Some(current)) = (&commands.native, &commands.current) else {
            return;
        };
        let actions: Vec<_> = native
            .take_activations()
            .into_iter()
            .filter_map(|id| Some((id, current.action(id)?)))
            .collect();
        for (MenuCommandId(id), action) in actions {
            let record = |level, message| {
                LogRecord::new(level, "choscorui.menu", message).field("command", id)
            };
            let log = self.session.log();
            log.write(&record(LogLevel::Debug, "command chosen"));
            if catch_unwind(AssertUnwindSafe(|| action())).is_err() {
                log.write(&record(LogLevel::Error, "a command panicked"));
                commands.panics += 1;
            }
        }
    }

    pub(crate) fn perform_role(&mut self, role: MenuRole) {
        self.log().write(
            &LogRecord::new(LogLevel::Debug, "choscorui.menu", "standard item chosen")
                .field("item", role.message()),
        );
        match (role, self.active()) {
            (MenuRole::Quit, _) => {
                self.request_quit();
            }
            (MenuRole::CloseWindow, Some(window)) => {
                self.request_close(window);
            }
            (_, Some(window)) if EditCommand::from_role(role).is_some() => {
                if let Some(host) = self.host(window) {
                    host.choose_role(role);
                }
            }
            _ => self.platform.perform_role(role),
        }
    }
}
