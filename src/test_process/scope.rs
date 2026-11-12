use std::cell::RefCell;
use std::fmt::Debug;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::{inputs_from, Inputs};

thread_local! {
    static CURRENT: RefCell<Option<TestScope>> = const { RefCell::new(None) };
}

#[derive(Default)]
pub(super) struct State {
    pub pending: Vec<PathBuf>,
    pub errors: Vec<String>,
    pub live: usize,
    pub finished: bool,
    pub owners: Vec<std::sync::Weak<super::directory::Owner>>,
    pub blocked: bool,
}

#[derive(Clone)]
pub struct TestScope {
    pub(super) inputs: Inputs,
    pub(super) state: Arc<Mutex<State>>,
}

pub trait TestResult {
    fn failed(&self) -> bool;
    fn success() -> Self;
}
impl TestResult for () {
    fn failed(&self) -> bool {
        false
    }
    fn success() -> Self {}
}
impl<E: Debug> TestResult for Result<(), E> {
    fn failed(&self) -> bool {
        self.is_err()
    }
    fn success() -> Self {
        Ok(())
    }
}

impl TestScope {
    pub(super) fn optional() -> Option<Self> {
        CURRENT.with(|c| c.borrow().clone())
    }
    pub fn resource_failure(&self, error: String) {
        eprintln!("{error}");
        let mut state = self.state.lock().unwrap();
        state.blocked = true;
        state.errors.push(error);
    }
    pub(super) fn active_paths() -> Vec<super::TestPath> {
        CURRENT.with(|c| {
            c.borrow()
                .as_ref()
                .map(|scope| {
                    let mut state = scope.state.lock().unwrap();
                    state.owners.retain(|owner| owner.strong_count() != 0);
                    state
                        .owners
                        .iter()
                        .filter_map(|owner| owner.upgrade())
                        .map(super::TestPath::from_owner)
                        .collect()
                })
                .unwrap_or_default()
        })
    }
    pub fn current() -> Self {
        CURRENT
            .with(|c| c.borrow().clone())
            .expect("temporary allocation requires run_test boundary")
    }

    pub fn attach<T>(&self, body: impl FnOnce() -> T) -> T {
        struct Reset(Option<TestScope>);
        impl Drop for Reset {
            fn drop(&mut self) {
                CURRENT.with(|c| *c.borrow_mut() = self.0.take());
            }
        }
        let old = CURRENT.with(|c| c.replace(Some(self.clone())));
        let _reset = Reset(old);
        body()
    }

    pub(super) fn finish(&self, failed: bool) -> Vec<String> {
        let mut state = self.state.lock().unwrap();
        state.finished = true;
        if state.live != 0 {
            let live = state.live;
            state
                .errors
                .push(format!("{live} temporary owners escaped the test boundary"));
            state.blocked = true;
        }
        for path in std::mem::take(&mut state.pending) {
            if failed || state.blocked {
                eprintln!("test-temp-retained: {}", path.display());
            } else if let Err(e) = super::directory::remove(&path) {
                state.errors.push(e);
            }
        }
        std::mem::take(&mut state.errors)
    }
}

pub fn run_test<T: TestResult>(expected_panic: Option<&str>, body: impl FnOnce() -> T) -> T {
    let nested = CURRENT.with(|c| c.borrow().is_some());
    assert!(!nested, "nested test boundary");
    let inputs =
        inputs_from(&std::env::vars_os().collect::<Vec<_>>()).unwrap_or_else(|e| panic!("{e}"));
    let scope = TestScope {
        inputs,
        state: Arc::new(Mutex::new(State::default())),
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scope.attach(body)));
    let expected = match (&result, expected_panic) {
        (Err(p), Some(message)) => {
            let text = p
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| p.downcast_ref::<&str>().copied())
                .unwrap_or("");
            text.contains(message)
        }
        _ => false,
    };
    let failed = match &result {
        Ok(v) => v.failed() || expected_panic.is_some(),
        Err(_) => !expected,
    };
    let errors = scope.finish(failed);
    for e in &errors {
        eprintln!("{e}");
    }
    match result {
        Err(payload) => {
            if expected {
                assert!(errors.is_empty(), "temporary cleanup failed: {errors:?}");
                return T::success();
            }
            std::panic::resume_unwind(payload)
        }
        Ok(value) => {
            assert!(expected_panic.is_none(), "test did not panic as expected");
            if !value.failed() {
                assert!(errors.is_empty(), "temporary cleanup failed: {errors:?}");
            }
            value
        }
    }
}
