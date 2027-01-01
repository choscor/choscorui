mod appearance;

use crate::ffi::system::{is_running, memory_use, processor_time};
use choscorui_core::{
    AppUsage, BackendCapabilities, Screen, ServiceBackend, ServiceError, Support, SystemAppearance,
};

type Screens = Box<dyn Fn() -> Vec<Screen>>;

pub struct NativeServices {
    capabilities: BackendCapabilities,
    screens: Screens,
}

pub fn capabilities(mut base: BackendCapabilities) -> BackendCapabilities {
    base.system_appearance = Support::Supported;
    base
}

impl NativeServices {
    pub fn new(
        capabilities: BackendCapabilities,
        screens: impl Fn() -> Vec<Screen> + 'static,
    ) -> Self {
        Self {
            capabilities,
            screens: Box::new(screens),
        }
    }
}

impl ServiceBackend for NativeServices {
    fn capabilities(&self) -> BackendCapabilities {
        self.capabilities
    }

    fn screens(&self) -> Vec<Screen> {
        (self.screens)()
    }

    fn app_usage(&self) -> Option<AppUsage> {
        let (memory, peak_memory) = memory_use()?;
        Some(AppUsage {
            cpu: processor_time()?,
            memory,
            peak_memory,
        })
    }

    fn is_running(&self, process: u32) -> bool {
        is_running(process)
    }

    fn system_appearance(&self) -> Result<SystemAppearance, ServiceError> {
        Ok(appearance::current())
    }
}
