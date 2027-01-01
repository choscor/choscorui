use super::com::Guid;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

pub(super) trait CValue: Sized {
    fn value() -> String;

    fn pointer() -> String {
        format!("pointer<{}>()", size_of::<Self>())
    }
}

macro_rules! numbers {
    ($($ty:ty => $kind:literal),* $(,)?) => {$(
        impl CValue for $ty {
            fn value() -> String {
                format!("{}<{}>()", $kind, size_of::<Self>())
            }
        }
    )*};
}

numbers!(
    u8 => "integer", i8 => "integer", u16 => "integer", i16 => "integer", u32 => "integer",
    i32 => "integer", u64 => "integer", i64 => "integer", usize => "integer",
    isize => "integer", f32 => "real", f64 => "real",
    super::com::HResult => "integer",
);

impl<T: CValue> CValue for *const T {
    fn value() -> String {
        T::pointer()
    }
}

impl<T: CValue> CValue for *mut T {
    fn value() -> String {
        T::pointer()
    }
}

impl CValue for std::ffi::c_void {
    fn value() -> String {
        unreachable!("a void is always behind a pointer")
    }

    fn pointer() -> String {
        "pointer<0>()".to_owned()
    }
}

impl CValue for [f32; 6] {
    fn value() -> String {
        unreachable!("an array is always behind a pointer")
    }
}

impl<F> CValue for Option<F> {
    fn value() -> String {
        "nullptr".to_owned()
    }
}

impl CValue for Guid {
    fn value() -> String {
        "GUID{}".to_owned()
    }
}

pub(super) struct Function {
    pub(super) name: &'static str,
    pub(super) arguments: Vec<String>,
    pub(super) returned: usize,
}

pub(super) struct Struct {
    pub(super) name: &'static str,
    pub(super) size: usize,
    pub(super) fields: Vec<(&'static str, usize, usize)>,
}

pub(super) struct Constant {
    pub(super) name: &'static str,
    pub(super) value: i64,
}

pub(super) struct InterfaceItem {
    pub(super) name: &'static str,
    pub(super) iid: Guid,
    pub(super) methods: Vec<Method>,
}

pub(super) struct Method {
    pub(super) name: &'static str,
    pub(super) slot: usize,
    pub(super) arguments: Vec<String>,
    pub(super) returned: usize,
}

#[derive(Default)]
pub(super) struct Declarations {
    pub(super) headers: Vec<&'static str>,
    pub(super) functions: Vec<Function>,
    pub(super) structs: Vec<Struct>,
    pub(super) constants: Vec<Constant>,
    pub(super) interfaces: Vec<InterfaceItem>,
}

const PRELUDE: &str = r#"
#include <cstdio>
#include <cstring>
#include <type_traits>
#include <utility>

extern "C" BOOLEAN NTAPI RtlDllShutdownInProgress(void);
extern "C" HRESULT WINAPI SHDoDragDrop(HWND, IDataObject *, IDropSource *, DWORD, DWORD *);

extern "C" BOOL WINAPI UiaClientsAreListening(void);
#ifndef UIA_IsReadOnlyAttributeId
static const long UIA_IsReadOnlyAttributeId = 40015;
#endif
#ifndef __IRawElementProviderSimple2_INTERFACE_DEFINED__
struct IRawElementProviderSimple2 : IRawElementProviderSimple {
    virtual HRESULT STDMETHODCALLTYPE ShowContextMenu() = 0;
};
__CRT_UUID_DECL(IRawElementProviderSimple2, 0xa0a839a9, 0x8da1, 0x4a82, 0x80, 0x6a, 0x8e, 0x0d,
    0x44, 0xe7, 0x9f, 0x56)
#endif

template <class T, class = void> struct pointee { static constexpr size_t size = 0; };
template <class T> struct pointee<T, std::void_t<decltype(sizeof(T))>> {
    static constexpr size_t size = std::is_function<T>::value ? 0 : sizeof(T);
};
template <> struct pointee<void, void> { static constexpr size_t size = 0; };
template <> struct pointee<const void, void> { static constexpr size_t size = 0; };

template <size_t N> struct pointer {
    template <class T, class = std::enable_if_t<N == 0 || pointee<T>::size == 0
        || pointee<T>::size == N>> operator T*() const { return nullptr; }
    template <class T, class = std::enable_if_t<std::is_same<T, GUID>::value && N == 16>>
        operator const T&() const { static const T value = {}; return value; }
};
template <size_t N> struct integer {
    template <class T, class = std::enable_if_t<(std::is_integral<T>::value
        || std::is_enum<T>::value) && sizeof(T) == N>> operator T() const { return T(); }
};
template <size_t N> struct real {
    template <class T, class = std::enable_if_t<std::is_floating_point<T>::value
        && sizeof(T) == N>> operator T() const { return T(); }
};

static int called;
static int failures;
template <int N> static LRESULT STDMETHODCALLTYPE slot(void*) { called = N; return 0; }
static void* table[256];
template <int... N> static void fill(std::integer_sequence<int, N...>) {
    (void)std::initializer_list<int>{(table[N] = reinterpret_cast<void*>(&slot<N>), 0)...};
}
struct Fake { void** methods; };
static Fake fake = {table};
template <class T> static T* object() { return reinterpret_cast<T*>(&fake); }
static void expect(const char* name, int wanted) {
    if (called != wanted) {
        std::printf("%s is in slot %d, not %d\n", name, called, wanted);
        ++failures;
    }
}
static void same(const char* name, const GUID& left, const GUID& right) {
    if (std::memcmp(&left, &right, sizeof(GUID)) != 0) {
        std::printf("%s has a different identifier\n", name);
        ++failures;
    }
}
"#;

fn guid(value: Guid) -> String {
    let tail: Vec<String> = value.data4.iter().map(|byte| format!("{byte}")).collect();
    format!(
        "GUID{{{}u, {}, {}, {{{}}}}}",
        value.data1,
        value.data2,
        value.data3,
        tail.join(", ")
    )
}

fn source(declarations: &Declarations) -> String {
    let mut text = String::from(
        "#define UNICODE\n#define _UNICODE\n#define NOMINMAX\n#define INITGUID\n\
         #define _WIN32_WINNT 0x0A00\n#define WINVER 0x0A00\n#define NTDDI_VERSION 0x0A000008\n\
         #include <windows.h>\n#include <windowsx.h>\n",
    );
    for header in &declarations.headers {
        let _ = writeln!(text, "#include <{header}>");
    }
    text.push_str(PRELUDE);
    for item in &declarations.structs {
        let name = item.name;
        let _ = writeln!(
            text,
            "static_assert(sizeof({name}) == {}, \"{name}\");",
            item.size
        );
        for (field, offset, size) in &item.fields {
            let field = field.trim_start_matches("r#");
            let _ = writeln!(
                text,
                "static_assert(offsetof({name}, {field}) == {offset} \
                 && sizeof({name}::{field}) == {size}, \"{name}.{field}\");"
            );
        }
    }
    for constant in &declarations.constants {
        let (name, value) = (constant.name, constant.value);
        let _ = writeln!(
            text,
            "static_assert((long long)({name}) == {value}LL \
             || (long long)(unsigned)(long long)({name}) == {value}LL, \"{name}\");"
        );
    }
    for function in &declarations.functions {
        let (name, arguments) = (function.name, function.arguments.join(", "));
        let returned = match function.returned {
            0 => format!("std::is_void<decltype({name}({arguments}))>::value"),
            size => format!("sizeof(decltype({name}({arguments}))) == {size}"),
        };
        let _ = writeln!(text, "static_assert({returned}, \"{name}\");");
    }
    text.push_str("int main() {\n    fill(std::make_integer_sequence<int, 256>());\n");
    for item in &declarations.interfaces {
        let name = item.name;
        let _ = writeln!(
            text,
            "    same(\"{name}\", __uuidof({name}), {});",
            guid(item.iid)
        );
        for method in &item.methods {
            let call = format!(
                "object<{name}>()->{}({})",
                method.name,
                method.arguments.join(", ")
            );
            let call = match method.returned {
                0 => format!("{call};"),
                size => format!(
                    "{{ auto value = {call}; \
                     static_assert(sizeof(value) == {size}, \"{name}::{} result\"); (void)value; }}",
                    method.name
                ),
            };
            let _ = writeln!(
                text,
                "    called = -1; {call} expect(\"{name}::{}\", {});",
                method.name, method.slot
            );
        }
    }
    text.push_str("    return failures != 0;\n}\n");
    text
}

fn compiler() -> String {
    std::env::var("CHOSCORUI_WINDOWS_CXX").unwrap_or_else(|_| "g++".to_owned())
}

fn check(name: &str, declarations: &Declarations) -> Result<(), String> {
    let folder = std::env::temp_dir().join(format!(
        "choscorui-windows-check-{name}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let result = compile_and_run(&folder, declarations);
    let _ = std::fs::remove_dir_all(&folder);
    result
}

fn compile_and_run(folder: &Path, declarations: &Declarations) -> Result<(), String> {
    std::fs::write(folder.join("check.cpp"), source(declarations))
        .map_err(|error| error.to_string())?;
    let compiler = compiler();
    let mut command = Command::new(&compiler);
    command.current_dir(folder);
    if compiler.ends_with("cl") || compiler.ends_with("cl.exe") {
        command.args(["/nologo", "/std:c++17", "/EHsc", "/Od", "/W3"]);
        command.arg("check.cpp").arg("/Fe:check.exe");
    } else {
        command.args(["-std=c++17", "-O0", "-w", "-Wno-invalid-offsetof"]);
        command.args(["-static", "-o", "check.exe", "check.cpp"]);
    }
    let output = command.output().map_err(|error| {
        format!("{compiler} did not start ({error}). Install a C++ compiler for Windows")
    })?;
    if !output.status.success() {
        return Err(format!(
            "the declarations do not match the headers.\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let output = Command::new(folder.join("check.exe"))
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

fn crate_declarations() -> Declarations {
    super::declarations()
}

#[test]
fn bindings_match_the_headers() {
    if let Err(report) = check("bindings", &crate_declarations()) {
        panic!("{report}");
    }
}

#[test]
fn a_changed_declaration_fails_and_names_the_item() {
    let all = crate_declarations();
    let headers = all.headers.clone();
    let only = |change: Declarations| Declarations {
        headers: headers.clone(),
        ..change
    };
    let mut function = crate_declarations().functions.swap_remove(0);
    function.arguments.push(u32::value());
    let mut changed = crate_declarations().structs.swap_remove(0);
    changed.size += 8;
    let mut constant = crate_declarations().constants.swap_remove(0);
    constant.value += 1;
    let mut interface = crate_declarations()
        .interfaces
        .into_iter()
        .find(|item| !item.methods.is_empty())
        .unwrap();
    interface.methods[0].slot += 1;
    let cases = [
        (
            function.name,
            only(Declarations {
                functions: vec![function],
                ..Declarations::default()
            }),
        ),
        (
            changed.name,
            only(Declarations {
                structs: vec![changed],
                ..Declarations::default()
            }),
        ),
        (
            constant.name,
            only(Declarations {
                constants: vec![constant],
                ..Declarations::default()
            }),
        ),
        (
            interface.methods[0].name,
            only(Declarations {
                interfaces: vec![interface],
                ..Declarations::default()
            }),
        ),
    ];
    std::thread::scope(|scope| {
        for (name, declarations) in &cases {
            scope.spawn(move || {
                let report = check(name, declarations).unwrap_err();
                assert!(report.contains(name), "{report}");
            });
        }
    });
}
