#![cfg(windows)]

use choscorui_core::{DragFormat, DragItem, Image};
use choscorui_windows::{Application, decode_image, encode_png};
use std::path::PathBuf;
use std::process::Command;

const CHILD: &str = "CHOSCORUI_CLIPBOARD_CHILD";

fn enabled() -> bool {
    std::env::var("CHOSCORUI_RUN_WINDOWS_SMOKE").is_ok_and(|value| value == "1")
}

fn items() -> Vec<DragItem> {
    let image = Image::from_rgba8(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
    vec![
        DragItem::Text("Xin chào 👩‍💻".into()),
        DragItem::Html("<b>Xin chào</b>".into()),
        DragItem::Url("https://example.com/a?b=c".into()),
        DragItem::Image(encode_png(&image).unwrap()),
        DragItem::Files(vec![PathBuf::from("C:\\Tiếng Việt.pdf")]),
        DragItem::Custom {
            format: "com.example.row-keys".into(),
            bytes: vec![1, 0, 3],
        },
    ]
}

fn wanted() -> Vec<DragFormat> {
    items().iter().map(DragItem::format).collect()
}

#[test]
fn another_process_reads_each_format_after_the_writer_ends() {
    if !enabled() || std::env::var_os(CHILD).is_some() {
        return;
    }
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_writes_each_format"])
        .env(CHILD, "1")
        .status()
        .unwrap();
    assert!(status.success());
    let application = Application::new().unwrap();
    let clipboard = application.clipboard();
    assert_eq!(clipboard.read(&wanted()).unwrap(), items());

    let before = clipboard.changes();
    clipboard.write(&[DragItem::Text("next".into())]).unwrap();
    assert_ne!(clipboard.changes(), before);
    assert_eq!(
        clipboard.read(&wanted()).unwrap(),
        [DragItem::Text("next".into())]
    );
}

#[test]
fn child_writes_each_format() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let application = Application::new().unwrap();
    application.clipboard().write(&items()).unwrap();
    let [DragItem::Image(png)] = &application.clipboard().read(&[DragFormat::Image]).unwrap()[..]
    else {
        panic!("one image")
    };
    assert_eq!(decode_image(png).unwrap().width(), 2);
}
