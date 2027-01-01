mod macros;

pub(crate) mod automation;
#[cfg(test)]
mod checks;
pub(crate) mod clipboard;
pub(crate) mod com;
pub(crate) mod direct2d;
pub(crate) mod direct_write;
pub(crate) mod display;
pub(crate) mod drag;
pub(crate) mod fiber;
pub(crate) mod graphics;
pub(crate) mod imaging;
pub(crate) mod ime;
pub(crate) mod input;
mod object;
pub(crate) mod power;
pub(crate) mod printing;
pub(crate) mod shell;
pub(crate) mod spelling;
pub(crate) mod system;
pub(crate) mod taskbar;
mod text_source;
pub(crate) mod toast;
pub(crate) mod window;

pub(crate) fn report_callback_panic(boundary: &str) {
    eprintln!("choscorui: a panic stopped at the {boundary} callback boundary");
}

#[cfg(test)]
fn declarations() -> checks::Declarations {
    macro_rules! gather {
        ($list:ident from $($module:ident),*) => {
            [$($module::$list()),*].into_iter().flatten().collect()
        };
    }
    checks::Declarations {
        headers: vec![
            "dwmapi.h",
            "shellscalingapi.h",
            "shobjidl.h",
            "psapi.h",
            "imm.h",
            "d3d11.h",
            "dxgi1_2.h",
            "d2d1_1.h",
            "d2d1effects.h",
            "dwrite_3.h",
            "wincodec.h",
            "shlobj.h",
            "shlwapi.h",
            "spellcheck.h",
            "roapi.h",
            "winstring.h",
            "commdlg.h",
            "documenttarget.h",
            "ocidl.h",
            "prntvpt.h",
            "uiautomation.h",
        ],
        functions: gather!(functions from automation, printing, com, clipboard, drag, power, shell, spelling, taskbar, toast, imaging, fiber, display, ime, input, system, window, graphics, direct2d, direct_write),
        structs: gather!(structs from automation, printing, imaging, drag, power, shell, taskbar, display, ime, input, system, window, graphics, direct2d, direct_write),
        constants: gather!(constants from automation, printing, clipboard, drag, power, shell, spelling, taskbar, imaging, display, ime, input, system, window, graphics, direct2d, direct_write),
        interfaces: gather!(interfaces from automation, printing, drag, shell, spelling, taskbar, imaging, graphics, direct2d, direct_write),
    }
}
