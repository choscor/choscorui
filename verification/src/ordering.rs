use choscorui_core::{CheckState, ConcatModel, ItemKey, Value};
use std::cmp::Ordering;
use std::mem::ManuallyDrop;

fn any_integer() -> ManuallyDrop<Value> {
    ManuallyDrop::new(Value::Int(kani::any()))
}

fn any_float() -> ManuallyDrop<Value> {
    ManuallyDrop::new(Value::Float(f64::from_bits(kani::any())))
}

fn any_flag_or_sample() -> ManuallyDrop<Value> {
    ManuallyDrop::new(match kani::any_where(|kind: &u8| *kind < 8) {
        0 => Value::None,
        1 => Value::Bool(false),
        2 => Value::Bool(true),
        3 => Value::Check(CheckState::Unchecked),
        4 => Value::Check(CheckState::Mixed),
        5 => Value::Check(CheckState::Checked),
        6 => Value::Int(0),
        _ => Value::Float(0.5),
    })
}

fn assert_ordered(a: &Value, b: &Value, c: &Value) {
    let (first, second) = (a.compare(b), b.compare(c));
    if first != Ordering::Greater && second != Ordering::Greater {
        let both_equal = first == Ordering::Equal && second == Ordering::Equal;
        let expected = if both_equal {
            Ordering::Equal
        } else {
            Ordering::Less
        };
        assert_eq!(a.compare(c), expected);
    }
}

#[kani::proof]
fn comparing_two_numbers_either_way_agrees() {
    let (a, b) = (any_integer(), any_float());
    assert_eq!(a.compare(&b), b.compare(&a).reverse());
}

#[kani::proof]
fn integers_around_a_float_are_ordered() {
    assert_ordered(&any_integer(), &any_float(), &any_integer());
}

#[kani::proof]
fn floats_around_an_integer_are_ordered() {
    assert_ordered(&any_float(), &any_integer(), &any_float());
}

#[kani::proof]
fn a_float_above_two_integers_is_ordered() {
    assert_ordered(&any_integer(), &any_integer(), &any_float());
}

#[kani::proof]
fn a_float_below_two_integers_is_ordered() {
    assert_ordered(&any_float(), &any_integer(), &any_integer());
}

#[kani::proof]
fn an_integer_below_two_floats_is_ordered() {
    assert_ordered(&any_integer(), &any_float(), &any_float());
}

#[kani::proof]
fn an_integer_above_two_floats_is_ordered() {
    assert_ordered(&any_float(), &any_float(), &any_integer());
}

#[kani::proof]
fn comparing_across_kinds_is_a_total_order() {
    let (a, b, c) = (
        any_flag_or_sample(),
        any_flag_or_sample(),
        any_flag_or_sample(),
    );
    assert_eq!(a.compare(&b), b.compare(&a).reverse());
    assert_ordered(&a, &b, &c);
}

#[kani::proof]
fn an_integer_equals_only_the_float_with_its_exact_value() {
    let int: i64 = kani::any();
    let float = f64::from_bits(kani::any());
    if Value::Int(int).compare(&Value::Float(float)) == Ordering::Equal {
        assert!(float < 9_223_372_036_854_775_808.0);
        assert_eq!(float as i64, int);
        assert_eq!(int as f64, float);
    }
}

#[kani::proof]
fn concatenated_keys_name_one_item_of_one_source() {
    let source: usize = kani::any_where(|source| *source < 1 << 16);
    let key: u64 = kani::any_where(|key| *key < 1 << 48);
    let mapped = ConcatModel::map_key(source, ItemKey(key));
    assert_eq!(ConcatModel::source_key(mapped), (source, ItemKey(key)));
}
