//! Keep browser metadata synchronized with the active tile tabs.
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use super::api::Direction;
use super::id::TileId;
use super::signals::Tiles;
use super::signals::TilesCmp;
use super::ui::ROOT_TREE;

pub(super) fn watch(tree: TilesCmp<Rc<Tiles>>) -> Vec<Box<dyn Any>> {
    fn subscribe(node: &Tiles, tree: &TilesCmp<Rc<Tiles>>, subscriptions: &mut Vec<Box<dyn Any>>) {
        macro_rules! watch {
            ($signal:expr) => {{
                let tree = tree.clone();
                subscriptions.push(Box::new($signal.add_subscriber(move |_| update(&tree))));
            }};
        }
        match node {
            Tiles::Tile(tile) => {
                watch!(tile.title);
                watch!(tile.app);
            }
            Tiles::Array {
                direction,
                title,
                selected,
                nodes,
                floating_nodes,
                ..
            } => {
                watch!(direction);
                watch!(title);
                watch!(selected);
                for node in nodes {
                    subscribe(node, tree, subscriptions);
                }
                for floating in floating_nodes {
                    watch!(floating.collapsed);
                    subscribe(&floating.tile, tree, subscriptions);
                }
            }
        }
    }
    let mut subscriptions = Vec::new();
    subscribe(&tree, &tree, &mut subscriptions);
    update(&tree);
    subscriptions
}

thread_local! {
    static ACTIVE_TILE: Cell<Option<TileId>> = const { Cell::new(None) };
}

/// Pointer interaction and keyboard focus both identify the active split pane.
pub(super) fn activate(id: TileId) {
    ACTIVE_TILE.set(Some(id));
    update(&ROOT_TREE.get_value_untracked());
}

fn active_child(node: &Tiles, active: Option<TileId>) -> Option<&Tiles> {
    let Tiles::Array {
        direction,
        selected,
        nodes,
        floating_nodes,
        ..
    } = node
    else {
        return None;
    };
    // Floating tiles are visible alongside the selected tab.
    if let Some(floating) = floating_nodes.iter().find(|floating| {
        !floating.collapsed.get_value_untracked() && contains_active(&floating.tile, active)
    }) {
        return Some(&floating.tile);
    }
    if direction.get_value_untracked() == Direction::Tabbed {
        nodes
            .iter()
            .find(|node| Some(node.id()) == selected.get_value_untracked())
            .or_else(|| nodes.first())
            .map(AsRef::as_ref)
    } else {
        nodes
            .iter()
            .find(|node| contains_active(node, active))
            .or_else(|| nodes.first())
            .map(AsRef::as_ref)
    }
}

fn contains_active(node: &Tiles, active: Option<TileId>) -> bool {
    if Some(node.id()) == active {
        return true;
    }
    match node {
        Tiles::Tile(_) => false,
        Tiles::Array {
            direction,
            selected,
            nodes,
            floating_nodes,
            ..
        } => {
            floating_nodes.iter().any(|floating| {
                !floating.collapsed.get_value_untracked() && contains_active(&floating.tile, active)
            }) || nodes
                .iter()
                .filter(|child| {
                    direction.get_value_untracked() != Direction::Tabbed
                        || Some(child.id()) == selected.get_value_untracked()
                })
                .any(|child| contains_active(child, active))
        }
    }
}

fn update(tree: &Tiles) {
    let active = ACTIVE_TILE.get();
    let mut titles = Vec::new();
    let mut node = tree;
    while let Some(child) = active_child(node, active) {
        if let Tiles::Array {
            direction, nodes, ..
        } = node
        {
            // Only a tab's own child supplies a title, not a floating sibling.
            if direction.get_value_untracked() == Direction::Tabbed
                && nodes.iter().any(|node| node.id() == child.id())
            {
                let title = match child {
                    Tiles::Tile(tile) => tile.title.get_value_untracked(),
                    Tiles::Array { title, .. } => title.get_value_untracked(),
                };
                titles.push(title.to_string());
            }
        }
        node = child;
    }
    titles.reverse();
    let title = if titles.is_empty() {
        "Terrazzo".to_owned()
    } else {
        format!("{} | Terrazzo", titles.join(" < "))
    };
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        document.set_title(&title);
        if let Tiles::Tile(tile) = node {
            if let Ok(Some(icon)) = document.query_selector("link[rel='icon']") {
                let _ = icon.set_attribute("href", tile.app.get_value_untracked().icon());
                let _ = icon.set_attribute("type", "image/svg+xml");
            }
        }
    }
}
