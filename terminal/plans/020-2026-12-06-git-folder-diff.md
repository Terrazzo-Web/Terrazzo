# Git folder diff view

Status: agreed design and implementation plan; not implemented.

## Behavior

In Git mode, selecting a folder replaces its directory listing with a continuous stack of CodeMirror editors for changed text files recursively beneath that folder. Selecting the repository root includes all eligible changes. Files outside the selected folder are excluded using path-component matching, not string-prefix matching.

- Modified text files show an editable working-copy diff against `HEAD`.
- New text files show a normal editable CodeMirror editor without diff panes.
- Deleted files, non-text files, and unchanged files are omitted.
- Each file has a small header with its relative path, an independent full/changed control where applicable, and a Viewed control at the top right.
- Modified files default to changed sections only. Reuse the existing single-file full/changed toggle, independently for each file.
- Editors save directly through the existing save behavior.
- Use one shared vertical scrollbar. Keep the existing Git sidebar.
- Normal folder browsing outside Git mode and search results retain their current behavior.

## Viewed is Git staging

There is no separately persisted Viewed flag.

- A fully staged file with no unstaged changes is viewed and starts minimized, with only its header mounted.
- A file with any unstaged changes is unviewed and starts expanded, including a partially staged file.
- Marking a file viewed flushes and saves pending edits, stages the complete current file, then minimizes it and destroys its CodeMirror instance.
- Marking a file unviewed unstages it and expands its editor. Modified files initially show changed sections only; new files show their normal editor.
- Expanding or minimizing with the header chevron allows inspection without changing staging state. Destroy the editor when minimized and recreate it when expanded.
- If saving, staging, or unstaging fails, retain the previous Viewed state and surface the error. Do not discard edits.
- Refresh Git status after each operation. If further edits leave unstaged changes, the file is unviewed again.

## Wireframe

```text
┌─────────────────────┬─────────────────────────────────────────────────────┐
│ Changed files       │ terminal/src/ · 3 files                             │
│                     ├─────────────────────────────────────────────────────┤
│ ▾ terminal          │ ▾ ui.rs                  [Full/changed] [□ Viewed]  │
│   ▾ src             ├─────────────────────────┬───────────────────────────┤
│     • ui.rs         │ HEAD                    │ Working copy              │
│     ▾ ui            │ − old line              │ + new line                │
│       • folder.rs   │        ··· unchanged lines hidden ···               │
│       • diff.rs     │ − previous behavior     │ + updated behavior        │
│                     ├─────────────────────────┴───────────────────────────┤
│                     │ ▸ ui/folder.rs                          [✓ Viewed]  │
│                     ├─────────────────────────────────────────────────────┤
│                     │ ▾ ui/diff.rs · New                      [□ Viewed]  │
│                     ├─────────────────────────────────────────────────────┤
│                     │ Full editable file content                          │
│                     │ No diff panes for new files                         │
│                     │                                                     │
└─────────────────────┴─────────────────────────────────────────────────────┘
                          One shared vertical scrollbar
```

`[Full/changed]` denotes the existing icon button, not a new text button. The count includes only eligible displayed files. Show “No changes in this folder” when none qualify.

## Header icons

Proposed Viewed pair, matching the white/yellow icon styling and readable at 20px:

| State | Icon | Hover title |
| --- | --- | --- |
| Unviewed / has unstaged changes | Empty white outlined square | Mark as viewed and stage file |
| Viewed / fully staged | White outlined square with a yellow check | Mark as unviewed and unstage file |

Reuse the existing full/changed icons:

| Current display | Icon | Click action / hover title |
| --- | --- | --- |
| Changed sections only | `icons::chevron_bar_expand()` | Show unchanged regions |
| Full file | `icons::chevron_bar_contract()` | Hide unchanged regions |

New files have no full/changed toggle. A separate header chevron controls editor expansion without staging or unstaging. Give all controls accessible names and hover titles.

## Implementation steps

1. **Represent Git changes and staging accurately.** Extend the current Git listing beyond `FileMetadata` to retain index/worktree status, new-file classification, and rename source paths. Reuse the existing remote service and recursive listing. Read the correct `HEAD` source for renamed files. Exclude deleted and non-text files before creating editors. A fully staged new file still counts as new and uses a normal editor when expanded.
2. **Add the folder-specific Git view.** In `src/text_editor/ui.rs`, choose the new view for folder data while Git mode is active. React to mode and selected-folder changes. Reuse a shared flat Git change list for the sidebar and folder view; sort cards by relative path. Preserve the existing sidebar rather than replacing it with a second navigation model.
3. **Support independent editor lifetimes.** Refactor the manager's single flush callback into per-editor registrations. Each file needs independent document state, save path, watchers, collapse-unchanged setting, and cleanup. Flush every mounted editor before navigating away. Use CodeMirror for these cards, including Markdown files; do not instantiate Milkdown.
4. **Build file cards and controls.** Add compact headers with the filename on the left and existing full/changed plus Viewed controls on the right. Keep state keyed by file identity so status refreshes do not remount editors or overwrite active edits. Minimized cards have no CodeMirror instance. Use content-sized editors in one scrolling container and defer mounting offscreen editors as needed.
5. **Implement stage/unstage actions.** Add scoped remote Git operations for the selected file. Serialize pending saves with staging so the index receives the latest editor content. Stage only that file; unstage without changing its working-copy content. Handle repositories without a `HEAD` commit. Re-query status to reconcile the UI after actions or external changes.
6. **Handle refreshes and errors.** Ignore stale results after folder, remote, or mode changes. Preserve dirty editor content during notifications. Provide loading, empty, and per-file error states. Keep the view and sidebar consistent after edits, external Git changes, and stage/unstage operations.

## Testing strategy

Add focused Playwright coverage to the existing Bazel integration test setup, using the existing text-editor helpers and temporary Git repository fixtures. Assert actual Git index/worktree state alongside visible UI behavior. Do not introduce a separate test framework.

- **Folder scope:** repository root and nested folders include recursive changes; sibling folders and similarly prefixed paths are excluded. Unchanged, deleted, and non-text files have no cards.
- **Editor modes:** modified files use editable diffs and start with unchanged regions hidden; toggling one file does not affect another. New files use a normal editable editor.
- **Independent saves:** edit two files and verify each working-copy path receives the correct content. Navigation flushes pending edits.
- **Initial staging state:** fully staged files start viewed/minimized with no CodeMirror instance. Unstaged and partially staged files start unviewed/expanded.
- **Viewed action:** edit, immediately mark viewed, then verify the saved content is staged, no unstaged changes remain for that file, and its CodeMirror DOM is removed. Other files' index entries remain unchanged.
- **Unviewed action:** unstage and verify working-copy content is preserved, the editor is recreated, and the correct editor mode appears. Include staged new files and repositories without a first commit.
- **Inspection and refresh:** expanding a viewed card does not unstage it. External unstaged edits update Viewed state. Status refreshes and folder switching do not overwrite unsaved content or display stale cards.
- **Failure handling:** failed save/stage/unstage operations retain edits and do not falsely mark a file viewed.

Run the relevant existing Bazel browser test target(s) with `--test_output=errors --verbose_failures`, together with the builds required for the affected client/server code. Investigate suspected flakes with 10 runs and validate fixes with 100 runs, following `AGENTS.md`.
