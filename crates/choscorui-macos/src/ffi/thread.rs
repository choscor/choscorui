use super::sdk::{c_functions, sdk_const};
use std::ffi::c_int;

sdk_const! {
    QOS_CLASS_USER_INTERACTIVE: u32 = 0x21, sdk = QOS_CLASS_USER_INTERACTIVE;
}

c_functions! {
    functions {
        safe fn pthread_main_np() -> c_int;
        safe fn pthread_set_qos_class_self_np(class: u32, relative_priority: c_int) -> c_int;
    }
}

pub(crate) fn is_main_thread() -> bool {
    pthread_main_np() != 0
}

pub(crate) fn make_user_interactive() {
    pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
}
