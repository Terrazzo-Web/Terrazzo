//! Keep browser metadata synchronized with the active tile tabs.
use std::any::Any;
use std::rc::Rc;

use super::api::Direction;
use super::signals::Tiles;
use super::signals::TilesCmp;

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

fn update(tree: &Tiles) {
    fn path(node: &Tiles, titles: &mut Vec<String>) {
        if let Tiles::Array {
            direction,
            selected,
            nodes,
            ..
        } = node
        {
            let child = if direction.get_value_untracked() == Direction::Tabbed {
                nodes
                    .iter()
                    .find(|node| Some(node.id()) == selected.get_value_untracked())
                    .or_else(|| nodes.first())
            } else {
                nodes.first()
            };
            if let Some(child) = child {
                if direction.get_value_untracked() == Direction::Tabbed {
                    let title = match child.as_ref() {
                        Tiles::Tile(tile) => tile.title.get_value_untracked(),
                        Tiles::Array { title, .. } => title.get_value_untracked(),
                    };
                    titles.push(title.to_string());
                }
                path(child, titles);
            }
        }
    }
    let mut titles = Vec::new();
    path(tree, &mut titles);
    titles.reverse();
    let title = if titles.is_empty() {
        "Terrazzo".to_owned()
    } else {
        format!("{} | Terrazzo", titles.join(" < "))
    };
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        document.set_title(&title);
        fn selected_app(node: &Tiles) -> Option<super::app::App> {
            match node {
                Tiles::Tile(tile) => Some(tile.app.get_value_untracked()),
                Tiles::Array {
                    direction,
                    selected,
                    nodes,
                    ..
                } => {
                    let child = if direction.get_value_untracked() == Direction::Tabbed {
                        nodes
                            .iter()
                            .find(|node| Some(node.id()) == selected.get_value_untracked())
                            .or_else(|| nodes.first())
                    } else {
                        nodes.first()
                    };
                    child.and_then(|child| selected_app(child))
                }
            }
        }
        if let Some(app) = selected_app(tree) {
            if let Ok(Some(icon)) = document.query_selector("link[rel='icon']") {
                let _ = icon.set_attribute("href", app.icon());
                let _ = icon.set_attribute("type", "image/svg+xml");
            }
        }
    }
}
