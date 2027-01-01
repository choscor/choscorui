use super::com::{
    E_INVALIDARG, E_POINTER, Guid, HResult, Interface, S_OK, Unknown, borrowed, created,
};
use super::macros::{constants, functions, interface_types, structs};
use super::object::{Base, Face, Table, object, value};
use super::report_callback_panic;
use super::system::text;
use super::window::{Hwnd, Message};
use crate::accessibility::{Element, End, Pattern, Refusal, Step, TextRange, Value};
use choscorui_core::AnnouncementPriority;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::panic::{AssertUnwindSafe, catch_unwind};

functions! {
    link "oleaut32" {
        fn SafeArrayCreateVector(vt: u16, lLbound: i32, cElements: u32) -> *mut c_void;
        fn SafeArrayPutElement(
            psa: *mut c_void,
            rgIndices: *mut i32,
            pv: *mut c_void,
        ) -> HResult;
        fn SysAllocStringLen(strIn: *const u16, ui: u32) -> *mut u16;
        fn SysFreeString(bstrString: *mut u16);
        fn SysStringLen(pbstr: *mut u16) -> u32;
        fn VariantClear(pvarg: *mut VARIANT) -> HResult;
    }
    link as "raw-dylib" "uiautomationcore" {
        fn UiaClientsAreListening() -> i32;
        fn UiaDisconnectProvider(elprov: *mut c_void) -> HResult;
        fn UiaGetReservedNotSupportedValue(value: *mut *mut c_void) -> HResult;
        fn UiaHostProviderFromHwnd(hwnd: *mut c_void, elprov: *mut *mut c_void) -> HResult;
        fn UiaRaiseAutomationEvent(provider: *mut c_void, id: i32) -> HResult;
        fn UiaRaiseAutomationPropertyChangedEvent(
            provider: *mut c_void,
            id: i32,
            oldValue: VARIANT,
            newValue: VARIANT,
        ) -> HResult;
        fn UiaRaiseNotificationEvent(
            provider: *mut c_void,
            notification_kind: NotificationKind,
            notification_processing: NotificationProcessing,
            display_str: *mut u16,
            activity_id: *mut u16,
        ) -> HResult;
        fn UiaRaiseStructureChangedEvent(
            provider: *mut c_void,
            struct_change_type: StructureChangeType,
            runtime_id: *mut i32,
            runtime_id_len: i32,
        ) -> HResult;
        fn UiaReturnRawElementProvider(
            hwnd: *mut c_void,
            wParam: usize,
            lParam: isize,
            elprov: *mut c_void,
        ) -> isize;
    }
}

structs! {
    struct VARIANT {
        vt: u16,
        wReserved1: u16,
        wReserved2: u16,
        wReserved3: u16,
        llVal: i64,
        pRecInfo: *mut c_void,
    }
    struct UiaPoint {
        x: f64,
        y: f64,
    }
    struct UiaRect {
        left: f64,
        top: f64,
        width: f64,
        height: f64,
    }
}

constants! {
    ExpandCollapseState_Collapsed: i32 = 0;
    ExpandCollapseState_Expanded: i32 = 1;
    NavigateDirection_FirstChild: i32 = 3;
    NavigateDirection_LastChild: i32 = 4;
    NavigateDirection_NextSibling: i32 = 1;
    NavigateDirection_Parent: i32 = 0;
    NavigateDirection_PreviousSibling: i32 = 2;
    NotificationKind_Other: i32 = 4;
    NotificationProcessing_All: i32 = 2;
    NotificationProcessing_ImportantAll: i32 = 0;
    NotificationProcessing_MostRecent: i32 = 3;
    ProviderOptions_ServerSideProvider: i32 = 2;
    ProviderOptions_UseComThreading: i32 = 0x20;
    RowOrColumnMajor_RowMajor: i32 = 0;
    StructureChangeType_ChildrenInvalidated: i32 = 2;
    SupportedTextSelection_Single: i32 = 1;
    TextPatternRangeEndpoint_Start: i32 = 0;
    UIA_AriaRolePropertyId: i32 = 30101;
    UIA_AutomationFocusChangedEventId: i32 = 20005;
    UIA_ButtonControlTypeId: i32 = 50000;
    UIA_CheckBoxControlTypeId: i32 = 50002;
    UIA_ComboBoxControlTypeId: i32 = 50003;
    UIA_ControlTypePropertyId: i32 = 30003;
    UIA_ControllerForPropertyId: i32 = 30104;
    UIA_DataGridControlTypeId: i32 = 50028;
    UIA_DataItemControlTypeId: i32 = 50029;
    UIA_DescribedByPropertyId: i32 = 30105;
    UIA_EditControlTypeId: i32 = 50004;
    UIA_ExpandCollapseExpandCollapseStatePropertyId: i32 = 30070;
    UIA_ExpandCollapsePatternId: i32 = 10005;
    UIA_FrameworkIdPropertyId: i32 = 30024;
    UIA_GridItemPatternId: i32 = 10007;
    UIA_GridPatternId: i32 = 10006;
    UIA_GroupControlTypeId: i32 = 50026;
    UIA_HasKeyboardFocusPropertyId: i32 = 30008;
    UIA_HeaderItemControlTypeId: i32 = 50035;
    UIA_HelpTextPropertyId: i32 = 30013;
    UIA_HyperlinkControlTypeId: i32 = 50005;
    UIA_ImageControlTypeId: i32 = 50006;
    UIA_InvokePatternId: i32 = 10000;
    UIA_IsContentElementPropertyId: i32 = 30017;
    UIA_IsControlElementPropertyId: i32 = 30016;
    UIA_IsDataValidForFormPropertyId: i32 = 30103;
    UIA_IsDialogPropertyId: i32 = 30174;
    UIA_IsEnabledPropertyId: i32 = 30010;
    UIA_IsKeyboardFocusablePropertyId: i32 = 30009;
    UIA_IsOffscreenPropertyId: i32 = 30022;
    UIA_IsPasswordPropertyId: i32 = 30019;
    UIA_IsReadOnlyAttributeId: i32 = 40015;
    UIA_LabeledByPropertyId: i32 = 30018;
    UIA_ListControlTypeId: i32 = 50008;
    UIA_ListItemControlTypeId: i32 = 50007;
    UIA_MenuBarControlTypeId: i32 = 50010;
    UIA_MenuControlTypeId: i32 = 50009;
    UIA_MenuItemControlTypeId: i32 = 50011;
    UIA_NamePropertyId: i32 = 30005;
    UIA_PaneControlTypeId: i32 = 50033;
    UIA_PositionInSetPropertyId: i32 = 30152;
    UIA_ProgressBarControlTypeId: i32 = 50012;
    UIA_RadioButtonControlTypeId: i32 = 50013;
    UIA_RangeValuePatternId: i32 = 10003;
    UIA_RangeValueValuePropertyId: i32 = 30047;
    UIA_ScrollBarControlTypeId: i32 = 50014;
    UIA_SelectionItemIsSelectedPropertyId: i32 = 30079;
    UIA_SelectionItemPatternId: i32 = 10010;
    UIA_SelectionItem_ElementSelectedEventId: i32 = 20012;
    UIA_SelectionPatternId: i32 = 10001;
    UIA_SizeOfSetPropertyId: i32 = 30153;
    UIA_SliderControlTypeId: i32 = 50015;
    UIA_SpinnerControlTypeId: i32 = 50016;
    UIA_StatusBarControlTypeId: i32 = 50017;
    UIA_TabControlTypeId: i32 = 50018;
    UIA_TabItemControlTypeId: i32 = 50019;
    UIA_TableItemPatternId: i32 = 10013;
    UIA_TablePatternId: i32 = 10012;
    UIA_TextControlTypeId: i32 = 50020;
    UIA_TextPatternId: i32 = 10014;
    UIA_Text_TextChangedEventId: i32 = 20015;
    UIA_Text_TextSelectionChangedEventId: i32 = 20014;
    UIA_TogglePatternId: i32 = 10015;
    UIA_ToggleToggleStatePropertyId: i32 = 30086;
    UIA_ToolBarControlTypeId: i32 = 50021;
    UIA_ToolTipControlTypeId: i32 = 50022;
    UIA_TreeControlTypeId: i32 = 50023;
    UIA_TreeItemControlTypeId: i32 = 50024;
    UIA_ValueIsReadOnlyPropertyId: i32 = 30046;
    UIA_ValuePatternId: i32 = 10002;
    UIA_ValueValuePropertyId: i32 = 30045;
    UiaAppendRuntimeId: i32 = 3;
    UiaRootObjectId: i32 = -25;
    VT_ARRAY: u16 = 0x2000;
    VT_BOOL: u16 = 11;
    VT_BSTR: u16 = 8;
    VT_I4: u16 = 3;
    VT_R8: u16 = 5;
    VT_UNKNOWN: u16 = 13;
}

macro_rules! enumerations {
    ($($name:ident),* $(,)?) => {$(
        #[repr(transparent)]
        pub(super) struct $name(i32);

        #[cfg(test)]
        impl super::checks::CValue for $name {
            fn value() -> String {
                concat!("static_cast<enum ", stringify!($name), ">(0)").to_owned()
            }
        }
    )*};
}

enumerations!(
    NotificationKind,
    NotificationProcessing,
    StructureChangeType
);

interface_types! {
    interface OwnRange: Unknown = "3b0c5d5a-0c8e-4f0e-9a43-5d0f9f7f1c52" {}
}

const GONE: HResult = HResult(0x8004_0201_u32 as i32);
const NOT_ENABLED: HResult = HResult(0x8004_0200_u32 as i32);
const INVALID_OPERATION: HResult = HResult(0x8013_1509_u32 as i32);

impl From<Refusal> for HResult {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Gone => GONE,
            Refusal::Disabled => NOT_ENABLED,
            Refusal::Invalid => INVALID_OPERATION,
        }
    }
}

fn string(text: &str) -> *mut u16 {
    let units: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the text has the stated length.
    unsafe { SysAllocStringLen(units.as_ptr(), units.len() as u32) }
}

/// # Safety
///
/// `text` must be null or a live string of the automation library.
unsafe fn string_units(text: *mut u16) -> String {
    // SAFETY: null has no units.
    let length = unsafe { SysStringLen(text) };
    if length == 0 {
        return String::new();
    }
    // SAFETY: the string has the stated length.
    let units = unsafe { std::slice::from_raw_parts(text, length as usize) };
    String::from_utf16_lossy(units)
}

/// # Safety
///
/// `text` must be null or a live text that ends with a zero.
unsafe fn terminated(text_start: *const u16) -> Option<String> {
    if text_start.is_null() {
        return None;
    }
    let mut length = 0;
    loop {
        // SAFETY: the text has not ended yet.
        let place = unsafe { text_start.add(length) };
        // SAFETY: as above.
        if unsafe { *place } == 0 {
            break;
        }
        length += 1;
    }
    // SAFETY: the text has the units that the loop counted.
    let units = unsafe { std::slice::from_raw_parts(text_start, length) };
    Some(text(units))
}

fn given(object: Option<Unknown>) -> *mut c_void {
    object.map_or(std::ptr::null_mut(), |object| {
        ManuallyDrop::new(object).as_raw()
    })
}

fn vector<T: Copy>(kind: u16, items: &[T], place: impl Fn(&T) -> *mut c_void) -> *mut c_void {
    // SAFETY: the kind is one of the kinds of this module.
    let array = unsafe { SafeArrayCreateVector(kind, 0, items.len() as u32) };
    if !array.is_null() {
        for (index, item) in (0_i32..).zip(items) {
            let mut index = index;
            // SAFETY: the array has a place for each item, and the item has the
            // kind of the array.
            unsafe { SafeArrayPutElement(array, &raw mut index, place(item)) };
        }
    }
    array
}

fn numbers<T: Copy>(kind: u16, items: &[T]) -> *mut c_void {
    vector(kind, items, |item| (&raw const *item).cast_mut().cast())
}

fn objects(objects: &[Unknown]) -> *mut c_void {
    let raw: Vec<*mut c_void> = objects.iter().map(Interface::as_raw).collect();
    vector(VT_UNKNOWN, &raw, |object| *object)
}

fn elements(elements: &[Element]) -> *mut c_void {
    let providers: Vec<Unknown> = elements.iter().filter_map(provider).collect();
    objects(&providers)
}

fn variant(value: Value) -> VARIANT {
    let (vt, bits) = match value {
        Value::Nothing => (0, 0),
        Value::Bool(value) => (VT_BOOL, if value { 0xFFFF } else { 0 }),
        Value::Int(value) => (VT_I4, i64::from(value)),
        Value::Real(value) => (VT_R8, value.to_bits() as i64),
        Value::Text(value) => (VT_BSTR, string(&value) as i64),
        Value::Element(value) => (VT_UNKNOWN, given(provider(&value)) as i64),
        Value::Elements(value) => (VT_UNKNOWN | VT_ARRAY, elements(&value) as i64),
    };
    VARIANT {
        vt,
        llVal: bits,
        ..VARIANT::default()
    }
}

trait Answer {
    type Raw;

    fn nothing() -> Self::Raw;
    fn raw(self) -> Self::Raw;
}

macro_rules! answers {
    ($($ty:ty => $raw:ty, $nothing:expr, |$value:ident| $convert:expr;)*) => {$(
        impl Answer for $ty {
            type Raw = $raw;

            fn nothing() -> $raw {
                $nothing
            }

            fn raw(self) -> $raw {
                let $value = self;
                $convert
            }
        }
    )*};
}

struct Strings(String);
struct Ints(Vec<i32>);
struct Reals(Vec<f64>);

answers! {
    bool => i32, 0, |value| i32::from(value);
    i32 => i32, 0, |value| value;
    f64 => f64, 0.0, |value| value;
    [f64; 4] => UiaRect, UiaRect::default(), |value| {
        let [left, top, width, height] = value;
        UiaRect { left, top, width, height }
    };
    Option<Unknown> => *mut c_void, std::ptr::null_mut(), |value| given(value);
    Option<Element> => *mut c_void, std::ptr::null_mut(), |value| {
        given(value.as_ref().and_then(provider))
    };
    Option<TextRange> => *mut c_void, std::ptr::null_mut(), |value| {
        given(value.and_then(range_provider))
    };
    Vec<Element> => *mut c_void, std::ptr::null_mut(), |value| elements(&value);
    Vec<TextRange> => *mut c_void, std::ptr::null_mut(), |value| {
        let ranges: Vec<Unknown> = value.into_iter().filter_map(range_provider).collect();
        objects(&ranges)
    };
    Option<Ints> => *mut c_void, std::ptr::null_mut(), |value| {
        value.map_or(std::ptr::null_mut(), |value| numbers(VT_I4, &value.0))
    };
    Reals => *mut c_void, std::ptr::null_mut(), |value| numbers(VT_R8, &value.0);
    Strings => *mut u16, std::ptr::null_mut(), |value| string(&value.0);
    Value => VARIANT, VARIANT::default(), |value| variant(value);
}

fn guarded<T>(run: impl FnOnce() -> Result<T, HResult>) -> Result<T, HResult> {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| {
        report_callback_panic("accessibility");
        Err(super::com::E_FAIL)
    })
}

#[cfg(test)]
type Arguments = Vec<String>;

macro_rules! methods {
    ($target:ty {$(
        fn $name:ident($($arg:ident: $ty:ty),*) $(-> $answer:ty)? = $run:expr;
    )*}) => {$(
        methods!(@method $target, $name, ($($arg: $ty),*), ($($answer)?), $run);
    )*};
    (@method $target:ty, $name:ident, ($($arg:ident: $ty:ty),*), ($answer:ty), $run:expr) => {
        unsafe extern "system" fn $name(
            this: *mut Face<$target>,
            $($arg: $ty,)*
            result: *mut <$answer as Answer>::Raw,
        ) -> HResult {
            if result.is_null() {
                return E_POINTER;
            }
            // SAFETY: the caller has a reference, so the object is live.
            let target: &$target = unsafe { value(this) };
            let run: fn(&$target, $($ty),*) -> Result<$answer, HResult> = $run;
            let (raw, code) = match guarded(|| run(target, $($arg),*).map(Answer::raw)) {
                Ok(raw) => (raw, S_OK),
                Err(code) => (<$answer>::nothing(), code),
            };
            // SAFETY: the caller passes valid storage.
            unsafe { result.write(raw) };
            code
        }

        methods!(@arguments $name, $($ty,)* *mut <$answer as Answer>::Raw);
    };
    (@method $target:ty, $name:ident, ($($arg:ident: $ty:ty),*), (), $run:expr) => {
        unsafe extern "system" fn $name(this: *mut Face<$target>, $($arg: $ty),*) -> HResult {
            // SAFETY: the caller has a reference, so the object is live.
            let target: &$target = unsafe { value(this) };
            let run: fn(&$target, $($ty),*) -> Result<(), HResult> = $run;
            guarded(|| run(target, $($arg),*)).err().unwrap_or(S_OK)
        }

        methods!(@arguments $name, $($ty),*);
    };
    (@arguments $name:ident, $($ty:ty),*) => {
        #[cfg(test)]
        mod $name {
            use super::*;

            pub(super) fn arguments() -> Arguments {
                vec![$(<$ty as crate::ffi::checks::CValue>::value()),*]
            }
        }
    };
}

#[repr(C)]
struct Methods<T, const COUNT: usize> {
    base: Base<T>,
    own: [*const c_void; COUNT],
    interfaces: &'static [Guid],
}

// SAFETY: a method table has only identifiers and pointers to functions.
unsafe impl<T, const COUNT: usize> Sync for Methods<T, COUNT> {}

macro_rules! tables {
    ($(
        $table:ident: $target:ty as $name:ident = $iid:literal
            $(, $parent:ident = $parent_iid:literal)* {
            $($header:ident = $method:ident,)*
        }
    )*) => {
        $(
            static $table: Methods<$target, { [$(stringify!($method)),*].len() }> = Methods {
                base: Base::new(),
                own: [$($method as *const c_void),*],
                interfaces: &[Guid::parse($iid) $(, Guid::parse($parent_iid))*],
            };
        )*

        #[cfg(test)]
        pub(super) fn interfaces() -> Vec<super::checks::InterfaceItem> {
            use super::checks::{InterfaceItem, Method};
            let base_slots = size_of::<Base<()>>() / size_of::<usize>();
            vec![$(
                InterfaceItem {
                    name: stringify!($name),
                    iid: Guid::parse($iid),
                    methods: [$((stringify!($header), $method::arguments()),)*]
                        .into_iter()
                        .zip(base_slots..)
                        .map(|((name, arguments), slot)| Method {
                            name,
                            slot,
                            arguments,
                            returned: size_of::<HResult>(),
                        })
                        .collect(),
                },
                $(InterfaceItem {
                    name: stringify!($parent),
                    iid: Guid::parse($parent_iid),
                    methods: Vec::new(),
                },)*
            )*]
        }
    };
}

type Done<T> = Result<T, HResult>;

methods! { Element {
    fn options() -> i32 =
        |_| Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading);
    fn pattern(id: i32) -> Option<Unknown> = |element, id| Ok(pattern_provider(element, id));
    fn property(id: i32) -> Value = |element, id| Ok(element.property(id)?);
    fn host() -> Option<Unknown> = |element| {
        let Some(window) = element.hwnd().filter(|_| element.is_root()) else {
            return Ok(None);
        };
        let call = |host: *mut *mut c_void| {
            // SAFETY: the window is live, and the result is storage.
            unsafe { UiaHostProviderFromHwnd(window.raw(), host) }
        };
        // SAFETY: a success stores a new reference.
        unsafe { created(call) }.map(Some)
    };
    fn context_menu() = |element| Ok(element.show_menu()?);

    fn navigate(direction: i32) -> Option<Element> = |element, direction| {
        let steps = [
            (NavigateDirection_Parent, Step::Parent),
            (NavigateDirection_NextSibling, Step::Next),
            (NavigateDirection_PreviousSibling, Step::Previous),
            (NavigateDirection_FirstChild, Step::First),
            (NavigateDirection_LastChild, Step::Last),
        ];
        let step = steps.iter().find(|(known, _)| *known == direction);
        Ok(element.step(step.ok_or(E_INVALIDARG)?.1)?)
    };
    fn runtime_id() -> Option<Ints> = |element| {
        let id = element.runtime_id();
        Ok(id.map(|[low, high]| Ints(vec![UiaAppendRuntimeId, low, high])))
    };
    fn bounds() -> [f64; 4] = |element| Ok(element.bounds()?);
    fn embedded_roots() -> Option<Unknown> = |_| Ok(None);
    fn focus() = |element| Ok(element.focus()?);
    fn root() -> Root = |element| Ok(Root(element.root()));

    fn from_point(x: f64, y: f64) -> Option<Element> = |element, x, y| Ok(element.at(x, y));
    fn focused() -> Option<Element> = |element| Ok(element.focused());

    fn invoke() = |element| Ok(element.activate()?);
    fn toggle_state() -> bool = |element| Ok(element.is_toggled()?);
    fn expand() = |element| Ok(element.set_expanded(true)?);
    fn collapse() = |element| Ok(element.set_expanded(false)?);
    fn expand_state() -> i32 = |element| {
        Ok(if element.is_expanded()? {
            ExpandCollapseState_Expanded
        } else {
            ExpandCollapseState_Collapsed
        })
    };
    fn select() = |element| Ok(element.select()?);
    fn unselect() = |_| Err(INVALID_OPERATION);
    fn is_selected() -> bool = |element| Ok(element.is_selected()?);
    fn selection_container() -> Option<Element> = |element| Ok(element.selection_container()?);
    fn selection() -> Vec<Element> = |element| Ok(element.selection()?);
    fn never() -> bool = |_| Ok(false);
    fn set_number(value: f64) = |element, value| {
        let range = element.range()?;
        if !(range.minimum..=range.maximum).contains(&value) {
            return Err(E_INVALIDARG);
        }
        Ok(element.set_value(value.to_string())?)
    };
    fn number() -> f64 = |element| Ok(element.range()?.value);
    fn is_read_only() -> bool = |element| Ok(element.is_read_only()?);
    fn maximum() -> f64 = |element| Ok(element.range()?.maximum);
    fn minimum() -> f64 = |element| Ok(element.range()?.minimum);
    fn change() -> f64 = |element| Ok(element.range()?.step);
    fn set_text(text: *const u16) = |element, text| {
        // SAFETY: the caller passes null or a text that ends with a zero.
        let text = unsafe { terminated(text) };
        Ok(element.set_value(text.ok_or(E_INVALIDARG)?)?)
    };
    fn text_value() -> Strings = |element| Ok(Strings(element.value()?));
    fn cell(row: i32, column: i32) -> Option<Element> = |element, row, column| {
        element.grid_cell(row, column).map_err(|refusal| match refusal {
            Refusal::Invalid => E_INVALIDARG,
            other => other.into(),
        })
    };
    fn row_count() -> i32 = |element| Ok(element.grid_size()?[0]);
    fn column_count() -> i32 = |element| Ok(element.grid_size()?[1]);
    fn row() -> i32 = |element| Ok(element.grid_place()?.1[0]);
    fn column() -> i32 = |element| Ok(element.grid_place()?.1[1]);
    fn one() -> i32 = |_| Ok(1);
    fn grid() -> Option<Element> = |element| Ok(Some(element.grid_place()?.0));
    fn no_headers() -> Vec<Element> = |_| Ok(Vec::new());
    fn column_headers() -> Vec<Element> = |element| Ok(element.column_headers()?);
    fn row_major() -> i32 = |_| Ok(RowOrColumnMajor_RowMajor);
    fn own_headers() -> Vec<Element> = |element| {
        let (table, [_, column]) = element.grid_place()?;
        let header = table.column_headers()?.into_iter().nth(column as usize);
        Ok(header.into_iter().collect())
    };

    fn text_selection() -> Vec<TextRange> = |element| Ok(vec![element.selected_text()?]);
    fn visible_text() -> Vec<TextRange> = |element| Ok(vec![element.whole_text()?]);
    fn text_of_child(_child: *mut c_void) -> Option<TextRange> = |_, _| Err(E_INVALIDARG);
    fn text_at(_point: UiaPoint) -> Option<TextRange> =
        |element, _| Ok(Some(element.selected_text()?));
    fn whole_text() -> Option<TextRange> = |element| Ok(Some(element.whole_text()?));
    fn text_selections() -> i32 = |_| Ok(SupportedTextSelection_Single);
}}

struct Root(Element);

impl Answer for Root {
    type Raw = *mut c_void;

    fn nothing() -> Self::Raw {
        std::ptr::null_mut()
    }

    fn raw(self) -> Self::Raw {
        let root = provider(&self.0);
        let root = root.and_then(|root| root.cast::<FragmentRoot>().ok());
        given(root.map(|root| root.unknown().clone()))
    }
}

interface_types! {
    interface FragmentRoot: Unknown = "620ce2a5-ab8f-40a9-86cb-de3c75599b58" {}
}

fn end(raw: i32) -> End {
    if raw == TextPatternRangeEndpoint_Start {
        End::Start
    } else {
        End::Stop
    }
}

fn with_range<T>(raw: *mut c_void, read: impl FnOnce(&TextRange) -> T) -> Done<T> {
    // SAFETY: the library passes null or a live range.
    let other: Unknown = unsafe { borrowed(raw) }.ok_or(E_INVALIDARG)?;
    let own: OwnRange = other.cast().map_err(|_| E_INVALIDARG)?;
    // SAFETY: only the ranges of this module have this private interface.
    Ok(read(unsafe {
        value(own.as_raw().cast::<Face<TextRange>>())
    }))
}

fn whole_number(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

methods! { TextRange {
    fn copy() -> Option<TextRange> = |range| Ok(Some(range.copy()));
    fn compare(other: *mut c_void) -> bool =
        |range, other| with_range(other, |other| range.same(other));
    fn compare_ends(from: i32, other: *mut c_void, to: i32) -> i32 = |range, from, other, to| {
        let other = with_range(other, |other| other.at(end(to)))?;
        Ok(whole_number(range.at(end(from))) - whole_number(other))
    };
    fn expand_to(unit: i32) = |range, unit| Ok(range.expand(unit)?);
    fn find_attribute(_id: i32, _value: VARIANT, _backward: i32) -> Option<TextRange> =
        |_, _, _, _| Ok(None);
    fn find_text(text: *mut u16, backward: i32, ignore_case: i32) -> Option<TextRange> =
        |range, text, backward, ignore_case| {
            // SAFETY: the caller passes null or a live string.
            let text = unsafe { string_units(text) };
            Ok(range.find(&text, backward != 0, ignore_case != 0)?)
        };
    fn attribute(id: i32) -> Attribute = |range, id| {
        Ok(if id == UIA_IsReadOnlyAttributeId {
            Attribute(Some(range.element.is_read_only()?))
        } else {
            Attribute(None)
        })
    };
    fn rectangles() -> Reals = |range| Ok(Reals(range.rectangles()?));
    fn enclosing() -> Option<Element> = |range| Ok(Some(range.element.clone()));
    fn range_text(limit: i32) -> Strings = |range, limit| Ok(Strings(range.text(limit)?));
    fn shift(unit: i32, count: i32) -> i32 =
        |range, unit, count| Ok(range.shift(unit, count)?);
    fn shift_end(raw: i32, unit: i32, count: i32) -> i32 =
        |range, raw, unit, count| Ok(range.shift_end(end(raw), unit, count)?);
    fn move_end(from: i32, other: *mut c_void, to: i32) = |range, from, other, to| {
        let at = with_range(other, |other| other.at(end(to)))?;
        range.place(end(from), at);
        Ok(())
    };
    fn refuse() = |_| Err(INVALID_OPERATION);
    fn scroll(_top: i32) = |_, _| Ok(());
    fn no_children() -> Vec<Element> = |_| Ok(Vec::new());
}}

struct Attribute(Option<bool>);

impl Answer for Attribute {
    type Raw = VARIANT;

    fn nothing() -> VARIANT {
        VARIANT::default()
    }

    fn raw(self) -> VARIANT {
        if let Some(value) = self.0 {
            return variant(Value::Bool(value));
        }
        // SAFETY: the result is valid storage.
        let call = |mark: *mut *mut c_void| unsafe { UiaGetReservedNotSupportedValue(mark) };
        // SAFETY: a success stores a new reference.
        let mark = unsafe { created(call) }.ok();
        VARIANT {
            vt: VT_UNKNOWN,
            llVal: given(mark) as i64,
            ..VARIANT::default()
        }
    }
}

tables! {
    SIMPLE_TABLE: Element as IRawElementProviderSimple2 = "a0a839a9-8da1-4a82-806a-8e0d44e79f56",
        IRawElementProviderSimple = "d6dd68d1-86fd-4332-8666-9abedea2d24c" {
        get_ProviderOptions = options,
        GetPatternProvider = pattern,
        GetPropertyValue = property,
        get_HostRawElementProvider = host,
        ShowContextMenu = context_menu,
    }
    FRAGMENT_TABLE: Element as IRawElementProviderFragment = "f7063da8-8359-439c-9297-bbc5299a7d87" {
        Navigate = navigate,
        GetRuntimeId = runtime_id,
        get_BoundingRectangle = bounds,
        GetEmbeddedFragmentRoots = embedded_roots,
        SetFocus = focus,
        get_FragmentRoot = root,
    }
    ROOT_TABLE: Element as IRawElementProviderFragmentRoot = "620ce2a5-ab8f-40a9-86cb-de3c75599b58" {
        ElementProviderFromPoint = from_point,
        GetFocus = focused,
    }
    INVOKE_TABLE: Element as IInvokeProvider = "54fcb24b-e18e-47a2-b4d3-eccbe77599a2" {
        Invoke = invoke,
    }
    TOGGLE_TABLE: Element as IToggleProvider = "56d00bd0-c4f4-433c-a836-1a52a57e0892" {
        Toggle = invoke,
        get_ToggleState = toggle_state,
    }
    EXPAND_TABLE: Element as IExpandCollapseProvider = "d847d3a5-cab0-4a98-8c32-ecb45c59ad24" {
        Expand = expand,
        Collapse = collapse,
        get_ExpandCollapseState = expand_state,
    }
    SELECTION_ITEM_TABLE: Element as ISelectionItemProvider = "2acad808-b2d4-452d-a407-91ff1ad167b2" {
        Select = select,
        AddToSelection = select,
        RemoveFromSelection = unselect,
        get_IsSelected = is_selected,
        get_SelectionContainer = selection_container,
    }
    SELECTION_TABLE: Element as ISelectionProvider = "fb8b03af-3bdf-48d4-bd36-1a65793be168" {
        GetSelection = selection,
        get_CanSelectMultiple = never,
        get_IsSelectionRequired = never,
    }
    RANGE_VALUE_TABLE: Element as IRangeValueProvider = "36dc7aef-33e6-4691-afe1-2be7274b3d33" {
        SetValue = set_number,
        get_Value = number,
        get_IsReadOnly = is_read_only,
        get_Maximum = maximum,
        get_Minimum = minimum,
        get_LargeChange = change,
        get_SmallChange = change,
    }
    VALUE_TABLE: Element as IValueProvider = "c7935180-6fb3-4201-b174-7df73adbf64a" {
        SetValue = set_text,
        get_Value = text_value,
        get_IsReadOnly = is_read_only,
    }
    GRID_TABLE: Element as IGridProvider = "b17d6187-0907-464b-a168-0ef17a1572b1" {
        GetItem = cell,
        get_RowCount = row_count,
        get_ColumnCount = column_count,
    }
    GRID_ITEM_TABLE: Element as IGridItemProvider = "d02541f1-fb81-4d64-ae32-f520f8a6dbd1" {
        get_Row = row,
        get_Column = column,
        get_RowSpan = one,
        get_ColumnSpan = one,
        get_ContainingGrid = grid,
    }
    TABLE_TABLE: Element as ITableProvider = "9c860395-97b3-490a-b52a-858cc22af166" {
        GetRowHeaders = no_headers,
        GetColumnHeaders = column_headers,
        get_RowOrColumnMajor = row_major,
    }
    TABLE_ITEM_TABLE: Element as ITableItemProvider = "b9734fa6-771f-4d78-9c90-2517999349cd" {
        GetRowHeaderItems = no_headers,
        GetColumnHeaderItems = own_headers,
    }
    TEXT_TABLE: Element as ITextProvider = "3589c92c-63f3-4367-99bb-ada653b77cf2" {
        GetSelection = text_selection,
        GetVisibleRanges = visible_text,
        RangeFromChild = text_of_child,
        RangeFromPoint = text_at,
        get_DocumentRange = whole_text,
        get_SupportedTextSelection = text_selections,
    }
    TEXT_RANGE_TABLE: TextRange as ITextRangeProvider = "5347ad7b-c355-46f8-aff5-909033582f63" {
        Clone = copy,
        Compare = compare,
        CompareEndpoints = compare_ends,
        ExpandToEnclosingUnit = expand_to,
        FindAttribute = find_attribute,
        FindText = find_text,
        GetAttributeValue = attribute,
        GetBoundingRectangles = rectangles,
        GetEnclosingElement = enclosing,
        GetText = range_text,
        Move = shift,
        MoveEndpointByUnit = shift_end,
        MoveEndpointByRange = move_end,
        Select = refuse,
        AddToSelection = refuse,
        RemoveFromSelection = refuse,
        ScrollIntoView = scroll,
        GetChildren = no_children,
    }
}

static OWN_RANGE_TABLE: Base<TextRange> = Base::new();

fn table<T, const COUNT: usize>(methods: &'static Methods<T, COUNT>) -> Table<T> {
    // SAFETY: the binding check compares the identifiers, the slots, and the
    // arguments of each table with the headers.
    unsafe { Table::new(methods.interfaces, methods) }
}

fn provider(element: &Element) -> Option<Unknown> {
    let simple = table(&SIMPLE_TABLE);
    let fragment = table(&FRAGMENT_TABLE);
    let root = table(&ROOT_TABLE);
    if element.is_root() {
        object(&[simple, fragment, root], element.clone())
    } else {
        object(&[simple, fragment], element.clone())
    }
}

fn range_provider(range: TextRange) -> Option<Unknown> {
    // SAFETY: the private interface has only the base methods.
    let own = unsafe { Table::new(&[OwnRange::IID], &OWN_RANGE_TABLE) };
    object(&[table(&TEXT_RANGE_TABLE), own], range)
}

fn pattern_provider(element: &Element, id: i32) -> Option<Unknown> {
    let patterns = [
        (UIA_InvokePatternId, Pattern::Invoke),
        (UIA_TogglePatternId, Pattern::Toggle),
        (UIA_ExpandCollapsePatternId, Pattern::ExpandCollapse),
        (UIA_SelectionItemPatternId, Pattern::SelectionItem),
        (UIA_SelectionPatternId, Pattern::Selection),
        (UIA_RangeValuePatternId, Pattern::RangeValue),
        (UIA_ValuePatternId, Pattern::Value),
        (UIA_GridPatternId, Pattern::Grid),
        (UIA_GridItemPatternId, Pattern::GridItem),
        (UIA_TablePatternId, Pattern::Table),
        (UIA_TableItemPatternId, Pattern::TableItem),
        (UIA_TextPatternId, Pattern::Text),
    ];
    let (_, pattern) = patterns.into_iter().find(|(known, _)| *known == id)?;
    if !element.has(pattern) {
        return None;
    }
    let methods = match pattern {
        Pattern::Invoke => table(&INVOKE_TABLE),
        Pattern::Toggle => table(&TOGGLE_TABLE),
        Pattern::ExpandCollapse => table(&EXPAND_TABLE),
        Pattern::SelectionItem => table(&SELECTION_ITEM_TABLE),
        Pattern::Selection => table(&SELECTION_TABLE),
        Pattern::RangeValue => table(&RANGE_VALUE_TABLE),
        Pattern::Value => table(&VALUE_TABLE),
        Pattern::Grid => table(&GRID_TABLE),
        Pattern::GridItem => table(&GRID_ITEM_TABLE),
        Pattern::Table => table(&TABLE_TABLE),
        Pattern::TableItem => table(&TABLE_ITEM_TABLE),
        Pattern::Text => table(&TEXT_TABLE),
    };
    object(&[methods], element.clone())
}

pub(crate) fn answer(window: Hwnd, message: &Message, root: &Element) -> Option<isize> {
    if message.lparam as i32 != UiaRootObjectId {
        return None;
    }
    let root = provider(root)?;
    // SAFETY: the window and the provider are live.
    let result = unsafe {
        UiaReturnRawElementProvider(window.raw(), message.wparam, message.lparam, root.as_raw())
    };
    Some(result)
}

pub(crate) fn has_listeners() -> bool {
    // SAFETY: the call has no conditions.
    unsafe { UiaClientsAreListening() != 0 }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    Focus,
    Selected,
    Text,
    TextSelection,
}

pub(crate) fn raise(element: &Element, event: Event) {
    let event = match event {
        Event::Focus => UIA_AutomationFocusChangedEventId,
        Event::Selected => UIA_SelectionItem_ElementSelectedEventId,
        Event::Text => UIA_Text_TextChangedEventId,
        Event::TextSelection => UIA_Text_TextSelectionChangedEventId,
    };
    if let Some(provider) = provider(element) {
        // SAFETY: the provider is live.
        unsafe { UiaRaiseAutomationEvent(provider.as_raw(), event) };
    }
}

pub(crate) fn property_changed(element: &Element, id: i32, old: Value, new: Value) {
    let Some(provider) = provider(element) else {
        return;
    };
    let mut values = [old, new].map(variant);
    // SAFETY: the provider is live, and the values have valid kinds.
    unsafe { UiaRaiseAutomationPropertyChangedEvent(provider.as_raw(), id, values[0], values[1]) };
    for value in &mut values {
        // SAFETY: this function owns the values.
        unsafe { VariantClear(value) };
    }
}

pub(crate) fn children_changed(element: &Element) {
    if let Some(provider) = provider(element) {
        let change = StructureChangeType(StructureChangeType_ChildrenInvalidated);
        // SAFETY: the provider is live, and this change names no child.
        unsafe {
            UiaRaiseStructureChangedEvent(provider.as_raw(), change, std::ptr::null_mut(), 0)
        };
    }
}

pub(crate) fn announce(element: &Element, text: &str, priority: AnnouncementPriority) {
    let Some(provider) = provider(element) else {
        return;
    };
    let processing = match priority {
        AnnouncementPriority::Low => NotificationProcessing_MostRecent,
        AnnouncementPriority::Medium => NotificationProcessing_All,
        AnnouncementPriority::High => NotificationProcessing_ImportantAll,
    };
    let (text, activity) = (string(text), string("choscorui"));
    // SAFETY: the provider and both strings are live.
    unsafe {
        UiaRaiseNotificationEvent(
            provider.as_raw(),
            NotificationKind(NotificationKind_Other),
            NotificationProcessing(processing),
            text,
            activity,
        )
    };
    for string in [text, activity] {
        // SAFETY: this function owns the strings.
        unsafe { SysFreeString(string) };
    }
}

pub(crate) fn disconnect(root: &Element, window: Hwnd) {
    // SAFETY: a null provider releases the providers of the window.
    unsafe { UiaReturnRawElementProvider(window.raw(), 0, 0, std::ptr::null_mut()) };
    if let Some(root) = provider(root) {
        // SAFETY: the provider is live.
        unsafe { UiaDisconnectProvider(root.as_raw()) };
    }
}
