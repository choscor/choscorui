use choscorui_compose::{Property, Runtime, Subscription};
use choscorui_verification::traces;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

const PANIC_VALUE: i32 = 1;
const REMOVE_VALUE: i32 = 2;

type Seen = Rc<[Cell<(i32, i32, i32)>; 3]>;
type Subscriptions = Rc<RefCell<Vec<Subscription>>>;

struct Program {
    runtime: Runtime,
    source: Property<i32>,
    half: Property<i32>,
    copy: Property<i32>,
    seen: Seen,
    effects: Subscriptions,
}

impl Program {
    fn new(behaviors: &str) -> Self {
        let runtime = Runtime::new();
        let source = runtime.property(0);
        let copy = runtime.property(0);
        let input = source.clone();
        let half = runtime.computed(move || input.get() / 2);
        let program = Self {
            runtime,
            source,
            half,
            copy,
            seen: Rc::default(),
            effects: Rc::default(),
        };
        for (index, behavior) in behaviors.split(' ').enumerate() {
            let effect = program.effect(index, behavior.to_owned());
            program.effects.borrow_mut().push(effect);
        }
        program
    }

    fn effect(&self, index: usize, behavior: String) -> Subscription {
        let (source, half, copy) = (self.source.clone(), self.half.clone(), self.copy.clone());
        let (seen, effects) = (self.seen.clone(), self.effects.clone());
        let runtime = self.runtime.clone();
        self.runtime.effect(move || {
            let current = (source.get(), half.get(), copy.get());
            if behavior == "panics" && current.0 == PANIC_VALUE {
                std::panic::resume_unwind(Box::new("effect"));
            }
            seen[index].set(current);
            if behavior == "removes" && current.0 == REMOVE_VALUE {
                let next = effects.borrow()[(index + 1) % 3];
                runtime.unsubscribe(next);
            }
            if behavior == "copies" {
                copy.set(current.0);
            }
        })
    }

    fn apply(&self, operation: &str) -> bool {
        let (name, argument) = operation.split_once(' ').unwrap();
        let argument: i32 = argument.parse().unwrap();
        let run = || match name {
            "set" => self.source.set(argument),
            "batch" => self.runtime.batch(|| {}),
            "unsubscribe" => {
                let effect = self.effects.borrow()[argument as usize - 1];
                self.runtime.unsubscribe(effect);
            }
            _ => panic!("unknown operation {name}"),
        };
        catch_unwind(AssertUnwindSafe(run)).is_err()
    }

    fn observe(&self, panicked: bool) -> String {
        let show = |(source, half, copy): (i32, i32, i32)| format!("{source},{half},{copy}");
        let current = (
            self.source.get_untracked(),
            self.half.get_untracked(),
            self.copy.get_untracked(),
        );
        format!(
            "settled {} {} {} {} {}",
            if panicked { "TRUE" } else { "FALSE" },
            show(current),
            show(self.seen[0].get()),
            show(self.seen[1].get()),
            show(self.seen[2].get())
        )
    }
}

#[test]
fn reactive_runtime_follows_the_tla_model() {
    let mut replayed = 0;
    for line in traces("reactive_flush.txt") {
        let mut steps = line.split_terminator(';');
        let program = Program::new(steps.next().unwrap());
        let mut panicked = false;
        for step in steps {
            if step.starts_with("settled") {
                assert_eq!(program.observe(panicked), step, "{line}");
            } else {
                panicked = program.apply(step);
            }
        }
        replayed += 1;
    }
    assert!(replayed > 50_000, "only {replayed} traces");
}
