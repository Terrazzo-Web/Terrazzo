use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use scopeguard::guard;
use terrazzo::prelude::*;
use terrazzo::widgets::element_capture::ElementCapture;
use terrazzo::widgets::resize_event::ResizeEvent;
use terrazzo::{autoclone, html, template};
use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlElement;

use super::editor::{EditorDocument, EditorMode, editor_with_options};
use crate::text_editor::file_path::FilePath;
use crate::text_editor::fsio::{self, File, FileMetadata};
use crate::text_editor::manager::{EditorDataState, TextEditorManager};
use crate::text_editor::state::PreviewMode;

terrazzo_css::import_style!(pub(super) style, "folder_diff.scss");

struct Card {
    mounted: Cell<bool>,
    ready: XSignal<bool>,
    anchor: ElementCapture<HtmlElement>,
    check_viewport: Ptr<dyn Fn()>,
    path: FilePath<Arc<Path>>,
    label: String,
    metadata: RefCell<FileMetadata>,
    document: XSignal<Arc<File>>,
    viewed: XSignal<bool>,
    has_diff: XSignal<bool>,
    expanded: XSignal<bool>,
    collapse: XSignal<bool>,
}

impl std::fmt::Debug for Card {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Card")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

#[autoclone]
#[html]
pub(super) fn folder_diff(manager: Ptr<TextEditorManager>, path: FilePath<Arc<Path>>) -> XElement {
    let cards = XSignal::new("folder-diff-cards", Vec::<Ptr<Card>>::new());
    let viewport = ElementCapture::<HtmlElement>::default();
    let weak_cards = cards.downgrade();
    let frame_pending = Ptr::new(Cell::new(false));
    let check_viewport: Ptr<dyn Fn()> = Ptr::new(move || {
        autoclone!(viewport, weak_cards, frame_pending);
        if frame_pending.replace(true) {
            return;
        }
        let check = Closure::once_into_js(move || {
            autoclone!(viewport, weak_cards, frame_pending);
            frame_pending.set(false);
            let Some(cards) = weak_cards.upgrade() else {
                return;
            };
            let Some((top, bottom)) = viewport.try_with(|viewport| {
                (
                    viewport.scroll_top() - 600,
                    viewport.scroll_top() + viewport.client_height() + 600,
                )
            }) else {
                return;
            };
            for card in cards.get_value_untracked() {
                if card.ready.get_value_untracked() || !card.expanded.get_value_untracked() {
                    continue;
                }
                let near = card
                    .anchor
                    .try_with(|anchor| {
                        anchor.is_connected()
                            && anchor.offset_top() <= bottom
                            && anchor.offset_top() + anchor.offset_height() >= top
                    })
                    .unwrap_or(false);
                if near {
                    card.ready.set(true);
                }
            }
        });
        web_sys::window()
            .or_throw("window")
            .request_animation_frame(check.unchecked_ref())
            .or_throw("request animation frame");
    });
    let resize_registration = ResizeEvent::signal().add_subscriber(move |()| {
        autoclone!(check_viewport);
        check_viewport();
    });
    let loading = XSignal::new("folder-diff-loading", true);
    let pending = Ptr::new(Cell::new(0usize));
    let active = Ptr::new(Cell::new(true));
    let lifetime = guard(active.clone(), |active| active.set(false));
    let cache = Ptr::new(RefCell::new(BTreeMap::<String, Ptr<Card>>::new()));
    let update = move |changes: Option<Arc<Vec<FileMetadata>>>| {
        autoclone!(
            cache,
            cards,
            path,
            loading,
            check_viewport,
            manager,
            pending,
            active
        );
        let Some(changes) = changes else {
            loading.set(true);
            return;
        };
        let names = changes
            .iter()
            .filter(|file| !file.is_dir && file.size.is_some())
            .filter(|file| Path::new(file.name.as_ref()).starts_with(path.file.as_ref()))
            .map(|file| file.name.to_string())
            .collect::<std::collections::HashSet<_>>();
        cache.borrow_mut().retain(|name, _| names.contains(name));
        for metadata in changes
            .iter()
            .filter(|file| names.contains(file.name.as_ref()))
        {
            let file = Path::new(metadata.name.as_ref());
            let key = metadata.name.to_string();
            let existing = cache.borrow().get(&key).cloned();
            let card = if let Some(card) = existing {
                let changed = {
                    let old = card.metadata.borrow();
                    old.modified != metadata.modified || old.size != metadata.size
                };
                *card.metadata.borrow_mut() = metadata.clone();
                if !changed
                    || (card.expanded.get_value_untracked()
                        && matches!(&*card.document.get_value_untracked(), File::TextFile { .. }))
                {
                    continue;
                }
                card
            } else {
                let viewed = manager.viewed_paths.borrow().contains(file);
                let card = Ptr::new(Card {
                    mounted: Cell::new(false),
                    ready: XSignal::new("folder-editor-ready", false),
                    anchor: ElementCapture::default(),
                    check_viewport: check_viewport.clone(),
                    path: FilePath {
                        base: path.base.clone(),
                        file: file.into(),
                    },
                    label: file
                        .strip_prefix(path.file.as_ref())
                        .unwrap()
                        .display()
                        .to_string(),
                    metadata: RefCell::new(metadata.clone()),
                    document: XSignal::new(
                        "folder-file-data",
                        Arc::new(File::Error("Loading".into())),
                    ),
                    viewed: XSignal::new("folder-file-viewed", viewed),
                    has_diff: XSignal::new("folder-file-has-diff", false),
                    expanded: XSignal::new("folder-diff-expanded", !viewed),
                    collapse: XSignal::new("folder-diff-collapse", true),
                });
                cache.borrow_mut().insert(key.clone(), card.clone());
                card
            };
            pending.set(pending.get() + 1);
            spawn_local(async move {
                autoclone!(cache, cards, loading, pending, active, manager);
                let result =
                    fsio::client::load_file(manager.remote.clone(), card.path.clone()).await;
                pending.set(pending.get() - 1);
                if !active.get() {
                    return;
                }
                if let Ok(Some(file)) = result {
                    if cache
                        .borrow()
                        .get(&key)
                        .is_some_and(|current| Ptr::ptr_eq(current, &card))
                    {
                        card.has_diff.set(matches!(
                            &file,
                            File::TextFile {
                                original: Some(_),
                                ..
                            }
                        ));
                        card.document.force(Arc::new(file));
                    }
                }
                publish_cards(&cache, &cards);
                loading.set(pending.get() > 0);
            });
        }
        publish_cards(&cache, &cards);
        loading.set(pending.get() > 0);
    };
    update(manager.git_changes.get_value_untracked());
    let registration = manager.git_changes.add_subscriber(update);
    let label = path.full_path().display().to_string();
    let capture_viewport = viewport.capture();
    div(
        class = style::FOLDER_DIFF,
        scroll = move |_: web_sys::Event| {
            autoclone!(check_viewport);
            check_viewport();
        },
        mouseenter = move |_| {
            autoclone!(check_viewport);
            check_viewport();
        },
        class = "folder-diff",
        div(class = style::SUMMARY, "{label}"),
        card_list(manager, cards, loading, check_viewport.clone()),
        after_render = move |element| {
            autoclone!(check_viewport);
            capture_viewport(element);
            check_viewport();
            let _keep = &resize_registration;
            let _keep = &registration;
            let _keep = &lifetime;
        },
    )
}

#[autoclone]
#[html]
#[template(tag = div)]
fn card_list(
    manager: Ptr<TextEditorManager>,
    #[signal] cards: Vec<Ptr<Card>>,
    #[signal] loading: bool,
    check_viewport: Ptr<dyn Fn()>,
) -> XElement {
    if loading && cards.is_empty() {
        return tag("Loading Git changes…");
    }
    if cards.is_empty() {
        return tag(p("No changes in this folder"));
    }
    let count = cards.len();
    tag(
        div(class = style::SUMMARY, "{count} files"),
        cards
            .into_iter()
            .map(|card| card_view(manager.clone(), card))..,
        after_render = move |_| {
            autoclone!(check_viewport);
            check_viewport();
        },
    )
}

// Keep each card's template alive when sibling files are added or removed.
// Applying a fresh editor template here would destroy its undo history and selection.
fn card_view(manager: Ptr<TextEditorManager>, card: Ptr<Card>) -> XElement {
    XElement {
        tag_name: Some("div".into()),
        key: terrazzo::prelude::XKey::Named(card.path.file.display().to_string().into()),
        value: XElementValue::Dynamic(
            (move |template: XTemplate| {
                if !card.mounted.replace(true) {
                    template.apply(|| card_contents(manager.clone(), card.clone()));
                }
                Consumers::default()
            })
            .into(),
        ),
        before_render: None,
        after_render: None,
    }
}

#[html]
fn card_contents(manager: Ptr<TextEditorManager>, card: Ptr<Card>) -> XElement {
    let label = &card.label;
    div(
        key = card.path.file.display().to_string(),
        class = style::FILE_CARD,
        class = "folder-diff-file",
        data_file_path = card.path.file.display().to_string(),
        div(
            class = style::FILE_HEADER,
            expansion_button(card.clone(), card.expanded.clone()),
            span(class = style::FILE_NAME, "{label}"),
            controls(
                manager.clone(),
                card.clone(),
                card.viewed.clone(),
                card.has_diff.clone(),
            ),
        ),
        card_body(
            manager,
            card.clone(),
            card.expanded.clone(),
            card.ready.clone(),
        ),
    )
}

#[html]
#[template(tag = button)]
fn expansion_button(card: Ptr<Card>, #[signal] expanded: bool) -> XElement {
    let chevron = if expanded { "▾" } else { "▸" };
    tag(
        r#type = "button",
        title = if expanded {
            "Minimize file"
        } else {
            "Expand file"
        },
        aria_expanded = expanded.to_string(),
        "{chevron}",
        click = move |_| {
            card.ready.set(true);
            card.expanded.set(!expanded);
        },
    )
}

#[html]
#[template(tag = span)]
fn controls(
    manager: Ptr<TextEditorManager>,
    card: Ptr<Card>,
    #[signal] viewed: bool,
    #[signal] has_diff: bool,
) -> XElement {
    tag(
        class = style::CONTROLS,
        has_diff.then(|| {
            super::toggle_unchanged_regions(
                XSignal::new("folder-show-diff", true),
                card.collapse.clone(),
            )
        })..,
        button(
            r#type = "button",
            class = style::VIEWED,
            title = if viewed {
                "Mark as unviewed"
            } else {
                "Mark as viewed"
            },
            aria_pressed = viewed.to_string(),
            img(
                src = if viewed {
                    crate::assets::icons::viewed()
                } else {
                    crate::assets::icons::unviewed()
                },
                alt = "",
            ),
            "Viewed",
            click = move |_| {
                if viewed {
                    manager.viewed_paths.borrow_mut().remove(&card.path.file);
                } else {
                    manager
                        .viewed_paths
                        .borrow_mut()
                        .insert(card.path.file.clone());
                }
                card.viewed.set(!viewed);
                card.ready.set(true);
                card.expanded.set(viewed);
            },
        ),
    )
}

#[html]
#[template(tag = div)]
fn card_body(
    manager: Ptr<TextEditorManager>,
    card: Ptr<Card>,
    #[signal] expanded: bool,
    #[signal] ready: bool,
) -> XElement {
    if !expanded {
        return tag();
    }
    if !ready {
        return tag(
            class = style::PLACEHOLDER,
            "Loading…",
            after_render = card.anchor.capture(),
        );
    }
    let document = card.document.get_value_untracked();
    let File::TextFile {
        original,
        content,
        read_only,
        ..
    } = &*document
    else {
        return tag();
    };
    let check_viewport = card.check_viewport.clone();
    tag(
        editor_with_options(
            manager,
            EditorDataState {
                path: card.path.clone(),
                data: card.document.clone(),
                cursor_position: None,
            },
            EditorDocument::Text {
                content: content.clone(),
                original: original.clone(),
                read_only: *read_only,
            },
            original.is_some(),
            PreviewMode::Editor,
            card.collapse.clone(),
            EditorMode::FolderDiff,
        ),
        after_render = move |_| check_viewport(),
    )
}

fn publish_cards(cache: &RefCell<BTreeMap<String, Ptr<Card>>>, cards: &XSignal<Vec<Ptr<Card>>>) {
    let next = cache
        .borrow()
        .values()
        .filter(|card| matches!(&*card.document.get_value_untracked(), File::TextFile { .. }))
        .cloned()
        .collect::<Vec<_>>();
    let old = cards.get_value_untracked();
    if old.len() != next.len() || old.iter().zip(&next).any(|(a, b)| !Ptr::ptr_eq(a, b)) {
        cards.force(next);
    }
}
