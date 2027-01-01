mod macros;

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
pub(crate) mod power;
pub(crate) mod shell;
pub(crate) mod system;
mod text_source;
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
        ],
        functions: gather!(functions from com, clipboard, drag, power, shell, imaging, fiber, display, ime, input, system, window, graphics, direct2d, direct_write),
        structs: gather!(structs from drag, power, shell, display, ime, input, system, window, graphics, direct2d, direct_write),
        constants: gather!(constants from clipboard, drag, power, shell, imaging, display, ime, input, system, window, graphics, direct2d, direct_write),
        interfaces: gather!(interfaces from drag, shell, imaging, graphics, direct2d, direct_write),
    }
}
