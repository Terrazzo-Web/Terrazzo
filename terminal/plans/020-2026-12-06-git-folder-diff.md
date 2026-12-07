# Git folder diff view

Status: implemented in the UI using the existing Git listing and file loader.

## Behavior

In Git mode, selecting a folder replaces its directory listing with a continuous stack of CodeMirror editors for changed text files recursively beneath that folder. Selecting the repository root includes all eligible changes. Files outside the selected folder are excluded using path-component matching, not string-prefix matching.

- Modified text files show an editable working-copy diff against `HEAD`.
- New text files show a normal editable CodeMirror editor without diff panes.
- Deleted files, non-text files, and unchanged files are omitted. Renames receive no special handling.
- Each file has a small header with its relative path, an independent full/changed control where applicable, and a Viewed control at the top right.
- Modified files default to changed sections only. Reuse the existing single-file full/changed toggle, independently for each file.
- Editors save directly through the existing save behavior.
- Use one shared vertical scrollbar. Keep the existing Git sidebar.
- Normal folder browsing outside Git mode and search results retain their current behavior.

## Manager-local Viewed state

Viewed is UI state only and never changes the Git index.

- Each text editor manager owns a `HashSet` of viewed paths, relative to its base folder.
- New paths start unviewed and expanded, regardless of Git staging state.
- Marking a file viewed adds its path, minimizes it and destroys its CodeMirror instance; the existing editor teardown flushes pending edits.
- Marking a file unviewed removes its path and expands its editor.
- A header chevron allows inspection without changing Viewed state.
- Changing the base folder clears the set. Browser reload creates a fresh empty set; it is not persisted.
- Removing a file does not remove its path from the set. If it returns, it is still viewed.
- Error reporting and save recovery are outside this feature's scope.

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
| Unviewed | Empty white outlined square | Mark as viewed |
| Viewed | White outlined square with a yellow check | Mark as unviewed |

Reuse the existing full/changed icons:

| Current display | Icon | Click action / hover title |
| --- | --- | --- |
| Changed sections only | `icons::chevron_bar_expand()` | Show unchanged regions |
| Full file | `icons::chevron_bar_contract()` | Hide unchanged regions |

New files have no full/changed toggle. A separate header chevron controls editor expansion without staging or unstaging. Give all controls accessible names and hover titles.

## Implementation

1. Reuse the existing Git listing used by the sidebar, sharing its `FileMetadata` results in the UI manager. Recursively filter paths under the selected folder.
2. Reuse the existing file loader and its current/HEAD content. Display entries returned as text files; omit missing files and other file types. Add no backend APIs, file readers, classification, or Git mutation operations.
3. Keep the Viewed path set in the manager. Do not prune it when files disappear or serialize it to persistent state.
4. Reuse the existing editor component with independent document signals and per-file full/changed controls. Use CodeMirror for Markdown too. New files have no original content and use a normal editor.
5. Keep live editors stable during listing refreshes. Rely on existing editor teardown to flush edits during navigation and minimization; do not add a multi-editor flush registry.
6. Manage lazy mounting in Rust/Terrazzo using the shared scroll viewport. Measure after layout, check on scroll/resize, and avoid moving focus when folder editors mount.

## Focused Playwright coverage

Use the existing Bazel Playwright setup and temporary Git repositories.

- Recursive root/subfolder scoping, unchanged/deleted/non-text exclusion, and clean-folder empty state.
- Modified/new editor modes, independent full/changed toggles, and saving multiple files to their correct paths.
- Viewed toggles collapse/destroy and recreate editors without changing the Git index, including repositories without a first commit.
- Existing Git staging state does not initialize Viewed state.
- Viewed paths survive file removal and restoration, but clear on base-folder changes and browser reload.
- Listing refreshes preserve active editor instances.
- Offscreen editors mount when scrolled into view.
- Existing single-file, Markdown, and editor debounce regression targets.

Follow `terminal/AGENTS.md` for validation and flaky-test investigation.
