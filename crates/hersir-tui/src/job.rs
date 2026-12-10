//! Work that asks Hersir several things in turn while the screen keeps drawing and the keys keep working: the first-time
//! setup's lookups and its Start (GA-444). A job is written as it reads, one `ask` after the other, as the window's own
//! code awaits each answer; the program goes on with it between two draws (`Job::go_on`, from `App::tick`).
//!
//! Each question goes out through `Source::start`, which answers later (the Hersir on this computer, from a thread) or
//! at once (the demo, a test's fake). A job asks at most one thing per step, so the screen says what it does in between
//! with either.
use crate::source::{Answer, Pending, Source, SourceError};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// What a job's code asks Hersir through.
#[derive(Clone)]
pub struct Caller(Rc<RefCell<Slot>>);

/// Where a job's question is.
enum Slot {
    Nothing,
    /// The code asked it; the next step sends it.
    Asked(&'static str, Value),
    Waiting(Pending),
    Answered(Answer<Value>),
}

impl Caller {
    /// One of the window's commands, with its arguments as the window sends them.
    pub async fn call(&self, cmd: &'static str, args: Value) -> Answer<Value> {
        *self.0.borrow_mut() = Slot::Asked(cmd, args);
        std::future::poll_fn(|_| {
            let mut slot = self.0.borrow_mut();
            match std::mem::replace(&mut *slot, Slot::Nothing) {
                Slot::Answered(answer) => Poll::Ready(answer),
                other => {
                    *slot = other;
                    Poll::Pending
                }
            }
        })
        .await
    }

    /// `call`, its answer read into a type.
    pub async fn ask<T: DeserializeOwned>(&self, cmd: &'static str, args: Value) -> Answer<T> {
        crate::source::read(cmd, self.call(cmd, args).await?)
    }
}

/// A job under way, and what it comes to.
pub struct Job<T> {
    code: Pin<Box<dyn Future<Output = T>>>,
    slot: Rc<RefCell<Slot>>,
}

impl<T> Job<T> {
    pub fn new<F: Future<Output = T> + 'static>(code: impl FnOnce(Caller) -> F) -> Job<T> {
        let slot = Rc::new(RefCell::new(Slot::Nothing));
        Job { code: Box::pin(code(Caller(slot.clone()))), slot }
    }

    /// Goes on as far as it can without waiting: takes an answer that came, and sends the next question. What it came to
    /// once it is done; then it isn't called again.
    pub fn go_on(&mut self, source: &dyn Source) -> Option<T> {
        {
            let mut slot = self.slot.borrow_mut();
            if let Slot::Waiting(pending) = &mut *slot {
                *slot = Slot::Answered(pending.take()?);
            }
        }
        if let Poll::Ready(done) = self.code.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return Some(done);
        }
        let mut slot = self.slot.borrow_mut();
        match std::mem::replace(&mut *slot, Slot::Nothing) {
            Slot::Asked(cmd, args) => *slot = Slot::Waiting(source.start(cmd, args)),
            other => *slot = other,
        }
        None
    }
}

/// What a question that never got an answer says: the thread that asked it is gone.
pub(crate) fn lost() -> SourceError {
    SourceError("Hersir gave no answer.".into())
}
