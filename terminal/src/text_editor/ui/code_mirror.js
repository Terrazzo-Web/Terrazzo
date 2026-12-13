class CodeMirrorJsImpl {
    rootView;
    editorView;
    reloadFromDisk; // Set to true when the file is updated from disk
    basePath;
    fullPath;
    constructor(
        element,
        original,
        content,
        onchange,
        oncursor,
        onflush,
        ondirty,
        cursorPosition,
        basePath,
        fullPath,
        showDiff,
        readOnly = false,
        focusOnMount = true,
    ) {
        this.onchange = onchange;
        this.onflush = onflush;
        this.ondirty = ondirty;
        this.dirty = false;
        this.destroyed = false;
        this.changeTimer = null;
        this.basePath = basePath;
        this.fullPath = fullPath;
        this.reloadFromDisk = true;
        const updateListener = JsDeps.EditorView.updateListener.of((update) => {
            if (!readOnly && !this.reloadFromDisk && update.docChanged) {
                if (!this.dirty) {
                    this.dirty = true;
                    this.ondirty(true);
                }
                clearTimeout(this.changeTimer);
                this.changeTimer = setTimeout(() => this.flush(), 200);
            }
            if (!this.reloadFromDisk && update.selectionSet) {
                const selection = update.state.selection.main;
                oncursor({
                    anchor: selection.anchor,
                    head: selection.head,
                });
            }
        });

        let extensions = [
            JsDeps.EditorState.readOnly.of(readOnly),
            JsDeps.EditorView.editable.of(!readOnly),
            JsDeps.basicSetup,
            JsDeps.search({ top: true }),
            JsDeps.lintGutter(),
            JsDeps.oneDark,
            JsDeps.EditorView.lineWrapping,
            updateListener,
        ];
        const language = getLanguage(fullPath);
        if (language) {
            extensions.push(language());
        }

        const selection = selectionFromCursorPosition(cursorPosition, content.length);
        if (original !== null && original !== undefined) {
            const mergePaneExtensions = [
                JsDeps.EditorView.theme({
                    "&": {
                        minWidth: "0",
                        width: "100%",
                    },
                    ".cm-scroller": {
                        overflowX: "auto",
                    },
                    ".cm-content": {
                        minWidth: "0",
                    },
                    // Keep merge spacers measurable even when the original pane
                    // is hidden. Hiding them makes alignment repeatedly increase
                    // their heights to compensate for the missing DOM space.
                    "&.cm-merge-a .cm-changedLine": {
                        backgroundColor: "rgba(255, 0, 0, 0.20)",
                    },
                    "&.cm-merge-b .cm-changedLine": {
                        backgroundColor: "rgba(46, 160, 67, 0.15)",
                    },
                    "&.cm-merge-a .cm-changedText": {
                        background: "rgba(255, 0, 0, 0.30)",
                    },
                    "&.cm-merge-b .cm-changedText": {
                        background: "rgba(155, 185, 85, 0.40)",
                    },
                }),
            ];
            this.rootView = new JsDeps.MergeView({
                a: {
                    doc: original,
                    extensions: [
                        JsDeps.basicSetup,
                        JsDeps.lintGutter(),
                        JsDeps.oneDark,
                        JsDeps.EditorView.editable.of(false),
                        JsDeps.EditorView.lineWrapping,
                        ...mergePaneExtensions,
                    ],
                },
                b: {
                    doc: content,
                    selection,
                    tooltips: JsDeps.tooltips({
                        position: "absolute",
                    }),
                    extensions: [
                        ...extensions,
                        ...mergePaneExtensions,
                    ],
                },
                // Keep scattered changes precise in files around 2,000 lines,
                // while bounding synchronous work for pathological inputs.
                diffConfig: { override: diffIgnoringWhitespace },
                collapseUnchanged: showDiff ? { margin: 3, minSize: 4 } : undefined,
                parent: element,
            });
            this.showDiff = showDiff;
            if (!showDiff) {
                // Merge alignment still measures both panes. Keep the original
                // at the visible pane's width so wrapped lines have real heights.
                this.rootView.dom.style.position = "relative";
                Object.assign(this.rootView.a.dom.parentElement.style, {
                    position: "absolute",
                    inset: "0",
                    visibility: "hidden",
                    pointerEvents: "none",
                });
            }
            this.rootView.dom.style.overflowX = "auto";
            this.rootView.dom
                .querySelectorAll(".cm-mergeViewEditor")
                .forEach((editor) => {
                    editor.style.flex = "1 1 0";
                    editor.style.minWidth = "0";
                    editor.style.width = !showDiff && editor.contains(this.rootView.a.dom)
                        ? "100%" : "0";
                });
            this.editorView = this.rootView.b;
        } else {
            this.rootView = new JsDeps.EditorView({
                state: JsDeps.EditorState.create({
                    doc: content,
                    selection,
                    tooltips: JsDeps.tooltips({
                        position: "absolute",
                    }),
                    extensions,
                }),
                parent: element,
            });
            this.editorView = this.rootView;
        }
        if (focusOnMount) {
            this.editorView.dispatch({
                selection,
                // Leave context on both sides of restored/search selections,
                // including when wrapped lines are measured after mounting.
                effects: JsDeps.EditorView.scrollIntoView(
                    this.editorView.state.selection.main,
                    { y: "center" },
                ),
            });
            this.editorView.focus();
        }
        this.reloadFromDisk = false;
    }

    set_collapse_unchanged(collapse) {
        if (this.showDiff && this.rootView instanceof JsDeps.MergeView) {
            this.rootView.reconfigure({
                collapseUnchanged: collapse ? { margin: 3, minSize: 4 } : undefined,
            });
        }
    }

    has_pending_changes() {
        return this.dirty;
    }

    flush(immediate = false) {
        clearTimeout(this.changeTimer);
        this.changeTimer = null;
        if (this.destroyed) return;
        if (this.dirty) {
            this.dirty = false;
            this.onchange(this.editorView.state.doc.toString(), immediate);
            this.ondirty(false);
        }
        if (immediate) this.onflush();
    }

    destroy() {
        if (this.destroyed) return;
        this.flush(true);
        this.destroyed = true;
        this.rootView.destroy();
        console.debug(`CodeMirror at path "${this.fullPath}" is destroyed.`);
    }

    set_content(content) {
        // Local edits remain authoritative until they have been emitted.
        if (this.dirty || this.destroyed) return;
        const current = this.editorView.state.doc;
        if (current.toString() === content) return;
        this.reloadFromDisk = true;
        try {
            const changes = {
                from: 0,
                to: current.length,
                insert: content
            };
            const selection = {
                anchor: Math.min(
                    this.editorView.state.selection.main.anchor,
                    content.length)
            };
            this.editorView.dispatch({
                changes,
                selection
            });
        } finally {
            this.reloadFromDisk = false;
        }
    }

    insert_text(text) {
        if (this.editorView.state.readOnly) return;
        const selection = this.editorView.state.selection.main;
        this.editorView.dispatch({
            changes: {
                from: selection.from,
                to: selection.to,
                insert: text,
            },
            selection: {
                anchor: selection.from + text.length,
            },
            scrollIntoView: true,
        });
        this.focus();
    }

    focus() {
        this.editorView.focus();
    }

    cargo_check(diagnostics) {
        const lints = [];
        let docLength = this.editorView.state.doc.length;
        for (const diagnostic of diagnostics) {
            if (diagnostic.file_path != this.fullPath)
                continue;
            for (const span of diagnostic.spans) {
                if (!this.fullPath.endsWith(span.file_name))
                    continue;
                if (span.byte_end >= docLength)
                    continue;
                const severity = diagnostic.level == "error" || diagnostic.level == "warning"
                    ? diagnostic.level
                    : "info";
                const lint = {
                    from: span.byte_start,
                    to: span.byte_end,
                    severity,
                    source: "cargo-check",
                    message: diagnostic.message,
                };
                lints.push(lint);
            }
        }
        const setLintsTransaction = JsDeps.setDiagnostics(this.editorView.state, lints);
        this.editorView.dispatch(setLintsTransaction);
    }
}

function getLanguage(fileName) {
    const lastDotIndex = fileName.lastIndexOf('.');
    if (lastDotIndex === -1 || lastDotIndex === fileName.length - 1) {
        return null;
    }

    const ext = fileName.slice(lastDotIndex + 1).toLowerCase();
    return JsDeps.languages[ext] || null;
}

// Compare without horizontal whitespace, then translate changes back to the
// untouched source documents so highlighting and editing keep their real offsets.
function diffIgnoringWhitespace(a, b) {
    const left = withoutHorizontalWhitespace(a);
    const right = withoutHorizontalWhitespace(b);
    return JsDeps.diff(left.text, right.text, { scanLimit: 100000, timeout: 1000 })
        .map(change => new JsDeps.Change(
            left.offsets[change.fromA], left.offsets[change.toA],
            right.offsets[change.fromB], right.offsets[change.toB],
        ));
}

function withoutHorizontalWhitespace(text) {
    const characters = [];
    const offsets = [];
    // Keep newlines and UTF-16 code units, matching CodeMirror's offset format.
    for (const match of text.matchAll(/\S|\n/g)) {
        characters.push(match[0]);
        offsets.push(match.index);
    }
    offsets.push(text.length);
    return { text: characters.join(''), offsets };
}

function selectionFromCursorPosition(cursorPosition, docLength) {
    if (!cursorPosition) {
        return undefined;
    }
    return {
        anchor: clampCursorOffset(cursorPosition.anchor, docLength),
        head: clampCursorOffset(cursorPosition.head, docLength),
    };
}

function clampCursorOffset(offset, docLength) {
    if (!Number.isInteger(offset)) {
        return 0;
    }
    return Math.max(0, Math.min(offset, docLength));
}

export {
    CodeMirrorJsImpl,
};
