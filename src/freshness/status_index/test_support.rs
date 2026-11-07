//! The switches and hooks a test needs inside one status read.
//!
//! Each value is thread-local, and every entry point has a no-op build outside
//! `cfg(test)`, so a test reaches exactly its own read.

use super::verdict::Verdict;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::freshness) enum Step {
    StatusDir,
    Copy,
    Publish,
    Record,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
pub(in crate::freshness) enum Source {
    Pair,
    Captured,
    Refused,
}

/// What one read decided, with the bytes it compared.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::freshness) struct Record {
    pub(in crate::freshness) verdict: Verdict,
    pub(in crate::freshness) snapshot: Vec<u8>,
}

/// The change a test applies to one snapshot's bytes before the
/// verdict.
#[cfg(test)]
pub(in crate::freshness) type SnapshotChange = Box<dyn FnOnce(&mut Vec<u8>)>;

/// A point in a read where a test can act, named by the step it follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::freshness) enum Point {
    /// The live set is read, before any dead key's lock is taken.
    AfterLiveScan,
    /// The reader lock is opened, before the read locks it.
    BeforeReaderLock,
    /// The reader lock is released, before the cleanup locks it.
    BeforeCleanupLock,
}

/// One hook point and the action a test runs there.
#[cfg(test)]
type Armed = (Point, Box<dyn FnOnce()>);

#[cfg(test)]
thread_local! {
    static SOURCE: std::cell::Cell<Option<Source>> = const { std::cell::Cell::new(None) };
    static FORCED: std::cell::Cell<Option<Step>> = const { std::cell::Cell::new(None) };
    static VERDICT: std::cell::Cell<Option<Verdict>> = const { std::cell::Cell::new(None) };
    static MUTATE: std::cell::RefCell<Option<SnapshotChange>> =
        const { std::cell::RefCell::new(None) };
    static RECORD: std::cell::RefCell<Option<Record>> = const { std::cell::RefCell::new(None) };
    static HOOK: std::cell::RefCell<Option<Armed>> = const { std::cell::RefCell::new(None) };
}

/// Arms the one hook this thread runs at `point`.
#[cfg(test)]
pub(in crate::freshness) fn arm(point: Point, run: impl FnOnce() + 'static) {
    HOOK.with(|slot| *slot.borrow_mut() = Some((point, Box::new(run))));
}

/// Runs the armed hook when it names `point`, once.
#[cfg(test)]
pub(in crate::freshness) fn at(point: Point) {
    let taken = HOOK.with(|slot| {
        let mut slot = slot.borrow_mut();
        match slot.as_ref() {
            Some((armed, _)) if *armed == point => slot.take(),
            _ => None,
        }
    });
    if let Some((_, run)) = taken {
        run();
    }
}

#[cfg(not(test))]
pub(in crate::freshness) fn at(_: Point) {}

pub(super) fn source(source: Source) {
    #[cfg(test)]
    SOURCE.with(|slot| slot.set(Some(source)));
    #[cfg(not(test))]
    let _ = source;
}

#[cfg(test)]
pub(in crate::freshness) fn take_source() -> Option<Source> {
    SOURCE.with(|slot| slot.take())
}

#[cfg(test)]
pub(in crate::freshness) fn force(step: Option<Step>) {
    FORCED.with(|slot| slot.set(step));
}

#[cfg(test)]
pub(super) fn forced(step: Step) -> bool {
    FORCED.with(|slot| slot.get() == Some(step))
}

#[cfg(not(test))]
pub(super) fn forced(_: Step) -> bool {
    false
}

#[cfg(test)]
pub(in crate::freshness) fn force_verdict(verdict: Option<Verdict>) {
    VERDICT.with(|slot| slot.set(verdict));
}

#[cfg(test)]
pub(super) fn forced_verdict() -> Option<Verdict> {
    VERDICT.with(std::cell::Cell::get)
}

#[cfg(not(test))]
pub(super) fn forced_verdict() -> Option<Verdict> {
    None
}

#[cfg(test)]
pub(in crate::freshness) fn mutate_with(change: SnapshotChange) {
    MUTATE.with(|slot| *slot.borrow_mut() = Some(change));
}

#[cfg(test)]
pub(super) fn mutate_snapshot(bytes: &mut Vec<u8>) {
    MUTATE.with(|slot| {
        if let Some(change) = slot.borrow_mut().take() {
            change(bytes);
        }
    });
}

#[cfg(not(test))]
pub(super) fn mutate_snapshot(_: &mut Vec<u8>) {}

#[cfg(test)]
pub(super) fn record(verdict: Verdict, snapshot: &[u8]) {
    RECORD.with(|slot| {
        *slot.borrow_mut() = Some(Record {
            verdict,
            snapshot: snapshot.to_vec(),
        });
    });
}

#[cfg(not(test))]
pub(super) fn record(_: Verdict, _: &[u8]) {}

#[cfg(test)]
pub(in crate::freshness) fn take_record() -> Option<Record> {
    RECORD.with(|slot| slot.borrow_mut().take())
}
