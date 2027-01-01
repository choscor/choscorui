use choscorui_core::{CivilDate, days_in_month};

const FIRST_DAY: i64 = -719_162;
const LAST_DAY: i64 = 2_932_896;

fn any_date() -> CivilDate {
    let date = CivilDate::new(kani::any(), kani::any(), kani::any());
    kani::assume(date.is_ok());
    date.unwrap()
}

#[kani::proof]
fn every_date_survives_the_trip_through_day_numbers() {
    let date = any_date();
    let days = date.days_since_epoch();
    assert!((FIRST_DAY..=LAST_DAY).contains(&days));
    assert_eq!(CivilDate::from_days_since_epoch(days), Ok(date));
}

#[kani::proof]
fn every_day_number_is_a_date_or_an_error() {
    let days: i64 = kani::any();
    match CivilDate::from_days_since_epoch(days) {
        Ok(date) => assert_eq!(date.days_since_epoch(), days),
        Err(_) => assert!(!(FIRST_DAY..=LAST_DAY).contains(&days)),
    }
}

#[kani::proof]
fn adding_days_never_panics() {
    let date = any_date();
    let days: i64 = kani::any();
    let _ = date.add_days(days);
}

#[kani::proof]
fn adding_months_keeps_the_day_or_ends_the_month() {
    let date = any_date();
    let months: i32 = kani::any();
    if let Ok(moved) = date.add_months(months) {
        let elapsed =
            (moved.year() - date.year()) * 12 + i32::from(moved.month()) - i32::from(date.month());
        assert_eq!(elapsed, months);
        let last = days_in_month(moved.year(), moved.month());
        assert_eq!(moved.day(), date.day().min(last));
    }
}
