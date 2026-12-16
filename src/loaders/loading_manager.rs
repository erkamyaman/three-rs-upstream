//! Three.js LoadingManager. Loaders share the same counters and callbacks.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use unicode_normalization::UnicodeNormalization;

thread_local! {
    static DEFAULT: LoadingManager = LoadingManager::new();
}

/// Shared by loaders constructed without a manager, per thread like the
/// preloaded asset map and three.js's default instance per JS realm.
pub fn default_loading_manager() -> LoadingManager {
    DEFAULT.with(Clone::clone)
}

/// Signal held by a batch of requests. Aborting leaves this signal set and
/// gives subsequent requests a fresh one.
#[derive(Default)]
pub struct AbortSignal(Cell<bool>);

impl AbortSignal {
    /// Whether the originating manager or loader has been aborted.
    pub fn aborted(&self) -> bool {
        self.0.get()
    }

    pub(super) fn abort(&self) {
        self.0.set(true);
    }
}

/// Opaque identity of a registration, for removing just that handler.
#[derive(Clone)]
pub struct HandlerId(Rc<()>);

#[derive(Clone)]
struct Handler {
    id: HandlerId,
    matches: Rc<dyn Fn(&str) -> bool>,
    loader: Rc<dyn Any>,
}

type Progress = Rc<dyn Fn(&str, usize, usize)>;
type ErrorCallback = Rc<dyn Fn(&str)>;
type UrlModifier = Rc<dyn Fn(&str) -> String>;

#[derive(Default)]
struct State {
    loading: bool,
    loaded: usize,
    total: usize,
    on_start: Option<Progress>,
    on_load: Option<Rc<dyn Fn()>>,
    on_progress: Option<Progress>,
    on_error: Option<ErrorCallback>,
    modifier: Option<UrlModifier>,
    handlers: Rc<Vec<Handler>>,
    signal: Option<Rc<AbortSignal>>,
}

/// Tracks cumulative progress across batches. Clones are handles to the same
/// manager. Callbacks may start further loads before a batch finishes.
#[derive(Default, Clone)]
pub struct LoadingManager(Rc<RefCell<State>>);

impl LoadingManager {
    /// A new independent manager. See [default_loading_manager] for the shared one.
    pub fn new() -> Self {
        Self::default()
    }

    /// Called with URL, items loaded, and total when a batch starts.
    pub fn on_start(&self, f: impl Fn(&str, usize, usize) + 'static) -> &Self {
        self.0.borrow_mut().on_start = Some(Rc::new(f));
        self
    }

    /// Called when all outstanding items have ended, including failed ones.
    pub fn on_load(&self, f: impl Fn() + 'static) -> &Self {
        self.0.borrow_mut().on_load = Some(Rc::new(f));
        self
    }

    /// Called with URL and cumulative counts whenever an item ends.
    pub fn on_progress(&self, f: impl Fn(&str, usize, usize) + 'static) -> &Self {
        self.0.borrow_mut().on_progress = Some(Rc::new(f));
        self
    }

    /// Called with the URL of a failed item.
    pub fn on_error(&self, f: impl Fn(&str) + 'static) -> &Self {
        self.0.borrow_mut().on_error = Some(Rc::new(f));
        self
    }

    /// Detach the four event callbacks, preserving counters and URL settings.
    pub fn clear_callbacks(&self) -> &Self {
        let mut s = self.0.borrow_mut();
        s.on_start = None;
        s.on_progress = None;
        s.on_error = None;
        s.on_load = None;
        self
    }

    /// Register an outstanding item and notify the first start of a batch.
    pub fn item_start(&self, url: &str) {
        let (start, loaded, total) = {
            let mut s = self.0.borrow_mut();
            s.total += 1;
            if s.loading {
                return;
            }
            (s.on_start.clone(), s.loaded, s.total)
        };
        if let Some(start) = start {
            start(url, loaded, total);
        }
        self.0.borrow_mut().loading = true;
    }

    /// End an item. Recheck the total after progress listeners have run.
    pub fn item_end(&self, url: &str) {
        let (progress, loaded, total) = {
            let mut s = self.0.borrow_mut();
            s.loaded += 1;
            (s.on_progress.clone(), s.loaded, s.total)
        };
        if let Some(progress) = progress {
            progress(url, loaded, total);
        }
        let done = {
            let mut s = self.0.borrow_mut();
            if s.loaded != s.total {
                return;
            }
            s.loading = false;
            s.on_load.clone()
        };
        if let Some(done) = done {
            done();
        }
    }

    /// Report a failure. As in Three, the caller must still call item_end.
    pub fn item_error(&self, url: &str) {
        let error = self.0.borrow().on_error.clone();
        if let Some(error) = error {
            error(url);
        }
    }

    /// Apply Unicode NFC before the modifier. Leave the modifier's output alone.
    pub fn resolve_url(&self, url: &str) -> String {
        let url: String = url.nfc().collect();
        let modifier = self.0.borrow().modifier.clone();
        match modifier {
            Some(f) => f(&url),
            None => url,
        }
    }

    /// Rewrite normalized asset URLs before cache lookup and loading.
    pub fn set_url_modifier(&self, f: impl Fn(&str) -> String + 'static) -> &Self {
        self.0.borrow_mut().modifier = Some(Rc::new(f));
        self
    }

    /// Restore ordinary URL resolution.
    pub fn clear_url_modifier(&self) -> &Self {
        self.0.borrow_mut().modifier = None;
        self
    }

    /// Register a loader with a predicate in place of JS RegExp. Each lookup
    /// tests the entire original filename, starting with the first predicate.
    pub fn add_handler(
        &self,
        matches: impl Fn(&str) -> bool + 'static,
        loader: Rc<dyn Any>,
    ) -> HandlerId {
        let id = HandlerId(Rc::new(()));
        Rc::make_mut(&mut self.0.borrow_mut().handlers).push(Handler {
            id: id.clone(),
            matches: Rc::new(matches),
            loader,
        });
        id
    }

    /// Remove this registration if still present.
    pub fn remove_handler(&self, id: &HandlerId) -> &Self {
        Rc::make_mut(&mut self.0.borrow_mut().handlers).retain(|h| !Rc::ptr_eq(&h.id.0, &id.0));
        self
    }

    /// Return the first matching loader. Downcast the result to its concrete
    /// type with Rc::downcast. A predicate may update the next lookup's routes.
    pub fn get_handler(&self, file: &str) -> Option<Rc<dyn Any>> {
        // Snapshot the list by reference so matching can mutate registrations
        // without holding a borrow or copying every handler on every lookup.
        let handlers = self.0.borrow().handlers.clone();
        handlers
            .iter()
            .find(|h| (h.matches)(file))
            .map(|h| h.loader.clone())
    }

    /// Lazily share one signal across the current requests.
    pub fn abort_signal(&self) -> Rc<AbortSignal> {
        self.0
            .borrow_mut()
            .signal
            .get_or_insert_with(Rc::default)
            .clone()
    }

    /// Cancel requests holding the current signal. The next request starts fresh.
    pub fn abort(&self) -> &Self {
        if let Some(signal) = self.0.borrow_mut().signal.take() {
            signal.abort();
        }
        self
    }
}
