use crate::failure::{Failure, Thrown};
use crate::fault::{Fault, Kind};
use crate::mailbox::{Completion, Mail};
use crate::runtime::Inner;
use mlua::{Function, IntoLuaMulti, MultiValue, Thread, Value};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};
use tokio::task::AbortHandle;

const TURN: Duration = Duration::from_millis(4);

type Settled = Result<MultiValue, Value>;
type Outcome = Result<MultiValue, Thrown>;

pub(crate) struct Task {
    thread: Thread,
    parent: RefCell<Option<Rc<Task>>>,
    children: RefCell<Vec<Rc<Task>>>,
    waiters: RefCell<Vec<u64>>,
    wait: Cell<Option<u64>>,
    cancelled: Cell<bool>,
    observed: Cell<bool>,
    outcome: RefCell<Option<Outcome>>,
}

impl Task {
    pub(crate) fn observe(&self) {
        self.observed.set(true);
    }

    pub(crate) fn status(&self) -> &'static str {
        match &*self.outcome.borrow() {
            None => "running",
            Some(Ok(_)) => "done",
            Some(Err(thrown)) if thrown.failure.kind == Kind::Cancelled => "cancelled",
            Some(Err(_)) => "failed",
        }
    }

    pub(crate) fn outcome(&self) -> Option<Result<MultiValue, Failure>> {
        self.outcome
            .borrow()
            .as_ref()
            .map(|outcome| outcome.clone().map_err(|thrown| *thrown.failure))
    }

    fn settled(&self) -> Option<Settled> {
        self.outcome
            .borrow()
            .as_ref()
            .map(|outcome| outcome.clone().map_err(|thrown| thrown.value))
    }
}

struct Wait {
    owner: Option<Rc<Task>>,
    thread: Thread,
    abort: Option<AbortHandle>,
}

impl Drop for Wait {
    fn drop(&mut self) {
        if let Some(abort) = &self.abort {
            abort.abort();
        }
    }
}

enum Step {
    Start(Rc<Task>, MultiValue),
    Resume(Option<Rc<Task>>, Thread, Settled),
}

#[derive(Default)]
pub(crate) struct Scheduler {
    steps: RefCell<VecDeque<Step>>,
    waits: RefCell<HashMap<u64, Wait>>,
    last_wait: Cell<u64>,
    current: RefCell<Option<Rc<Task>>>,
    unobserved: RefCell<Vec<Rc<Task>>>,
    running: Cell<bool>,
}

impl Scheduler {
    pub(crate) fn tasks(&self) -> Vec<Rc<Task>> {
        let (steps, waits) = (self.steps.borrow(), self.waits.borrow());
        let stepping = steps.iter().filter_map(|step| match step {
            Step::Start(task, _) => Some(task),
            Step::Resume(owner, ..) => owner.as_ref(),
        });
        let waiting = waits.values().filter_map(|wait| wait.owner.as_ref());
        stepping.chain(waiting).cloned().collect()
    }

    pub(crate) fn clear(&self) {
        self.steps.take();
        self.waits.take();
        self.unobserved.take();
    }
}

impl Inner {
    pub(crate) fn spawn_task(
        &self,
        work: &Function,
        args: impl IntoLuaMulti,
    ) -> Result<Rc<Task>, Fault> {
        let parent = self.scheduler.current.borrow().clone();
        if parent.as_ref().is_some_and(|parent| parent.cancelled.get()) {
            return Err(Fault::cancelled());
        }
        let prepare = || {
            let thread = self.lua.create_thread(self.run.clone())?;
            let mut args = args.into_lua_multi(&self.lua)?;
            args.push_front(Value::Function(work.clone()));
            Ok((thread, args))
        };
        let (thread, args) = prepare().map_err(|error| Fault::of(&error))?;
        let task = Rc::new(Task {
            thread,
            parent: RefCell::new(parent.clone()),
            children: RefCell::default(),
            waiters: RefCell::default(),
            wait: Cell::default(),
            cancelled: Cell::default(),
            observed: Cell::default(),
            outcome: RefCell::default(),
        });
        if let Some(parent) = parent {
            parent.children.borrow_mut().push(task.clone());
        }
        self.enqueue(Step::Start(task.clone(), args));
        Ok(task)
    }

    pub(crate) fn cancel_task(&self, task: &Rc<Task>) {
        if task.outcome.borrow().is_some() || task.cancelled.replace(true) {
            return;
        }
        let children = task.children.borrow().clone();
        for child in &children {
            self.cancel_task(child);
        }
        let mut waits = self.scheduler.waits.borrow_mut();
        let mut owned: Vec<u64> = waits
            .iter()
            .filter(|(_, wait)| is_owner(wait, task))
            .map(|(id, _)| *id)
            .collect();
        owned.sort_unstable();
        let stopped: Vec<Wait> = owned.iter().filter_map(|id| waits.remove(id)).collect();
        drop(waits);
        for wait in stopped {
            self.enqueue(Step::Resume(
                wait.owner.clone(),
                wait.thread.clone(),
                Err(self.error_value(&Fault::cancelled())),
            ));
        }
    }

    pub(crate) fn await_task(
        &self,
        task: &Rc<Task>,
        thread: Thread,
    ) -> Result<Option<Settled>, Fault> {
        task.observe();
        if let Some(settled) = task.settled() {
            return Ok(Some(settled));
        }
        let mut ancestor = self.scheduler.current.borrow().clone();
        while let Some(waiting) = ancestor {
            if Rc::ptr_eq(&waiting, task) {
                return Err(Fault::new(
                    Kind::Invalid,
                    "a task cannot wait for itself or for a task that started it",
                ));
            }
            ancestor = waiting.parent.borrow().clone();
        }
        let wait = self.begin_wait(thread)?;
        task.waiters.borrow_mut().push(wait);
        Ok(None)
    }

    pub(crate) fn begin_wait(&self, thread: Thread) -> Result<u64, Fault> {
        let owner = self.scheduler.current.borrow().clone();
        if owner.as_ref().is_some_and(|owner| owner.cancelled.get()) {
            return Err(Fault::cancelled());
        }
        let id = self.scheduler.last_wait.get() + 1;
        self.scheduler.last_wait.set(id);
        if let Some(owner) = owner.as_ref().filter(|owner| owner.thread == thread) {
            owner.wait.set(Some(id));
        }
        self.scheduler.waits.borrow_mut().insert(
            id,
            Wait {
                owner,
                thread,
                abort: None,
            },
        );
        Ok(id)
    }

    pub(crate) fn forget_wait(&self, id: u64) {
        let removed = self.scheduler.waits.borrow_mut().remove(&id);
        if let Some(owner) = removed.and_then(|wait| wait.owner.clone()) {
            owner.wait.set(None);
        }
    }

    pub(crate) fn abort_with(&self, id: u64, abort: AbortHandle) {
        if let Some(wait) = self.scheduler.waits.borrow_mut().get_mut(&id) {
            wait.abort = Some(abort);
        }
    }

    pub(crate) fn poll(&self) {
        if self.scheduler.running.replace(true) {
            return;
        }
        for mail in self.mailbox.take() {
            match mail {
                Mail::Done(completion) => self.complete(completion),
                Mail::Log(record) => (self.on_log)(&record),
                Mail::Failed(failure) => {
                    if let Some(failure) = failure() {
                        (self.on_error)(&failure);
                    }
                }
            }
        }
        let started = Instant::now();
        loop {
            let Some(step) = self.next_step() else {
                break;
            };
            self.advance(step);
            if started.elapsed() >= TURN {
                break;
            }
        }
        self.scheduler.running.set(false);
        if !self.scheduler.steps.borrow().is_empty() {
            self.mailbox.signal();
        }
        self.report_unobserved();
    }

    fn next_step(&self) -> Option<Step> {
        self.scheduler.steps.borrow_mut().pop_front()
    }

    fn enqueue(&self, step: Step) {
        self.scheduler.steps.borrow_mut().push_back(step);
        if !self.scheduler.running.get() {
            self.mailbox.signal();
        }
    }

    fn complete(&self, completion: Completion) {
        let removed = self.scheduler.waits.borrow_mut().remove(&completion.wait);
        let Some(mut wait) = removed else {
            return;
        };
        wait.abort = None;
        let settled = (completion.deliver)(&self.lua).map_err(|fault| self.error_value(&fault));
        self.enqueue(Step::Resume(
            wait.owner.clone(),
            wait.thread.clone(),
            settled,
        ));
    }

    fn advance(&self, step: Step) {
        let (owner, thread, args) = match step {
            Step::Start(task, _) if task.cancelled.get() => {
                let fault = Fault::cancelled();
                self.finish(&task, Err(self.thrown(fault)));
                return;
            }
            Step::Start(task, args) => {
                let thread = task.thread.clone();
                (Some(task), thread, args)
            }
            Step::Resume(owner, thread, settled) => {
                let (ok, mut args) = match settled {
                    Ok(values) => (true, values),
                    Err(value) => (false, MultiValue::from_iter([value])),
                };
                args.push_front(Value::Boolean(ok));
                (owner, thread, args)
            }
        };
        if !thread.is_resumable() {
            return;
        }
        let main = owner.clone().filter(|owner| owner.thread == thread);
        if let Some(main) = &main {
            main.wait.set(None);
        }
        self.scheduler.current.replace(owner);
        let resumed = self.guarded(|| thread.resume::<MultiValue>(args));
        self.scheduler.current.replace(None);
        match main {
            Some(task) => self.settle(&task, resumed),
            None => {
                if let Err(thrown) = resumed {
                    (self.on_error)(&thrown.failure);
                }
            }
        }
    }

    fn settle(&self, task: &Rc<Task>, resumed: Outcome) {
        let outcome = match resumed {
            Ok(_) if task.thread.is_resumable() => {
                if task.wait.get().is_some() {
                    return;
                }
                let fault = Fault::new(
                    Kind::Invalid,
                    "the task yielded, but nothing will resume it",
                );
                Err(self.thrown(fault))
            }
            Ok(mut values) => match (values.pop_front(), values.front()) {
                (Some(Value::Boolean(true)), _) => Ok(values),
                (_, Some(described)) => Err(self.described(described)),
                _ => Err(self.thrown(Fault::new(Kind::Runtime, "the task failed"))),
            },
            Err(thrown) => Err(thrown),
        };
        self.finish(task, outcome);
    }

    fn finish(&self, task: &Rc<Task>, outcome: Outcome) {
        let failed = matches!(&outcome, Err(thrown) if thrown.failure.kind != Kind::Cancelled);
        task.outcome.replace(Some(outcome));
        let parent = task.parent.take();
        let children = task.children.take();
        for child in &children {
            child.parent.replace(parent.clone());
        }
        if let Some(parent) = &parent {
            let mut siblings = parent.children.borrow_mut();
            siblings.retain(|sibling| !Rc::ptr_eq(sibling, task));
            siblings.extend(children);
        }
        self.scheduler
            .waits
            .borrow_mut()
            .retain(|_, wait| !is_owner(wait, task));
        for id in task.waiters.take() {
            let wait = self.scheduler.waits.borrow_mut().remove(&id);
            if let (Some(wait), Some(settled)) = (wait, task.settled()) {
                self.enqueue(Step::Resume(
                    wait.owner.clone(),
                    wait.thread.clone(),
                    settled,
                ));
            }
        }
        if failed {
            self.scheduler.unobserved.borrow_mut().push(task.clone());
        }
    }

    fn report_unobserved(&self) {
        for task in self.scheduler.unobserved.take() {
            if task.observed.get() {
                continue;
            }
            if let Some(Err(failure)) = task.outcome() {
                (self.on_error)(&failure);
            }
        }
    }
}

fn is_owner(wait: &Wait, task: &Rc<Task>) -> bool {
    wait.owner
        .as_ref()
        .is_some_and(|owner| Rc::ptr_eq(owner, task))
}
