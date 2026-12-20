//! DOM nodes whose globally unique keys survive moves between different subtrees.

use std::cell::Cell;
use std::cell::RefCell;
use std::collections::HashMap;

use crate::prelude::*;

thread_local! {
    // Rendering and browser DOM access are confined to the JavaScript UI thread.
    static STICKY_NODES: RefCell<HashMap<XKey, XTemplate>> = RefCell::new(HashMap::new());
    static STICKY_SCOPE_DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// Retains a rendered node and its bindings when its globally unique key reappears.
///
/// The caller must provide a globally unique key. A cached node is reattached
/// without rebuilding its contents; its existing reactive bindings keep updating.
/// Wrap mutations that may move or remove sticky nodes in a [`StickyScope`].
pub fn sticky_node(node: XElement) -> XElement {
    let key = node.key.clone();
    let tag_name = node.tag_name.clone();
    let initial_node = RefCell::new(Some(node));
    XElement {
        key: key.clone(),
        tag_name,
        value: XElementValue::Dynamic(
            (move |template: XTemplate| {
                let existing = STICKY_NODES.with(|nodes| nodes.borrow().get(&key).cloned());
                if let Some(existing) = existing {
                    template.replace_element(&existing.element());
                } else {
                    template.clone().apply(|| {
                        initial_node
                            .borrow_mut()
                            .take()
                            .or_throw("Initial sticky node")
                    });
                    STICKY_NODES.with(|nodes| nodes.borrow_mut().insert(key.clone(), template));
                }
                Consumers::default()
            })
            .into(),
        ),
        before_render: None,
        after_render: None,
    }
}

/// Batches DOM mutations and releases unattached sticky nodes on drop.
///
/// Open this scope before changing signals, including in asynchronous callbacks.
/// Nested scopes retain detached nodes until the outermost scope ends. Signal
/// updates owned by the scope are rendered before its cleanup runs.
#[must_use = "Keep the scope alive until all signals involved in the move have changed"]
pub struct StickyScope {
    batch: Option<Batch>,
}

impl StickyScope {
    /// Starts a scope in which sticky nodes may be removed and reinserted.
    pub fn new() -> Self {
        STICKY_SCOPE_DEPTH.with(|depth| depth.set(depth.get() + 1));
        Self {
            batch: Some(Batch::use_batch("sticky nodes")),
        }
    }
}

impl Default for StickyScope {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for StickyScope {
    fn drop(&mut self) {
        // Flush the scope's signal updates while detached nodes are still retained.
        drop(self.batch.take());
        let outermost = STICKY_SCOPE_DEPTH.with(|depth| {
            let remaining = depth.get() - 1;
            depth.set(remaining);
            remaining == 0
        });
        if outermost {
            release_unattached_nodes();
        }
    }
}

fn release_unattached_nodes() {
    let removed = STICKY_NODES.with(|nodes| {
        let mut nodes = nodes.borrow_mut();
        let unattached: Vec<_> = nodes
            .iter()
            .filter(|(_, template)| !template.element().is_connected())
            .map(|(key, _)| key.clone())
            .collect();
        unattached
            .into_iter()
            .filter_map(|key| nodes.remove(&key))
            .collect::<Vec<_>>()
    });
    // Dropping rendering bindings can update signals; do not hold the map borrow.
    drop(removed);
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::STICKY_SCOPE_DEPTH;
    use super::StickyScope;
    use crate::prelude::*;

    #[test]
    fn scopes_flush_updates_before_releasing_nodes_and_preserve_nesting() {
        let observed_depth = Rc::new(Cell::new(None));
        let signal = XSignal::new("sticky-scope-test", 0);
        let _subscription = signal.add_subscriber({
            let observed_depth = observed_depth.clone();
            move |_| observed_depth.set(Some(STICKY_SCOPE_DEPTH.with(Cell::get)))
        });
        observed_depth.set(None);
        let outer = StickyScope::new();
        let inner = StickyScope::new();
        signal.set(1);
        assert_eq!(None, observed_depth.get());
        drop(inner);
        assert_eq!(Some(2), observed_depth.get());
        assert_eq!(1, STICKY_SCOPE_DEPTH.with(Cell::get));
        observed_depth.set(None);
        signal.set(2);
        assert_eq!(None, observed_depth.get());
        drop(outer);
        assert_eq!(Some(1), observed_depth.get());
        assert_eq!(0, STICKY_SCOPE_DEPTH.with(Cell::get));
    }
}
