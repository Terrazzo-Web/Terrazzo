use std::time::Duration;

use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::debounce::DoDebounce as _;
use wasm_bindgen_futures::spawn_local;

use self::diagnostics::warn;
use super::git_diff_ls;
use crate::assets::icons;
use crate::text_editor::manager::SideViewMode;
use crate::text_editor::manager::TextEditorManager;
use crate::text_editor::style;
use crate::text_editor::ui::side_view;

#[html]
pub fn git_button(manager: &Ptr<TextEditorManager>) -> XElement {
    git_button_impl(
        manager.clone(),
        manager.is_git_repo.clone(),
        manager.side_view_mode.clone(),
    )
}

#[autoclone]
#[html]
#[template(tag = span)]
fn git_button_impl(
    manager: Ptr<TextEditorManager>,
    #[signal] is_git_repo: bool,
    #[signal] mode: SideViewMode,
) -> XElement {
    if !is_git_repo {
        return tag(style::display = "none", style::visibility = "hidden");
    }
    let src_signal = XSignal::new(
        "git-icon",
        if mode == SideViewMode::Git {
            icons::git()
        } else {
            icons::hdd()
        },
    );

    #[template(wrap = true)]
    pub fn make_src_signal(#[signal] mut src_signal: &'static str) -> XAttributeValue {
        src_signal
    }

    tag(
        class = style::GIT_BRANCH_PICKER,
        tabindex = "0",
        aria_label = "Compare with local branch",
        mouseenter = refresh_branches_on_enter(manager.clone()),
        branch_menu(manager.clone(), manager.git_branches.clone()),
        img(
            class = style::TOGGLE_EDITOR_DIFF,
            class = (mode == SideViewMode::Git).then_some(style::ACTIVE),
            #[cfg(not(feature = "client-prod"))]
            class = "toggle-git-side-view",
            src %= make_src_signal(src_signal.clone()),
            mouseover = move |_| {
                autoclone!(src_signal);
                src_signal.set(if mode != SideViewMode::Git {
                    icons::git()
                } else {
                    icons::hdd()
                })
            },
            mouseout = move |_| {
                autoclone!(src_signal);
                src_signal.set(if mode == SideViewMode::Git {
                    icons::git()
                } else {
                    icons::hdd()
                })
            },
            title = if mode == SideViewMode::Git {
                "Show files"
            } else {
                "Show Git changes"
            },
            click = move |_| {
                autoclone!(manager);
                let batch = Batch::use_batch("Toggle Git side view");
                match manager.side_view_mode.get_value_untracked() {
                    SideViewMode::Files | SideViewMode::Search => {
                        manager.side_view_mode.set(SideViewMode::Git);
                        refresh(&manager);
                    }
                    SideViewMode::Git => {
                        manager.git_branch.set(None);
                        manager.side_view_mode.set(SideViewMode::Files);
                        refresh_document(&manager);
                        refresh(&manager);
                    }
                }
                drop(batch);
            },
        ),
    )
}

#[autoclone]
pub fn refresh_on_mouse_activity(manager: Ptr<TextEditorManager>) -> impl Fn(web_sys::MouseEvent) {
    let refresh = Duration::from_secs(1)
        .with_max_delay()
        .async_debounce(move |()| {
            autoclone!(manager);
            async move {
                autoclone!(manager);
                if manager.side_view_mode.get_value_untracked() == SideViewMode::Git {
                    refresh_impl(&manager).await;
                }
            }
        });
    move |_| {
        if manager.side_view_mode.get_value_untracked() == SideViewMode::Git {
            drop(refresh(()));
        }
    }
}

#[autoclone]
pub fn refresh(manager: &Ptr<TextEditorManager>) {
    spawn_local(async move {
        autoclone!(manager);
        refresh_branches(&manager).await;
        refresh_impl(&manager).await;
    });
}

async fn refresh_impl(manager: &Ptr<TextEditorManager>) {
    let base = manager.path.base.get_value_untracked();
    let branch = manager.git_branch.get_value_untracked();
    let result = git_diff_ls(manager.remote.clone(), base.clone(), branch.clone()).await;
    if manager.path.base.get_value_untracked() != base
        || manager.git_branch.get_value_untracked() != branch
    {
        return;
    }
    match result {
        Ok(Some(files)) => {
            let side_view = side_view::side_view(manager, &base, &files);
            manager.git_changes.force(Some(std::sync::Arc::new(files)));
            manager.git_side_view.force(Some(side_view));
            manager.is_git_repo.set(true);
        }
        Ok(None) => {
            manager.is_git_repo.set(false);
            manager.git_side_view.force(None);
            manager.git_changes.force(None);
            if manager.side_view_mode.get_value_untracked() == SideViewMode::Git {
                manager.side_view_mode.set(SideViewMode::Files);
            }
        }
        Err(error) => warn!("Failed to load Git status: {error}"),
    }
}

#[html]
#[template(tag = div)]
fn branch_menu(manager: Ptr<TextEditorManager>, #[signal] branches: super::Branches) -> XElement {
    tag(
        class = style::GIT_BRANCH_MENU,
        branches
            .local
            .into_iter()
            .map(move |branch| branch_item(&manager, branch))..,
    )
}

#[autoclone]
#[html]
fn branch_item(manager: &Ptr<TextEditorManager>, branch: String) -> XElement {
    button(
        r#type = "button",
        "{branch}",
        click = move |_| {
            autoclone!(manager);
            manager.flush_editor();
            let batch = Batch::use_batch("Select comparison branch");
            manager.git_branch.set(Some(branch.clone()));
            manager.viewed_paths.borrow_mut().clear();
            manager.git_changes.force(None);
            manager.side_view_mode.set(SideViewMode::Git);
            manager.show_editor_diff.set(true);
            refresh_document(&manager);
            drop(batch);
            refresh(&manager);
        },
    )
}

#[html]
pub fn status_bar(branches: XSignal<super::Branches>, is_git_repo: XSignal<bool>) -> XElement {
    #[template(wrap = true)]
    fn display(
        #[signal] branches: super::Branches,
        #[signal] is_git_repo: bool,
    ) -> XAttributeValue {
        if is_git_repo && !branches.current.is_empty() {
            "block"
        } else {
            "none"
        }
    }

    #[html]
    #[template(tag = span)]
    fn branch_name(#[signal] branches: super::Branches) -> XElement {
        let current = branches.current;
        tag("{current}")
    }

    div(
        class = style::GIT_STATUS_BAR,
        role = "status",
        style::display %= display(branches.clone(), is_git_repo),
        branch_name(branches),
    )
}

#[autoclone]
pub fn refresh_branches_on_enter(manager: Ptr<TextEditorManager>) -> impl Fn(web_sys::MouseEvent) {
    move |_| {
        autoclone!(manager);
        spawn_local(async move {
            autoclone!(manager);
            refresh_branches(&manager).await;
        });
    }
}

async fn refresh_branches(manager: &Ptr<TextEditorManager>) {
    let base = manager.path.base.get_value_untracked();
    match super::git_branches(manager.remote.clone(), base.clone()).await {
        Ok(branches) if manager.path.base.get_value_untracked() == base => {
            manager.git_branches.set(branches);
        }
        Err(error) => warn!("Failed to load Git branches: {error}"),
        _ => (),
    }
}

pub async fn load_file(
    manager: &Ptr<TextEditorManager>,
    path: crate::text_editor::file_path::FilePath<std::sync::Arc<std::path::Path>>,
) -> Result<Option<crate::text_editor::fsio::File>, server_fn::ServerFnError> {
    let branch = manager.git_branch.get_value_untracked();
    let mut file =
        crate::text_editor::fsio::client::load_file(manager.remote.clone(), path.clone()).await?;
    if let Some(branch) = branch
        && matches!(&file, Some(crate::text_editor::fsio::File::TextFile { .. }))
    {
        let original: std::sync::Arc<str> =
            super::git_original(manager.remote.clone(), path.full_path().into(), branch)
                .await?
                .into();
        if let Some(crate::text_editor::fsio::File::TextFile {
            original: baseline,
            original_is_content,
            ..
        }) = &mut file
        {
            *baseline = Some(original);
            *original_is_content = false;
        }
    }
    Ok(file)
}

// Replace only the comparison baseline; keep the latest unsaved editor content.
#[autoclone]
fn refresh_document(manager: &Ptr<TextEditorManager>) {
    use crate::text_editor::fsio::File;
    use crate::text_editor::manager::EditorState;
    manager.flush_editor();
    let state = manager.editor_state.get_value_untracked();
    let EditorState::Data(editor) = &state else {
        return;
    };
    if !matches!(&*editor.data.get_value_untracked(), File::TextFile { .. }) {
        manager.editor_state.force(state);
        return;
    }
    let path = editor.path.clone();
    let branch = manager.git_branch.get_value_untracked();
    spawn_local(async move {
        autoclone!(manager);
        let result = load_file(&manager, path.clone()).await;
        if manager.git_branch.get_value_untracked() != branch {
            return;
        }
        let Ok(Some(File::TextFile { original, .. })) = result else {
            return;
        };
        manager.flush_editor();
        let state = manager.editor_state.get_value_untracked();
        let EditorState::Data(editor) = &state else {
            return;
        };
        if editor.path != path {
            return;
        }
        let mut file = (*editor.data.get_value_untracked()).clone();
        if let File::TextFile {
            original: baseline,
            original_is_content,
            ..
        } = &mut file
        {
            *baseline = original;
            *original_is_content = false;
            editor.data.force(std::sync::Arc::new(file));
            manager.editor_state.force(state);
        }
    });
}
