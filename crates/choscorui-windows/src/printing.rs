use crate::ffi::com::HResult;
use crate::ffi::printing::{Ending, Paper, PrinterChoice, PrintingThread, Printout};
use crate::paint::{PaintError, Renderer};
use choscorui_core::{DisplayList, PrintJob, Service, ServiceError};
use std::ops::RangeInclusive;
use std::time::Duration;

const PDF_PRINTER: &str = "Microsoft Print to PDF";
const POINT: f64 = 96.0 / 72.0;
const SILENCE: Duration = Duration::from_secs(60);
const INVALID_PRINTER: HResult = HResult(0x8007_0709_u32 as i32);
const FAILED: ServiceError = ServiceError::Failed(Service::Printing);

fn draw(printout: &Printout, job: &PrintJob, pages: &[DisplayList]) -> Result<(), PaintError> {
    let renderer = Renderer::current()?;
    let control = renderer.canvas.print_control(printout)?;
    let size = [job.size.width, job.size.height].map(|side| (side * POINT) as f32);
    for page in pages {
        control.add(&renderer.page(page, POINT)?, size.into())?;
    }
    control.close()?;
    Ok(())
}

fn run<T>(
    job: &PrintJob,
    paper: &Paper<'_>,
    pages: &[DisplayList],
    finish: impl FnOnce(&Printout, Ending) -> Result<T, ServiceError>,
) -> Result<T, ServiceError> {
    let thread = PrintingThread::enter().map_err(|_| FAILED)?;
    let printout = Printout::open(&thread, paper).map_err(|code| match code {
        INVALID_PRINTER => ServiceError::Unsupported(Service::Printing),
        _ => FAILED,
    })?;
    if draw(&printout, job, pages).is_err() {
        printout.cancel();
        return Err(FAILED);
    }
    finish(&printout, printout.wait(SILENCE))
}

pub(crate) fn pdf(job: &PrintJob) -> Result<Vec<u8>, ServiceError> {
    let paper = Paper {
        printer: PDF_PRINTER,
        title: &job.title,
        ticket: None,
        keep: true,
    };
    run(job, &paper, &job.pages, |printout, ending| match ending {
        Ending::Completed => printout.written().map_err(|_| FAILED),
        _ => Err(FAILED),
    })
}

fn chosen_pages<'a, T>(pages: &'a [T], chosen: Option<&RangeInclusive<usize>>) -> &'a [T] {
    let Some(chosen) = chosen else {
        return pages;
    };
    let end = (*chosen.end()).min(pages.len());
    pages
        .get(chosen.start().saturating_sub(1)..end)
        .unwrap_or(&[])
}

pub(crate) fn print(job: &PrintJob, choice: &PrinterChoice) -> Result<bool, ServiceError> {
    let pages = chosen_pages(&job.pages, choice.pages.as_ref());
    let paper = Paper {
        printer: &choice.printer,
        title: &job.title,
        ticket: Some(&choice.ticket),
        keep: false,
    };
    run(job, &paper, pages, |_, ending| match ending {
        Ending::Completed | Ending::Silent => Ok(true),
        Ending::Cancelled => Ok(false),
        Ending::Failed => Err(FAILED),
    })
}

#[cfg(test)]
mod tests {
    use super::chosen_pages;

    #[test]
    fn only_the_pages_of_the_dialog_print() {
        let pages = ["a", "b", "c"];
        assert_eq!(chosen_pages(&pages, None), pages);
        assert_eq!(chosen_pages(&pages, Some(&(2..=3))), ["b", "c"]);
        assert_eq!(chosen_pages(&pages, Some(&(3..=9))), ["c"]);
        assert!(chosen_pages(&pages, Some(&(5..=6))).is_empty());
    }
}
