pub mod shelf {
    pub struct Widget {
        pub size: u32,
    }

    impl Widget {
        pub fn new() -> Widget {
            Widget { size: 0 }
        }
    }

    impl Default for Widget {
        fn default() -> Widget {
            Widget { size: 0 }
        }
    }
}

pub trait Store {
    fn get(&self) -> u32;
    fn put(&self) -> u32 {
        0
    }
}

pub fn outer() {
    fn inner() {
        let take = || 1;
        let _ = take();
    }
    inner();
}

macro_rules! pick {
    () => {};
}

pub enum Level {
    Low,
}

// A comment above the attributes stays outside the span.
#[derive(Debug)]
// A comment between two attributes is inside it.
#[derive(Clone)]
pub struct Marked {
    pub value: u32,
}

pub struct Boxed<T> {
    pub item: T,
}

impl<T> Clone for &Boxed<T> {
    fn clone(&self) -> Self {
        self
    }
}

impl (u32,   u32) {
    pub fn total(&self) -> u32 {
        0
    }
}

mod detached;
