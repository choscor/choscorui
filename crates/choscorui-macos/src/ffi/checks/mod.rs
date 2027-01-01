mod boundary;
mod sdk;

use super::callback::{ClassDef, Origin};
use super::class::{AnyClass, ReceiverKind, Sel, lookup_class};
use super::encode::{follows_create_rule, returns_object, same_encoding, selector_family};
use super::msg::{Kind, Ownership};
use super::runtime;
use super::sdk::CItem;
use std::ffi::CStr;

pub(crate) struct MsgInfo {
    pub(crate) receiver: &'static CStr,
    pub(crate) receiver_kind: ReceiverKind,
    pub(crate) implementation: Option<&'static CStr>,
    pub(crate) kind: Kind,
    pub(crate) selector: &'static CStr,
    pub(crate) ownership: Ownership,
    pub(crate) encoding: fn() -> String,
    pub(crate) signature: fn() -> super::header::Signature,
}

fn all_messages() -> Vec<&'static MsgInfo> {
    [
        super::foundation::MESSAGES,
        super::appkit::MESSAGES,
        super::user_notifications::MESSAGES,
        super::window::MESSAGES,
        super::metal::MESSAGES,
        super::quartz::MESSAGES,
        super::pdf::MESSAGES,
        super::media::MESSAGES,
        super::system::MESSAGES,
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn all_c_items() -> Vec<CItem> {
    [
        super::appkit::c_items(),
        super::window::c_items(),
        super::block::c_items(),
        super::cf::c_items(),
        super::foundation::c_items(),
        super::graphics::c_items(),
        super::image_io::c_items(),
        super::process::c_items(),
        super::runloop::c_items(),
        super::runtime::c_items(),
        super::text::c_items(),
        super::thread::c_items(),
        super::metal::c_items(),
        super::quartz::c_items(),
        super::pdf::c_items(),
        super::media::c_items(),
        super::system::c_items(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn crate_classes() -> Vec<ClassDef> {
    super::classes::CLASSES
        .iter()
        .map(|class| {
            let _ = (class.register)();
            (class.definition)()
        })
        .collect()
}

fn implementation_class(
    class: &'static AnyClass,
    name: &'static CStr,
) -> Result<&'static AnyClass, String> {
    let implementation =
        lookup_class(name).ok_or_else(|| format!("implementation class {name:?} is missing"))?;
    if runtime::superclass(implementation).is_some_and(|superclass| std::ptr::eq(superclass, class))
    {
        Ok(implementation)
    } else {
        Err(format!(
            "{name:?} is not a direct subclass of its class cluster"
        ))
    }
}

fn runtime_encoding(message: &MsgInfo) -> Result<Option<String>, String> {
    let selector = Sel::register(message.selector);
    let instance = message.kind == Kind::Instance;
    let types = match message.receiver_kind {
        ReceiverKind::Class => {
            let class = lookup_class(message.receiver)
                .ok_or_else(|| format!("class {:?} is missing", message.receiver))?;
            match message.implementation {
                Some(name) if instance => {
                    let implementation = implementation_class(class, name)?;
                    runtime::method_types(implementation, selector, true)
                }
                _ => runtime::method_types(class, selector, instance),
            }
        }
        ReceiverKind::Protocol => {
            let Some(protocol) = runtime::get_protocol(message.receiver) else {
                return Ok(None);
            };
            runtime::protocol_method_types(protocol, selector, instance)
        }
    };
    types.map(Some).ok_or_else(|| {
        format!(
            "{:?} has no {} method {:?}",
            message.receiver,
            if instance { "instance" } else { "class" },
            message.selector
        )
    })
}

pub(crate) fn check_messages<'a>(
    messages: impl IntoIterator<Item = &'a MsgInfo>,
) -> Result<(), String> {
    let mut failures = Vec::new();
    for message in messages {
        let expected = (message.encoding)();
        match runtime_encoding(message) {
            Err(failure) => failures.push(failure),
            Ok(Some(actual)) if !same_encoding(&expected, &actual) => failures.push(format!(
                "{:?} {:?}: expected {expected}, actual {actual}",
                message.receiver, message.selector
            )),
            Ok(_) => {}
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} message descriptors do not match the runtime:\n{}",
            failures.len(),
            failures.join("\n")
        ))
    }
}

pub(crate) fn check_message_ownership<'a>(
    messages: impl IntoIterator<Item = &'a MsgInfo>,
) -> Result<(), String> {
    let mut failures = Vec::new();
    for message in messages {
        let selector = message.selector.to_string_lossy();
        let family = selector_family(&selector).filter(|_| returns_object(&(message.encoding)()));
        let owned = message.ownership == Ownership::Owned;
        if family.is_some() != owned {
            failures.push(format!(
                "{:?} {selector:?}: expected {}, actual {:?}",
                message.receiver,
                family.map_or("a result that is not +1".to_owned(), |family| format!(
                    "a +1 result of the {family} family"
                )),
                message.ownership
            ));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} descriptors break the ownership naming rules:\n{}",
            failures.len(),
            failures.join("\n")
        ))
    }
}

pub(crate) fn check_function_ownership<'a>(
    items: impl IntoIterator<Item = &'a CItem>,
) -> Result<(), String> {
    let failures: Vec<_> = items
        .into_iter()
        .filter_map(|item| match *item {
            CItem::Function { name, owned, .. } if follows_create_rule(name) != owned => {
                Some(if owned {
                    format!("{name}: expected a borrowed result, actual an owned reference")
                } else {
                    format!("{name}: expected an owned result of the create rule")
                })
            }
            _ => None,
        })
        .collect();
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} C functions break the ownership naming rules:\n{}",
            failures.len(),
            failures.join("\n")
        ))
    }
}

fn origin_encoding(origin: Origin, selector: Sel) -> Result<Option<String>, String> {
    match origin {
        Origin::Super(name) => {
            let class = lookup_class(name).ok_or_else(|| format!("class {name:?} is missing"))?;
            runtime::method_types(class, selector, true)
                .map(Some)
                .ok_or_else(|| format!("superclass {name:?} has no such instance method"))
        }
        Origin::Protocol(name) => {
            let Some(protocol) = runtime::get_protocol(name) else {
                return Ok(None);
            };
            runtime::protocol_method_types(protocol, selector, true)
                .map(Some)
                .ok_or_else(|| format!("protocol {name:?} has no such instance method"))
        }
        Origin::Own => Err("an own selector has no origin".to_owned()),
    }
}

fn own_collisions(class: &ClassDef, selector: Sel) -> Vec<String> {
    let mut found = Vec::new();
    match lookup_class(class.superclass) {
        None => found.push(format!("class {:?} is missing", class.superclass)),
        Some(superclass) => {
            if let Some(types) = runtime::method_types(superclass, selector, true) {
                found.push(format!(
                    "superclass {:?} declares {types}",
                    class.superclass
                ));
            }
        }
    }
    for &name in class.protocols {
        match runtime::get_protocol(name) {
            None => found.push(format!("protocol {name:?} is missing")),
            Some(protocol) => {
                if let Some(types) = runtime::protocol_method_types(protocol, selector, true) {
                    found.push(format!("protocol {name:?} declares {types}"));
                }
            }
        }
    }
    found
}

pub(crate) fn check_callbacks<'a>(
    classes: impl IntoIterator<Item = &'a ClassDef>,
) -> Result<(), String> {
    let mut failures = Vec::new();
    for class in classes {
        for method in class.methods {
            let selector = Sel::register(method.selector);
            let expected = method.encoding();
            let place = format!("{:?} {:?}", class.name, method.selector);
            if let Origin::Own = method.origin {
                for collision in own_collisions(class, selector) {
                    failures.push(format!("{place}: own selector, but {collision}"));
                }
                continue;
            }
            match origin_encoding(method.origin, selector) {
                Err(failure) => failures.push(format!("{place}: {failure}")),
                Ok(Some(actual)) if !same_encoding(&expected, &actual) => {
                    failures.push(format!("{place}: expected {expected}, actual {actual}"));
                }
                Ok(_) => {}
            }
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} callbacks do not match the SDK:\n{}",
            failures.len(),
            failures.join("\n")
        ))
    }
}

#[test]
fn callbacks_match_sdk() {
    if let Err(report) = check_callbacks(&crate_classes()) {
        panic!("{report}");
    }
}

#[test]
fn ownership_follows_naming() {
    let messages = check_message_ownership(all_messages());
    let functions = check_function_ownership(&all_c_items());
    let failures: Vec<_> = [messages, functions]
        .into_iter()
        .filter_map(Result::err)
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn boundary_is_closed() {
    let sources = boundary::crate_sources();
    let sources = sources
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()));
    if let Err(report) = boundary::check_sources(sources) {
        panic!("{report}");
    }
}

#[test]
fn sdk_headers_compile() {
    let items = all_c_items();
    let consts = [
        super::appkit::SDK_CONSTS,
        super::cf::SDK_CONSTS,
        super::graphics::SDK_CONSTS,
        super::keys::SDK_CONSTS,
        super::process::SDK_CONSTS,
        super::thread::SDK_CONSTS,
        super::text::SDK_CONSTS,
        super::user_notifications::SDK_CONSTS,
        super::window::SDK_CONSTS,
        super::metal::SDK_CONSTS,
        super::pdf::SDK_CONSTS,
        super::media::SDK_CONSTS,
        super::system::SDK_CONSTS,
    ]
    .concat();
    let structs = [
        super::geometry::STRUCTS,
        super::msg::STRUCTS,
        super::process::STRUCTS,
        super::runloop::STRUCTS,
        super::runtime::STRUCTS,
        super::text::STRUCTS,
        super::metal::STRUCTS,
        super::media::STRUCTS,
        super::quartz::STRUCTS,
    ]
    .concat();
    let messages = all_messages();
    let classes: Vec<_> = super::classes::CLASSES
        .iter()
        .map(|class| (class.definition)())
        .collect();
    let descriptors = sdk::Descriptors {
        items: &items,
        consts: &consts,
        structs: &structs,
        messages: &messages,
        classes: &classes,
    };
    if let Err(report) = sdk::check_sdk(&descriptors) {
        panic!("{report}");
    }
}

#[test]
fn messages_match_runtime() {
    crate_classes();
    if let Err(report) = check_messages(all_messages()) {
        panic!("{report}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::callback::{EncodeFn, Method, ReturnedObject, method_encoding};
    use crate::ffi::geometry::NSPoint;

    fn message(selector: &'static CStr, encoding: fn() -> String) -> MsgInfo {
        MsgInfo {
            receiver: c"NSObject",
            receiver_kind: ReceiverKind::Class,
            implementation: None,
            kind: Kind::Instance,
            selector,
            ownership: Ownership::Value,
            encoding,
            signature: crate::ffi::header::signature::<(), ()>,
        }
    }

    #[test]
    fn a_wrong_argument_type_names_both_encodings() {
        let wrong = message(c"isKindOfClass:", || "B@:q".to_owned());
        let report = check_messages([&wrong]).unwrap_err();
        assert!(report.contains("\"NSObject\""), "{report}");
        assert!(report.contains("isKindOfClass:"), "{report}");
        assert!(report.contains("expected B@:q"), "{report}");
        assert!(report.contains("actual"), "{report}");
        assert!(report.contains('#'), "{report}");
    }

    #[test]
    fn a_missing_selector_is_a_failure() {
        let missing = message(c"choscoruiNoSuchSelector", || "v@:".to_owned());
        let report = check_messages([&missing]).unwrap_err();
        assert!(report.contains("choscoruiNoSuchSelector"), "{report}");
        let class = MsgInfo {
            receiver: c"ChoscoruiNoSuchClass",
            ..message(c"init", || "@@:".to_owned())
        };
        assert!(
            check_messages([&class])
                .unwrap_err()
                .contains("ChoscoruiNoSuchClass")
        );
    }

    #[test]
    fn a_wrong_ownership_family_names_the_selector() {
        let alloc = MsgInfo {
            kind: Kind::Class,
            ..message(c"alloc", || "@@:".to_owned())
        };
        let report = check_message_ownership([&alloc]).unwrap_err();
        assert!(report.contains("\"alloc\""), "{report}");
        assert!(report.contains("alloc family"), "{report}");
        assert!(report.contains("Value"), "{report}");
        let retained = MsgInfo {
            ownership: Ownership::Owned,
            ..message(c"description", || "@@:".to_owned())
        };
        let report = check_message_ownership([&retained]).unwrap_err();
        assert!(report.contains("not +1"), "{report}");
        assert!(report.contains("Owned"), "{report}");
    }

    #[test]
    fn protocol_methods_are_checked() {
        let protocol = |receiver, encoding: fn() -> String| MsgInfo {
            receiver,
            receiver_kind: ReceiverKind::Protocol,
            ..message(c"draggingSourceOperationMask", encoding)
        };
        assert!(check_messages([&protocol(c"NSDraggingInfo", || "Q@:".to_owned())]).is_ok());
        let wrong = protocol(c"NSDraggingInfo", || "q@:".to_owned());
        let report = check_messages([&wrong]).unwrap_err();
        assert!(report.contains("expected q@:"), "{report}");
        let unloaded = protocol(c"ChoscoruiNoSuchProtocol", || "Q@:".to_owned());
        assert!(check_messages([&unloaded]).is_ok());
    }

    fn callback(origin: Origin, selector: &'static CStr, encode: EncodeFn) -> Method {
        Method {
            selector,
            imp: std::ptr::null(),
            encode,
            origin,
            signature: crate::ffi::header::signature::<(), ()>,
        }
    }

    fn class(protocols: Vec<&'static CStr>, methods: Vec<Method>) -> ClassDef {
        ClassDef {
            name: c"ChoscoruiV2CheckedClass",
            superclass: c"NSObject",
            protocols: protocols.leak(),
            methods: methods.leak(),
        }
    }

    #[test]
    fn a_wrong_callback_type_names_both_encodings() {
        let wrong = class(
            Vec::new(),
            vec![callback(
                Origin::Super(c"NSObject"),
                c"isEqual:",
                method_encoding::<(), (isize,)>,
            )],
        );
        let report = check_callbacks([&wrong]).unwrap_err();
        assert!(report.contains("\"ChoscoruiV2CheckedClass\""), "{report}");
        assert!(report.contains("isEqual:"), "{report}");
        assert!(report.contains("expected v@:q"), "{report}");
        assert!(report.contains("actual"), "{report}");
        let missing = class(
            Vec::new(),
            vec![callback(
                Origin::Protocol(c"NSDraggingInfo"),
                c"choscoruiNoSuchSelector",
                method_encoding::<(), ()>,
            )],
        );
        let report = check_callbacks([&missing]).unwrap_err();
        assert!(report.contains("choscoruiNoSuchSelector"), "{report}");
        assert!(
            report.contains("\"NSDraggingInfo\" has no such"),
            "{report}"
        );
    }

    #[test]
    fn a_colliding_own_selector_names_its_origin() {
        let colliding = class(
            vec![c"NSDraggingInfo"],
            vec![
                callback(
                    Origin::Own,
                    c"description",
                    method_encoding::<ReturnedObject<()>, ()>,
                ),
                callback(
                    Origin::Own,
                    c"draggingLocation",
                    method_encoding::<NSPoint, ()>,
                ),
                callback(
                    Origin::Own,
                    c"choscoruiNewSelector",
                    method_encoding::<(), ()>,
                ),
            ],
        );
        let report = check_callbacks([&colliding]).unwrap_err();
        assert!(report.starts_with("3 callbacks"), "{report}");
        assert!(report.contains("\"description\""), "{report}");
        assert!(
            report.contains("superclass \"NSObject\" declares @"),
            "{report}"
        );
        assert!(
            report.contains("protocol \"NSDraggingInfo\" declares @"),
            "{report}"
        );
        assert!(report.contains("\"draggingLocation\""), "{report}");
        assert!(
            report.contains("protocol \"NSDraggingInfo\" declares {CGPoint=dd}"),
            "{report}"
        );
        assert!(!report.contains("choscoruiNewSelector"), "{report}");
    }

    #[test]
    fn every_failure_is_reported() {
        let first = message(c"isKindOfClass:", || "B@:q".to_owned());
        let second = message(c"choscoruiNoSuchSelector", || "v@:".to_owned());
        let report = check_messages([&first, &second]).unwrap_err();
        assert!(report.starts_with("2 message descriptors"), "{report}");
        assert!(report.contains("isKindOfClass:"), "{report}");
        assert!(report.contains("choscoruiNoSuchSelector"), "{report}");
    }

    #[test]
    fn a_class_cluster_needs_a_direct_implementation_subclass() {
        let cluster = |implementation| MsgInfo {
            receiver: c"NSString",
            implementation: Some(implementation),
            ..message(c"length", || "Q@:".to_owned())
        };
        assert!(check_messages([&cluster(c"NSMutableString")]).is_ok());
        let report = check_messages([&cluster(c"NSMutableAttributedString")]).unwrap_err();
        assert!(report.contains("not a direct subclass"), "{report}");
        let report = check_messages([&cluster(c"ChoscoruiNoSuchClass")]).unwrap_err();
        assert!(report.contains("ChoscoruiNoSuchClass"), "{report}");
    }
}
