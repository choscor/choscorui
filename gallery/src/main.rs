#![forbid(unsafe_code)]

mod autopilot;
mod catalog;
mod cli;
#[cfg(test)]
mod coverage;
mod page;
mod settings;
mod strings;
mod ui;

fn main() {
    let entered = std::time::Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let page = match cli::parse(&args) {
        cli::Command::Run(page) => page,
        cli::Command::List => {
            print!("{}", cli::list());
            return;
        }
        cli::Command::Fail(message) => {
            eprintln!("choscorui-gallery: {message}");
            std::process::exit(2);
        }
    };
    let (gallery, mut cx) = match ui::app::start(&ui::app::Launch { page }) {
        Ok(started) => started,
        Err(error) => {
            eprintln!("choscorui-gallery: {error}");
            std::process::exit(1);
        }
    };
    if std::env::var_os("CHOSCORUI_GALLERY_AUTOPILOT").is_some() {
        let failures = autopilot::run(&gallery, &mut cx);
        std::process::exit(i32::from(failures > 0));
    }
    for note in gallery.notes.borrow().iter() {
        eprintln!("choscorui-gallery: {note}");
    }
    if std::env::var_os("CHOSCORUI_GALLERY_REPORT_FIRST_FRAME").is_some() {
        match autopilot::first_frame(&gallery, &mut cx, entered) {
            Some(elapsed) => println!("first_frame_us={}", elapsed.as_micros()),
            None => {
                eprintln!("choscorui-gallery: no window opened, so no first frame to report");
                std::process::exit(1);
            }
        }
        return;
    }
    let autoclose = std::env::var("CHOSCORUI_GALLERY_AUTOCLOSE_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(std::time::Duration::from_millis);
    ui::app::run(&gallery, &mut cx, autoclose);
}
