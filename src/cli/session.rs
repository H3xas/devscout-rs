// The per-process state the query verbs share: the freshness validation, and,
// inside `batch`, the graphs and indexes already loaded.
//
// A one-shot call shares its graph with validation and zero-hit advice. A batch
// keeps graphs, manifests and indexes across lines, and one validation for each
// root and asking worktree.
//
// Only the line that opened a validation trusts it for every file. A file can
// change between two lines, so a later line compares the files it shows, and
// opens the validation again when a comparison disagrees with it.

// A cached graph and index live until the process ends: `GraphIndex` borrows
// its graph, so both are leaked to give them one lifetime. The number of roots
// and option sets in one batch bounds the leak, and the process exits when the
// batch does.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::freshness::{validate, FreshnessState};
use crate::graph::{self, Graph, GraphEvidence};
use crate::manifest::{self, ManifestError, Value};
use crate::query::{self, GraphIndex, IndexOptions, LineCache};

/// A value a verb reads: its own when the session keeps no cache, the
/// session's shared one inside a batch.
pub(crate) enum Held<'a, T> {
    Owned(T),
    Shared(&'a T),
}

impl<T> Deref for Held<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        match self {
            Held::Owned(value) => value,
            Held::Shared(value) => value,
        }
    }
}

#[derive(Clone)]
pub(crate) enum GraphHandle {
    OneShot(Rc<Graph>),
    Batch(&'static Graph),
}

impl Deref for GraphHandle {
    type Target = Graph;

    fn deref(&self) -> &Graph {
        match self {
            Self::OneShot(graph) => graph,
            Self::Batch(graph) => graph,
        }
    }
}

struct GraphLoad {
    graph: Option<GraphHandle>,
    evidence: GraphEvidence,
}

fn load_graph<'a>(
    graphs: &'a mut HashMap<PathBuf, GraphLoad>,
    root: &Path,
    batch: bool,
) -> &'a GraphLoad {
    graphs.entry(root.to_path_buf()).or_insert_with(|| {
        count(Load::Graph);
        let (graph, evidence) = graph::read_graph_observed(root);
        let graph = graph.map(|graph| {
            if batch {
                GraphHandle::Batch(Box::leak(Box::new(graph)))
            } else {
                GraphHandle::OneShot(Rc::new(graph))
            }
        });
        GraphLoad { graph, evidence }
    })
}

/// What one read of a root's manifest gave.
pub(crate) type ManifestRead = Result<Option<Value>, ManifestError>;

fn load_manifest(
    manifests: &mut HashMap<PathBuf, Rc<ManifestRead>>,
    root: &Path,
) -> Rc<ManifestRead> {
    let read = || Rc::new(manifest::read_manifest(root));
    Rc::clone(manifests.entry(root.to_path_buf()).or_insert_with(read))
}

pub(crate) fn usable(read: &ManifestRead) -> Option<&Value> {
    read.as_ref().ok().and_then(Option::as_ref)
}

// A validation belongs to the root it checks and to the worktree that asked,
// because `validate::begin` reads the asking worktree from the directory the
// query started in.
type ValidationKey = (PathBuf, Option<PathBuf>);

struct Entry {
    invocation_dir: PathBuf,
    begin: validate::Begin,
    finished: Option<validate::Validation>,
    // The files that `finished` counts as changed.
    changed: BTreeSet<String>,
}

impl Entry {
    fn open(root: &Path, invocation_dir: &Path) -> Entry {
        count(Load::Validation);
        Entry {
            invocation_dir: invocation_dir.to_path_buf(),
            begin: validate::begin(root, invocation_dir),
            finished: None,
            changed: BTreeSet::new(),
        }
    }

    fn finish(
        &mut self,
        graphs: &mut HashMap<PathBuf, GraphLoad>,
        manifests: &mut HashMap<PathBuf, Rc<ManifestRead>>,
        batch: bool,
    ) -> validate::Validation {
        let root = self.begin.root();
        self.finished
            .get_or_insert_with(|| {
                self.begin.finish_with(
                    || load_graph(graphs, root, batch).evidence,
                    || {
                        usable(&load_manifest(manifests, root))
                            .is_some_and(manifest::has_current_paths)
                    },
                    &mut self.changed,
                )
            })
            .clone()
    }
}

#[derive(Default)]
struct State {
    batch: bool,
    // The validation the current call opened, by its key in `validations`.
    current: Option<ValidationKey>,
    // Whether the current call opened that validation itself.
    opened_now: bool,
    validations: HashMap<ValidationKey, Entry>,
    graphs: HashMap<PathBuf, GraphLoad>,
    manifests: HashMap<PathBuf, Rc<ManifestRead>>,
    indexes: HashMap<(PathBuf, IndexOptions), &'static GraphIndex<'static>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn validation_key(root: &Path, invocation_dir: &Path) -> ValidationKey {
    (
        root.to_path_buf(),
        crate::repo::find_repo_root(invocation_dir),
    )
}

/// Batch mode for the life of the guard. Dropping the guard drops every cache
/// and returns to one-shot mode.
pub(crate) struct BatchMode(());

pub(crate) fn enter_batch() -> BatchMode {
    STATE.with(|state| {
        *state.borrow_mut() = State {
            batch: true,
            ..State::default()
        };
    });
    BatchMode(())
}

impl Drop for BatchMode {
    fn drop(&mut self) {
        STATE.with(|state| *state.borrow_mut() = State::default());
    }
}

/// Starts a new call: the validation of the call before it is no longer the
/// current one.
pub(crate) fn start_call() {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.current = None;
        if !state.batch {
            state.graphs.clear();
            state.manifests.clear();
            state.validations.clear();
        }
    });
}

/// Opens the call's validation. Every query verb calls this as soon as it has
/// a root, before any index artifact is read, so the snapshot it takes is
/// earlier than the answer.
pub(crate) fn begin_validation(root: &Path, invocation_dir: &Path) {
    let key = validation_key(root, invocation_dir);
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if !state.batch {
            state.validations.clear();
            state.graphs.clear();
            state.manifests.clear();
        }
        state.opened_now = !state.validations.contains_key(&key);
        if state.opened_now {
            let entry = Entry::open(root, invocation_dir);
            state.validations.insert(key.clone(), entry);
        }
        state.current = Some(key);
    });
}

/// The finished validation of the current call for `root`, run on first use.
/// `None` when the call opened none, or opened it for another root: a verb
/// whose root came from its own path argument rather than from the starting
/// directory.
pub(crate) fn validation_for(root: &Path) -> Option<validate::Validation> {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        let key = state.current.clone()?;
        if key.0 != root {
            return None;
        }
        let State {
            validations,
            graphs,
            manifests,
            batch,
            ..
        } = &mut *state;
        validations
            .get_mut(&key)
            .map(|entry| entry.finish(graphs, manifests, *batch))
    })
}

/// A validation for a root the call did not open one for.
pub(crate) fn fallback_validation(root: &Path, invocation_dir: &Path) -> validate::Validation {
    let key = validation_key(root, invocation_dir);
    STATE.with(|state| {
        let State {
            validations,
            graphs,
            manifests,
            batch,
            ..
        } = &mut *state.borrow_mut();
        if !*batch {
            return Entry::open(root, invocation_dir).finish(graphs, manifests, false);
        }
        validations
            .entry(key)
            .or_insert_with(|| Entry::open(root, invocation_dir))
            .finish(graphs, manifests, true)
    })
}

/// The mapped graph of `root`, or `None` when it has none.
pub(crate) fn graph(root: &Path) -> Option<GraphHandle> {
    STATE.with(|state| {
        let State { graphs, batch, .. } = &mut *state.borrow_mut();
        load_graph(graphs, root, *batch).graph.clone()
    })
}

/// The manifest of `root`, read once per call, and once per batch.
pub(crate) fn manifest(root: &Path) -> Rc<ManifestRead> {
    STATE.with(|state| load_manifest(&mut state.borrow_mut().manifests, root))
}

/// Whether a validation that the current call opened finds every indexed file
/// of `root` unchanged. The answer has read its graph and manifest by then, so
/// the validation still brackets every index artifact that it uses.
pub(crate) fn all_current(root: &Path) -> bool {
    let fresh = |found: validate::Validation| found.state == FreshnessState::Fresh;
    validation_for(root).is_some_and(fresh) && STATE.with(|state| state.borrow().opened_now)
}

/// Compares the files that an answer names with the index when the answer rests
/// on the verdict of an earlier line, because some of them carry no mark that
/// would compare them. A suggested command names a file too, when `format`
/// prints the command. In every other call it reads nothing.
pub(crate) fn compare_shown(
    root: &Path,
    cache: &mut LineCache,
    format: query::Format,
    files: &[&str],
    next: &[query::NextArgv],
) {
    if STATE.with(|state| rests_on_earlier_line(&state.borrow())) {
        let printed = |argv: &&query::NextArgv| {
            format == query::Format::Json || crate::render::is_printed(argv)
        };
        let suggested = next.iter().filter(printed).flatten().map(String::as_str);
        for file in files.iter().copied().chain(suggested) {
            cache.place_changed(root, file);
        }
    }
}

fn rests_on_earlier_line(state: &State) -> bool {
    state.batch && !state.opened_now
}

/// Opens the validation again when this answer rests on the verdict of an
/// earlier line and one of its comparisons disagrees with that verdict. Every
/// verb calls this after it built its answer and before it states the freshness.
pub(crate) fn settle(root: &Path, cache: &LineCache) {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if !rests_on_earlier_line(&state) {
            return;
        }
        let Some(key) = state.current.clone() else {
            return;
        };
        let Some(entry) = state.validations.get_mut(&key) else {
            return;
        };
        let compared = matches!(
            entry.finished.as_ref().map(|found| &found.state),
            Some(FreshnessState::Fresh | FreshnessState::Stale { .. })
        );
        let mut comparisons = cache.comparisons();
        if compared && comparisons.any(|(file, changed)| changed != entry.changed.contains(file)) {
            *entry = Entry::open(root, &entry.invocation_dir.clone());
            state.opened_now = true;
        }
    });
}

/// The query index of `root` under `opts`, built over `graph`, which the
/// caller took from [`graph`] for the same root. Its content keys know what the
/// validation of this answer says.
pub(crate) fn index<'g>(
    root: &Path,
    graph: &'g GraphHandle,
    opts: IndexOptions,
) -> Held<'g, GraphIndex<'g>> {
    let index = held_index(root, graph, opts);
    index.content_keys.set_all_current(all_current(root));
    index
}

fn held_index<'g>(
    root: &Path,
    graph: &'g GraphHandle,
    opts: IndexOptions,
) -> Held<'g, GraphIndex<'g>> {
    let GraphHandle::Batch(shared) = graph else {
        count(Load::Index);
        let manifest = manifest(root);
        let index = query::load_graph_index_from(graph, root, opts, usable(&manifest));
        return Held::Owned(index);
    };
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        let key = (root.to_path_buf(), opts);
        if let Some(cached) = state.indexes.get(&key) {
            return Held::Shared(*cached);
        }
        count(Load::Index);
        let manifest = load_manifest(&mut state.manifests, root);
        let index = query::load_graph_index_from(shared, root, opts, usable(&manifest));
        let built: &'static GraphIndex<'static> = Box::leak(Box::new(index));
        state.indexes.insert(key, built);
        Held::Shared(built)
    })
}

enum Load {
    Graph,
    Index,
    Validation,
}

/// How many graph reads, index builds and validations this thread made since
/// its last [`reset_loads`].
#[cfg(test)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Loads {
    pub(crate) graph_reads: usize,
    pub(crate) index_builds: usize,
    pub(crate) validations: usize,
}

#[cfg(test)]
thread_local! {
    static LOADS: std::cell::Cell<Loads> = std::cell::Cell::new(Loads::default());
}

#[cfg(test)]
fn count(load: Load) {
    LOADS.with(|loads| {
        let mut now = loads.get();
        match load {
            Load::Graph => now.graph_reads += 1,
            Load::Index => now.index_builds += 1,
            Load::Validation => now.validations += 1,
        }
        loads.set(now);
    });
}

#[cfg(not(test))]
fn count(_load: Load) {}

#[cfg(test)]
pub(crate) fn loads() -> Loads {
    LOADS.with(std::cell::Cell::get)
}

#[cfg(test)]
pub(crate) fn reset_loads() {
    LOADS.with(|loads| loads.set(Loads::default()));
}
