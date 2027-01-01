use super::com::{Guid, HResult, Interface, S_OK, Unknown, borrowed, created, enter};
use super::macros::{functions, interface_types};
use super::object::{Base, Face, Table, object, value};
use super::report_callback_panic;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

functions! {
    link "runtimeobject" {
        fn RoActivateInstance(activatableClassId: *mut c_void, instance: *mut *mut c_void) -> HResult;
        fn RoGetActivationFactory(
            activatableClassId: *mut c_void,
            iid: *const Guid,
            factory: *mut *mut c_void,
        ) -> HResult;
        fn WindowsCreateString(
            sourceString: *const u16,
            length: u32,
            string: *mut *mut c_void,
        ) -> HResult;
        fn WindowsDeleteString(string: *mut c_void) -> HResult;
        fn WindowsGetStringRawBuffer(string: *mut c_void, length: *mut u32) -> *const u16;
    }
}

interface_types! {
    interface IXmlDocument: Unknown = "f7f3a506-1e87-42d6-bcfb-b8c809fa5494" {}
    interface IXmlDocumentIO: Unknown = "6cd0e74e-ee65-4489-9ebf-ca43e87ba637" {
        6 => fn LoadXml(xml: *mut c_void) -> HResult;
    }
    interface IToastNotificationManagerStatics: Unknown = "50ac103f-d235-4598-bbef-98fe4d1a3ad4" {
        7 => fn CreateToastNotifierWithId(id: *mut c_void, result: *mut *mut c_void) -> HResult;
    }
    interface IToastNotificationManagerStatics2: Unknown = "7ab93c52-0e48-4750-ba9d-1a4113981847" {
        6 => fn get_History(value: *mut *mut c_void) -> HResult;
    }
    interface IToastNotificationHistory: Unknown = "5caddc63-01d3-4c97-986f-0533483fee14" {
        8 => fn RemoveGroupedTagWithId(
            tag: *mut c_void,
            group: *mut c_void,
            id: *mut c_void,
        ) -> HResult;
    }
    interface IToastNotificationFactory: Unknown = "04124b20-82c6-4229-b109-fd9ed4662b53" {
        6 => fn CreateToastNotification(
            content: *mut c_void,
            value: *mut *mut c_void,
        ) -> HResult;
    }
    interface IToastNotifier: Unknown = "75927b93-03f3-41ec-91d3-6e5bac1b38e7" {
        6 => fn Show(notification: *mut c_void) -> HResult;
        8 => fn get_Setting(value: *mut i32) -> HResult;
    }
    interface IToastNotification: Unknown = "997e2675-059e-4e60-8b06-1760917c8b80" {
        9 => fn add_Dismissed(handler: *mut c_void, token: *mut i64) -> HResult;
        11 => fn add_Activated(handler: *mut c_void, token: *mut i64) -> HResult;
        13 => fn add_Failed(handler: *mut c_void, token: *mut i64) -> HResult;
    }
    interface IToastNotification2: Unknown = "9dfb9fd1-143a-490e-90bf-b9fba7132de7" {
        6 => fn put_Tag(value: *mut c_void) -> HResult;
        8 => fn put_Group(value: *mut c_void) -> HResult;
    }
    interface IToastActivatedEventArgs: Unknown = "e3bf92f3-c197-436f-8265-0625824f8dac" {
        6 => fn get_Arguments(value: *mut *mut c_void) -> HResult;
    }
    interface IToastActivatedEventArgs2: Unknown = "ab7da512-cc61-568e-81be-304ac31038fa" {
        6 => fn get_UserInput(value: *mut *mut c_void) -> HResult;
    }
    interface IToastDismissedEventArgs: Unknown = "3f89d935-d9cb-4538-a0f0-ffe7659938f8" {
        6 => fn get_Reason(value: *mut i32) -> HResult;
    }
    interface InputValues: Unknown = "1b0d3570-0877-5ec2-8a2c-3b9539506aca" {
        6 => fn Lookup(key: *mut c_void, value: *mut *mut c_void) -> HResult;
    }
    interface IPropertyValue: Unknown = "4bd682dd-7554-40e9-9a9b-82654ede7e62" {
        19 => fn GetString(value: *mut *mut c_void) -> HResult;
    }
}

const E_OUTOFMEMORY: HResult = HResult(0x8007_000E_u32 as i32);
const MANAGER: &str = "Windows.UI.Notifications.ToastNotificationManager";
const TOAST: &str = "Windows.UI.Notifications.ToastNotification";
const DOCUMENT: &str = "Windows.Data.Xml.Dom.XmlDocument";
const AGILE: Guid = Guid::parse("94ea2b94-e9cc-49e0-c0ff-ee64ca8f5b90");
const ACTIVATED: &[Guid] = &[AGILE, Guid::parse("ab54de2d-97d9-5528-b6ad-105afe156530")];
const DISMISSED: &[Guid] = &[AGILE, Guid::parse("61c2402f-0ed0-5a18-ab69-59f4aa99a368")];
const FAILED: &[Guid] = &[AGILE, Guid::parse("95e3e803-c969-5e3a-9753-ea2ad22a9a33")];
const DISMISSED_BY_USER: i32 = 0;

struct Text(*mut c_void);

impl Text {
    fn new(text: &str) -> Result<Self, HResult> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut string = std::ptr::null_mut();
        // SAFETY: the text has the stated length, and the result is storage.
        unsafe { WindowsCreateString(units.as_ptr(), units.len() as u32, &raw mut string) }.ok()?;
        Ok(Self(string))
    }

    fn take(call: impl FnOnce(*mut *mut c_void) -> HResult) -> Result<String, HResult> {
        let mut string = Self(std::ptr::null_mut());
        call(&raw mut string.0).ok()?;
        let mut length = 0;
        // SAFETY: the string is null or live, and the length is storage.
        let units = unsafe { WindowsGetStringRawBuffer(string.0, &raw mut length) };
        // SAFETY: the buffer has the stated length, and the string owns it.
        let units = unsafe { std::slice::from_raw_parts(units, length as usize) };
        Ok(String::from_utf16_lossy(units))
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: this value owns the string, and null is an empty one.
        unsafe { WindowsDeleteString(self.0) };
    }
}

fn factory<T: Interface>(class: &str) -> Result<T, HResult> {
    enter();
    let class = Text::new(class)?;
    let call = |factory: *mut *mut c_void| {
        // SAFETY: the class is live, and the result is storage.
        unsafe { RoGetActivationFactory(class.0, &T::IID, factory) }
    };
    // SAFETY: a success stores a new reference to the asked interface.
    unsafe { created(call) }
}

fn document(xml: &str) -> Result<Unknown, HResult> {
    let class = Text::new(DOCUMENT)?;
    // SAFETY: the class is live, and the result is storage.
    let call = |object: *mut *mut c_void| unsafe { RoActivateInstance(class.0, object) };
    // SAFETY: a success stores a new object.
    let document: Unknown = unsafe { created(call) }?;
    let reader: IXmlDocumentIO = document.cast()?;
    let xml = Text::new(xml)?;
    // SAFETY: the text is live.
    unsafe { reader.LoadXml(xml.0) }.ok()?;
    document
        .cast::<IXmlDocument>()
        .map(|document| (*document).clone())
}

type Invoked = Box<dyn Fn(Unknown) + Send + Sync>;
type Delegate = Face<Invoked>;

#[repr(C)]
struct DelegateTable {
    base: Base<Invoked>,
    invoke: unsafe extern "system" fn(*mut Delegate, *mut c_void, *mut c_void) -> HResult,
}

static DELEGATE_TABLE: DelegateTable = DelegateTable {
    base: Base::new(),
    invoke,
};

fn delegate(
    interfaces: &'static [Guid],
    invoked: impl Fn(Unknown) + Send + Sync + 'static,
) -> Option<Unknown> {
    let invoked: Invoked = Box::new(invoked);
    // SAFETY: a delegate has one method after the base.
    let table = unsafe { Table::new(interfaces, &DELEGATE_TABLE) };
    object(&[table], invoked)
}

unsafe extern "system" fn invoke(
    this: *mut Delegate,
    _sender: *mut c_void,
    arguments: *mut c_void,
) -> HResult {
    // SAFETY: the caller has a reference, so the object is live.
    let invoked = unsafe { value(this) };
    // SAFETY: the caller passes null or a live object.
    let arguments: Option<Unknown> = unsafe { borrowed(arguments) };
    let run = || {
        if let Some(arguments) = arguments {
            invoked(arguments);
        }
    };
    if catch_unwind(AssertUnwindSafe(run)).is_err() {
        report_callback_panic("notification");
    }
    S_OK
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ToastEvent {
    Activated {
        arguments: String,
        reply: Option<String>,
    },
    DismissedByUser,
    Failed,
}

fn reply(arguments: &Unknown, input: &str) -> Result<String, HResult> {
    let arguments: IToastActivatedEventArgs2 = arguments.cast()?;
    // SAFETY: the result is valid storage.
    let call = |values: *mut *mut c_void| unsafe { arguments.get_UserInput(values) };
    // SAFETY: a success stores a new object.
    let values: Unknown = unsafe { created(call) }?;
    let values: InputValues = values.cast()?;
    let input = Text::new(input)?;
    // SAFETY: the key is live, and the result is storage.
    let call = |value: *mut *mut c_void| unsafe { values.Lookup(input.0, value) };
    // SAFETY: a success stores a new object.
    let value: Unknown = unsafe { created(call) }?;
    let value: IPropertyValue = value.cast()?;
    // SAFETY: the result is valid storage.
    Text::take(|text| unsafe { value.GetString(text) })
}

fn activated(arguments: &Unknown, input: impl Fn(&str) -> Option<String>) -> ToastEvent {
    let text = arguments
        .cast::<IToastActivatedEventArgs>()
        // SAFETY: the result is valid storage.
        .and_then(|own| Text::take(|text| unsafe { own.get_Arguments(text) }))
        .unwrap_or_default();
    let reply = input(&text).and_then(|input| reply(arguments, &input).ok());
    ToastEvent::Activated {
        arguments: text,
        reply,
    }
}

fn was_dismissed_by_user(arguments: &Unknown) -> bool {
    let mut reason = -1;
    let read = arguments
        .cast::<IToastDismissedEventArgs>()
        // SAFETY: the result is valid storage.
        .and_then(|own| unsafe { own.get_Reason(&raw mut reason) }.ok());
    read.is_ok() && reason == DISMISSED_BY_USER
}

pub(crate) struct Toast<'a> {
    pub(crate) tag: &'a str,
    pub(crate) group: &'a str,
    pub(crate) xml: &'a str,
}

pub(crate) struct Toaster {
    notifier: IToastNotifier,
    history: IToastNotificationHistory,
    app: Text,
}

impl Toaster {
    pub(crate) fn new(app: &str) -> Result<Self, HResult> {
        let manager: IToastNotificationManagerStatics = factory(MANAGER)?;
        let app = Text::new(app)?;
        let call = |notifier: *mut *mut c_void| {
            // SAFETY: the identifier is live, and the result is storage.
            unsafe { manager.CreateToastNotifierWithId(app.0, notifier) }
        };
        // SAFETY: a success stores a new notifier.
        let notifier = unsafe { created(call) }?;
        let manager: IToastNotificationManagerStatics2 = manager.cast()?;
        // SAFETY: the result is valid storage.
        let call = |history: *mut *mut c_void| unsafe { manager.get_History(history) };
        // SAFETY: a success stores the history.
        let history = unsafe { created(call) }?;
        Ok(Self {
            notifier,
            history,
            app,
        })
    }

    pub(crate) fn is_blocked(&self) -> bool {
        let mut setting = 0;
        // SAFETY: the result is valid storage.
        let read = unsafe { self.notifier.get_Setting(&raw mut setting) };
        read.ok().is_ok() && setting != 0
    }

    pub(crate) fn show(
        &self,
        toast: &Toast<'_>,
        input: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
        report: impl Fn(ToastEvent) + Send + Sync + 'static,
    ) -> Result<(), HResult> {
        let content = document(toast.xml)?;
        let maker: IToastNotificationFactory = factory(TOAST)?;
        let call = |toast: *mut *mut c_void| {
            // SAFETY: the document is live, and the result is storage.
            unsafe { maker.CreateToastNotification(content.as_raw(), toast) }
        };
        // SAFETY: a success stores a new toast.
        let shown: IToastNotification = unsafe { created(call) }?;
        let labels: IToastNotification2 = shown.cast()?;
        let (tag, group) = (Text::new(toast.tag)?, Text::new(toast.group)?);
        // SAFETY: the text is live.
        unsafe { labels.put_Tag(tag.0) }.ok()?;
        // SAFETY: as above.
        unsafe { labels.put_Group(group.0) }.ok()?;
        let report = Arc::new(report);
        let (failed, dismissed) = (Arc::clone(&report), Arc::clone(&report));
        let on_activated = delegate(ACTIVATED, move |arguments| {
            report(activated(&arguments, &input));
        })
        .ok_or(E_OUTOFMEMORY)?;
        let on_dismissed = delegate(DISMISSED, move |arguments| {
            if was_dismissed_by_user(&arguments) {
                dismissed(ToastEvent::DismissedByUser);
            }
        })
        .ok_or(E_OUTOFMEMORY)?;
        let on_failed =
            delegate(FAILED, move |_| failed(ToastEvent::Failed)).ok_or(E_OUTOFMEMORY)?;
        let mut token = 0;
        // SAFETY: the handler is live, and the toast keeps a reference.
        unsafe { shown.add_Activated(on_activated.as_raw(), &raw mut token) }.ok()?;
        // SAFETY: as above.
        unsafe { shown.add_Dismissed(on_dismissed.as_raw(), &raw mut token) }.ok()?;
        // SAFETY: as above.
        unsafe { shown.add_Failed(on_failed.as_raw(), &raw mut token) }.ok()?;
        // SAFETY: the toast is live.
        unsafe { self.notifier.Show(shown.as_raw()) }.ok()
    }

    pub(crate) fn remove(&self, tag: &str, group: &str) -> Result<(), HResult> {
        let (tag, group) = (Text::new(tag)?, Text::new(group)?);
        // SAFETY: the three texts are live.
        unsafe {
            self.history
                .RemoveGroupedTagWithId(tag.0, group.0, self.app.0)
        }
        .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_delegate_reports_its_arguments_and_keeps_panics() {
        let calls = Arc::new(AtomicUsize::new(0));
        let inner = Arc::clone(&calls);
        let count = move |_| {
            inner.fetch_add(1, Ordering::Relaxed);
            panic!("a panic of the app");
        };
        let handler = delegate(FAILED, count).unwrap();
        let this = handler.as_raw().cast::<Delegate>();
        for arguments in [handler.as_raw(), std::ptr::null_mut()] {
            // SAFETY: the object is live, and it is its own argument.
            let answer = unsafe { invoke(this, std::ptr::null_mut(), arguments) };
            assert_eq!(answer, S_OK);
        }
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}
