import { expect, test } from '@playwright/test';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';

import {
    BASE_URL,
    SECOND,
    createCommittedReadme,
    createFolderTree,
    createTempFile,
    createTempDir,
    editorFindShortcut,
    getCodeMirrorContent,
    getCodeMirrorSearchPanel,
    getFolderFile,
    getMergeViewEditors,
    getSideViewFile,
    getSideViewFolder,
    openFolderFile,
    reopenFolderFile,
    replaceEditorText,
    setBasePath,
} from './text-editor-helpers.mjs';

test.describe('Text editor basic', () => {
    test.describe.configure({ retries: 5 });

    test.beforeEach(async ({ page }) => {
        page.setDefaultTimeout(5 * SECOND);
        page.setDefaultNavigationTimeout(5 * SECOND);
    });

    test('starts the server', async ({ page }) => {
        const response = await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        expect(response?.ok()).toBeTruthy();
    });

    test('copies full and relative paths from the path icons', async ({ page, context }) => {
        test.setTimeout(60 * SECOND);
        await context.grantPermissions(['clipboard-read', 'clipboard-write']);
        const { baseDir, filePath } = await createTempFile('copy path.txt');
        await writeFile(path.join(baseDir, 'second.txt'), '');
        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, 'copy path.txt');
        await openFolderFile(page, 'copy path.txt');

        const expectCopiedPath = async (title, expected) => {
            await page.getByTitle(title, { exact: true }).click();
            await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe(expected);
        };
        await expectCopiedPath('Copy full path', filePath);
        await expectCopiedPath('Copy relative path', 'copy path.txt');

        // The handlers must read the current path after navigating to another file.
        await reopenFolderFile(page, 'second.txt');
        await expect(page.locator('.file-path-selector-field')).toHaveValue(/second\.txt$/);
        await expectCopiedPath('Copy full path', path.join(baseDir, 'second.txt'));
        await expectCopiedPath('Copy relative path', 'second.txt');
    });

    test('flashes a border on focus without moving editor content', async ({ page }) => {
        const { baseDir } = await createTempFile('focus.txt');
        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, 'focus.txt');
        await openFolderFile(page, 'focus.txt');
        const editor = getCodeMirrorContent(page);
        await expect(editor).toBeVisible();
        const result = await editor.evaluate((node) => {
            document.activeElement?.blur();
            const app = node.closest('.text-editor-app');
            const rect = () => {
                const { x, y, width, height } = node.getBoundingClientRect();
                return { x, y, width, height };
            };
            const before = rect();
            node.focus();
            const animation = app.getAnimations({ subtree: true }).find((animation) => animation.animationName === 'trz-focus-flash');
            if (!animation) throw new Error('Missing focus border animation');
            animation.pause();
            animation.currentTime = 0;
            const border = getComputedStyle(app, '::after');
            const flash = { opacity: border.opacity, background: border.backgroundImage, size: border.backgroundSize, sizing: border.boxSizing };
            const during = rect();
            const duration = animation.effect.getTiming().duration;
            animation.finish();
            return { before, during, after: rect(), flash, duration, opacity: getComputedStyle(app, '::after').opacity };
        });
        expect(result.flash.opacity).toBe('1');
        expect(result.flash.sizing).toBe('border-box');
        expect(result.flash.background.match(/linear-gradient/g)).toHaveLength(4);
        expect(result.flash.background).toContain('rgb(0, 128, 0)');
        expect(result.flash.background).toContain('rgba(0, 0, 0, 0)');
        expect(result.flash.size).toBe('100% 10px, 100% 10px, 10px 100%, 10px 100%');
        expect(result.duration).toBe(1500);
        expect(result.opacity).toBe('0');
        expect(result.during).toEqual(result.before);
        expect(result.after).toEqual(result.before);
    });

    test('edits a file', async ({ page }) => {
        test.setTimeout(60 * SECOND);

        const fileName = 'hello.txt';
        const { baseDir, filePath } = await createTempFile(fileName);

        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, fileName);
        await openFolderFile(page, fileName);

        const editor = getCodeMirrorContent(page);
        await expect(editor).toBeVisible({ timeout: 10 * SECOND });
        await editor.click();
        await page.keyboard.type('Hello, world!');

        await expect.poll(async () => readFile(filePath, 'utf8'), { timeout: 10 * SECOND }).toBe('Hello, world!');
    });

    test('flushes pending CodeMirror edits before recreating the editor', async ({ page }) => {
        test.setTimeout(60 * SECOND);
        const { baseDir, fileName, filePath } = await createCommittedReadme('close-flush.txt', 'Original');
        await writeFile(filePath, 'Modified');
        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, fileName);
        await openFolderFile(page, fileName);
        const editor = getCodeMirrorContent(page);
        await expect(editor).toBeVisible({ timeout: 10 * SECOND });
        await expect(page.locator('.toggle-editor-diff')).toBeVisible();
        await replaceEditorText(page, editor, 'Saved before the debounce fires.');
        // Avoid click actionability waits: recreate immediately after input.
        await page.locator('.toggle-editor-diff').evaluate((toggle) => toggle.click());
        await expect(editor.last()).toContainText('Saved before the debounce fires.');
        await expect.poll(async () => readFile(filePath, 'utf8'), { timeout: 2 * SECOND })
            .toBe('Saved before the debounce fires.');
    });

    test('inserts typed input from the editor overlay', async ({ page }) => {
        test.setTimeout(60 * SECOND);

        const fileName = 'overlay.txt';
        const { baseDir, filePath } = await createTempFile(fileName);

        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, fileName);
        await openFolderFile(page, fileName);

        const editor = getCodeMirrorContent(page);
        await expect(editor).toBeVisible({ timeout: 10 * SECOND });

        const overlayButton = page.locator('.code-mirror-editor .input-overlay-button');
        await expect(overlayButton).toBeVisible();
        await overlayButton.click();

        const textarea = page.locator('.code-mirror-editor .input-overlay-textarea');
        const sendButton = page.locator('.code-mirror-editor .input-overlay-send');
        await expect(textarea).toBeVisible();
        await textarea.fill('Hello from overlay');
        await expect(sendButton).toHaveCSS('opacity', '1');
        await sendButton.click();

        await expect(editor).toContainText('Hello from overlay');
        await expect(textarea).toHaveValue('');
        await expect(textarea).toBeHidden();
        await expect.poll(async () => readFile(filePath, 'utf8'), { timeout: 10 * SECOND }).toBe('Hello from overlay');
    });

    test('inserts mocked speech recognition input from the editor overlay', async ({ page }) => {
        test.setTimeout(60 * SECOND);

        await page.addInitScript(() => {
            window.__speechRecognitionStops = 0;

            class MockSpeechRecognition {
                constructor() {
                    this.interimResults = false;
                    this.continuous = false;
                    this.lang = 'en-US';
                }

                start() {
                    setTimeout(() => {
                        this.onresult?.({
                            results: [[{ transcript: 'Hello from speech overlay' }]],
                        });
                    }, 0);
                }

                stop() {
                    window.__speechRecognitionStops += 1;
                    this.onend?.();
                }
            }

            Object.defineProperty(window, 'SpeechRecognition', {
                configurable: true,
                value: MockSpeechRecognition,
            });
            Object.defineProperty(window, 'webkitSpeechRecognition', {
                configurable: true,
                value: MockSpeechRecognition,
            });
        });

        const fileName = 'speech-overlay.txt';
        const { baseDir, filePath } = await createTempFile(fileName);

        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, fileName);
        await openFolderFile(page, fileName);

        const editor = getCodeMirrorContent(page);
        await expect(editor).toBeVisible({ timeout: 10 * SECOND });

        const overlayButton = page.locator('.code-mirror-editor .input-overlay-button');
        await expect(overlayButton).toBeVisible();
        await overlayButton.click();
        await overlayButton.click();

        const textarea = page.locator('.code-mirror-editor .input-overlay-textarea');
        const sendButton = page.locator('.code-mirror-editor .input-overlay-send');
        await expect(textarea).toHaveValue('Hello from speech overlay');
        await expect(sendButton).toHaveCSS('opacity', '1');
        await sendButton.click();

        await expect(editor).toContainText('Hello from speech overlay');
        await expect(textarea).toHaveValue('');
        await expect(textarea).toBeHidden();
        await expect.poll(() => page.evaluate(() => window.__speechRecognitionStops)).toBe(1);
        await expect.poll(async () => readFile(filePath, 'utf8'), { timeout: 10 * SECOND }).toBe('Hello from speech overlay');
    });

    test('remembers the cursor position when reopening a file', async ({ page }) => {
        test.setTimeout(60 * SECOND);

        const firstFile = 'first.txt';
        const secondFile = 'second.txt';
        const { baseDir, filePath: firstPath } = await createTempFile(firstFile);
        const secondPath = path.join(baseDir, secondFile);
        await writeFile(firstPath, ['alpha line', 'bravo line', 'charlie line'].join('\n'));
        await writeFile(secondPath, 'Second file');

        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, firstFile);
        await openFolderFile(page, firstFile);

        const editor = getCodeMirrorContent(page);
        await expect(editor).toContainText('bravo line', { timeout: 10 * SECOND });
        await editor.click();
        await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowUp' : 'Control+Home');
        await page.keyboard.press('ArrowDown');
        for (let i = 0; i < 'bravo'.length; i += 1) {
            await page.keyboard.press('ArrowRight');
        }
        await page.waitForTimeout(2 * SECOND);

        await getSideViewFolder(page, '').locator('span').first().click();
        await expect(getFolderFile(page, secondFile)).toBeVisible({ timeout: 10 * SECOND });
        await openFolderFile(page, secondFile);

        await expect(getSideViewFile(page, firstFile)).toBeVisible({ timeout: 10 * SECOND });
        await expect(getSideViewFile(page, secondFile)).toBeVisible({ timeout: 10 * SECOND });
        await expect(editor).toContainText('Second file', { timeout: 10 * SECOND });

        await getSideViewFile(page, firstFile).locator('span').first().click();
        await expect(editor).toContainText('bravo line', { timeout: 10 * SECOND });
        await editor.evaluate((node) => node.focus());
        await page.keyboard.insertText(' remembered');
        await expect.poll(async () => readFile(firstPath, 'utf8'), { timeout: 10 * SECOND }).toBe(
            ['alpha line', 'bravo remembered line', 'charlie line'].join('\n'),
        );
        await expect.poll(async () => readFile(secondPath, 'utf8'), { timeout: 10 * SECOND }).toBe('Second file');
    });

    for (const order of ['search', 'git', 'git-search', 'search-git']) {
        test(`preserves the files side view through ${order}`, async ({ page }) => {
            test.setTimeout(60 * SECOND);
            const { baseDir } = await createCommittedReadme('original.txt', 'original content');
            await writeFile(path.join(baseDir, 'changed.txt'), 'needle content');
            await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
            await setBasePath(page, baseDir, 'original.txt');
            await openFolderFile(page, 'original.txt');
            await expect(getCodeMirrorContent(page)).toContainText('original content');
            await expect(getSideViewFile(page, 'original.txt')).toBeVisible();

            const git = page.locator('.toggle-git-side-view');
            const search = page.locator('.text-editor-search-input');
            for (const mode of order.split('-')) {
                if (mode === 'git') {
                    await git.click();
                    await expect(git).toHaveAttribute('title', 'Show files');
                    await expect(getSideViewFile(page, 'changed.txt')).toBeVisible();
                } else {
                    await page.locator('.text-editor-search-toggle').click();
                    await search.fill('needle');
                    await search.press('Enter');
                    await expect(page.locator('.side-view-search-file').filter({ hasText: 'changed.txt' })).toBeVisible();
                }
            }

            // Open a file while the files tree is hidden.
            const filePath = page.locator('.file-path-selector-field');
            await filePath.fill('changed.txt');
            const savedFiles = page.waitForResponse((response) => {
                const request = response.request();
                const body = request.postData() ?? '';
                return request.method() === 'POST' && response.ok()
                    && body.includes('"original.txt"') && body.includes('"changed.txt"');
            });
            await filePath.blur();
            await savedFiles;
            await expect(getCodeMirrorContent(page)).toContainText('needle content');

            if (order.endsWith('git')) {
                await git.click();
            }
            if (order.includes('search')) {
                await page.locator('.text-editor-search-toggle').click();
            }
            await expect(getSideViewFile(page, 'original.txt')).toBeVisible();
            await expect(getSideViewFile(page, 'changed.txt')).toBeVisible();
            await expect(page.locator('.side-view-search-file')).toHaveCount(0);

            // Saving while hidden must also persist the file tree, never the temporary tree.
            await page.reload({ waitUntil: 'domcontentloaded' });
            await expect(getSideViewFile(page, 'original.txt')).toBeVisible();
            await expect(getSideViewFile(page, 'changed.txt')).toBeVisible();
        });
    }

    test('shows Tantivy file results with exact matching rows and hover context', async ({ page }) => {
        test.setTimeout(60 * SECOND);
        const baseDir = await createTempDir();
        await promisify(execFile)('git', ['init', '--quiet'], { cwd: baseDir });
        const lines = [
            '// 🦀 context above',
            'struct Settings {',
            '    certificate_sha256: String,',
            '    host: String,',
            '}',
            '// context below',
            'let certificate_sha256 = None;',
        ];
        await writeFile(path.join(baseDir, 'settings.rs'), lines.join('\r\n'));
        await writeFile(path.join(baseDir, 'unrelated.rs'), 'let host = localhost;\n');
        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, 'settings.rs');
        await page.locator('.text-editor-search-toggle').click();
        await page.locator('.text-editor-search-input').fill('certificate_sha256');
        // Search currently runs on keydown after a short debounce.
        await page.locator('.text-editor-search-input').press('Enter');
        const file = page.locator('.side-view-search-file').filter({ hasText: 'settings.rs' });
        await expect(file).toBeVisible({ timeout: 20 * SECOND });
        await expect(page.locator('.side-view [data-file-path="unrelated.rs"]')).toHaveCount(0);
        await expect(page.locator('.side-view [data-folder-path="settings.rs"]')).toHaveCount(0);
        const matches = file.locator('.side-view-search-match');
        await expect(matches).toHaveCount(2);
        await expect(matches.nth(0)).toHaveText('3certificate_sha256: String,');
        await expect(matches.nth(1)).toHaveText('7let certificate_sha256 = None;');
        await expect(matches.filter({ hasText: 'host: String' })).toHaveCount(0);
        await matches.nth(0).hover();
        const preview = page.locator('.search-match-preview');
        await expect(preview).toBeVisible();
        await expect(preview.locator('code')).toHaveCount(5);
        await expect(preview.locator('mark')).toHaveText(['certificate_sha256']);
        await expect(preview).toContainText('// 🦀 context above');
        await expect(preview).toContainText('    host: String,');
        await expect(preview).not.toContainText('// context below');
        await page.locator('.text-editor-search-input').hover();
        await expect(preview).toBeHidden();
        await matches.nth(1).click();
        await expect(getCodeMirrorContent(page).locator('.cm-line')).toHaveText(lines);
        await expect(matches).toHaveCount(2);
        await expect.poll(async () => page.locator('.cm-activeLine').innerText()).toBe('let certificate_sha256 = None;');
        await file.locator('summary').click({ position: { x: 4, y: 8 } });
        await expect(matches.nth(0)).toBeHidden();
    });

    test.describe('Search result scrolling', () => {
        test.describe.configure({ retries: 0 });

        test('keeps a clicked match visible with surrounding lines in a long file', async ({ page }) => {
            test.setTimeout(60 * SECOND);
            await page.setViewportSize({ width: 1165, height: 720 });
            const baseDir = await createTempDir();
            await promisify(execFile)('git', ['init', '--quiet'], { cwd: baseDir });
            const lines = Array.from({ length: 500 }, (_, index) =>
                index % 20 === 0 ? `// ${'wrapped context '.repeat(30)}` : `// filler ${index + 1}`,
            );
            lines[32] = 'let first = certificate_sha256(cert.as_ref());';
            lines[403] = 'let sha256 = certificate_sha256(cert.as_ref());';
            await writeFile(path.join(baseDir, 'settings.rs'), lines.join('\n'));
            await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
            await setBasePath(page, baseDir, 'settings.rs');
            await page.locator('.text-editor-search-toggle').click();
            await page.locator('.text-editor-search-input').fill('certificate_sha256');
            await page.locator('.text-editor-search-input').press('Enter');
            const matches = page.locator('.side-view-search-match');
            await expect(matches).toHaveCount(2, { timeout: 20 * SECOND });

            for (const line of [404, 33]) {
                await page.locator(`.side-view-search-match[data-line="${line}"]`).click();
                const selected = page.locator('.cm-activeLine');
                await expect(selected).toHaveText(lines[line - 1]);
                // DOM presence alone does not mean the row is visible inside the scroller.
                await expect.poll(() => selected.evaluate((node) => {
                    const row = node.getBoundingClientRect();
                    const scroller = node.closest('.cm-scroller').getBoundingClientRect();
                    const top = Math.max(0, scroller.top);
                    const bottom = Math.min(window.innerHeight, scroller.bottom);
                    return row.top >= top + 2 * row.height && row.bottom <= bottom - 2 * row.height;
                })).toBe(true);
            }
        });
    });

    test('finds text in the editor and selects the matching row', async ({ page }) => {
        test.setTimeout(60 * SECOND);

        const fileName = 'hello.txt';
        const { baseDir, filePath } = await createTempFile(fileName);
        const content = Array.from({ length: 300 }, (_, index) => `Hello, World! ${index + 1}`).join('\n');

        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, fileName);
        await openFolderFile(page, fileName);

        const editor = getCodeMirrorContent(page);
        await expect(editor).toBeVisible({ timeout: 10 * SECOND });
        await replaceEditorText(page, editor, content);

        await expect.poll(async () => readFile(filePath, 'utf8'), { timeout: 10 * SECOND }).toBe(content);

        await page.keyboard.press(editorFindShortcut());

        const searchPanel = getCodeMirrorSearchPanel(page);
        await expect(searchPanel).toBeVisible({ timeout: 10 * SECOND });
        await searchPanel.locator('input[name="search"]').click();
        await page.keyboard.type('! 8');
        await page.keyboard.press('Enter');

        const selectedSearchMatchLine = getCodeMirrorContent(page).locator('.cm-line', {
            has: page.locator('.cm-searchMatch-selected'),
        });
        await expect(selectedSearchMatchLine).toHaveText('Hello, World! 8', { timeout: 10 * SECOND });
    });

    test('shows a git diff for modified files and returns to plain view when reverted', async ({ page }) => {
        test.setTimeout(60 * SECOND);

        const { baseDir, fileName, filePath } = await createCommittedReadme('README.txt');

        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, fileName);
        await openFolderFile(page, fileName);

        await expect(getMergeViewEditors(page)).toHaveCount(1, { timeout: 10 * SECOND });
        const plainEditor = getCodeMirrorContent(page).first();
        await expect(plainEditor).toContainText('Hello, World!', { timeout: 10 * SECOND });

        const diffToggle = page.locator('.toggle-editor-diff');
        await expect(diffToggle).toBeHidden();
        await plainEditor.evaluate((node) => { window.__originalEditor = node; });
        await replaceEditorText(page, plainEditor, 'Bonjour, Monde!');
        await expect.poll(async () => readFile(filePath, 'utf8'), { timeout: 10 * SECOND }).toBe('Bonjour, Monde!');

        // Availability updates without reopening or replacing the live editor.
        await expect.poll(() => plainEditor.evaluate((node) => node === window.__originalEditor)).toBe(true);
        await expect(diffToggle).toBeVisible({ timeout: 10 * SECOND });
        await expect(diffToggle).toHaveAttribute('title', 'Show diff');
        await expect(page.locator('.cm-merge-b .cm-changedLine:visible')).not.toHaveCount(0);
        await diffToggle.click();
        await expect(diffToggle).toHaveAttribute('title', 'Hide diff');

        await expect(getMergeViewEditors(page)).toHaveCount(2, { timeout: 10 * SECOND });
        const diffEditors = getCodeMirrorContent(page);
        await expect(diffEditors.nth(0)).toContainText('Hello, World!', { timeout: 10 * SECOND });
        await expect(diffEditors.nth(1)).toContainText('Bonjour, Monde!', { timeout: 10 * SECOND });

        await replaceEditorText(page, diffEditors.nth(1), 'Hello, World!');
        await expect.poll(async () => readFile(filePath, 'utf8'), { timeout: 10 * SECOND }).toBe('Hello, World!');

        await expect(diffToggle).toBeHidden({ timeout: 10 * SECOND });
        await reopenFolderFile(page, fileName);

        await expect(getMergeViewEditors(page)).toHaveCount(1, { timeout: 10 * SECOND });
        await expect(getCodeMirrorContent(page)).toHaveCount(1, { timeout: 10 * SECOND });
        await expect(getCodeMirrorContent(page).first()).toContainText('Hello, World!', { timeout: 10 * SECOND });
    });

    test('keeps single-pane editor height bounded while scrolling wrapped lines', async ({ page }) => {
        test.setTimeout(60 * SECOND);
        const content = Array.from({ length: 100 }, (_, index) =>
            `Line ${index}: ${'wrapped content '.repeat(12)}`).join('\n');
        const { baseDir, fileName } = await createCommittedReadme('wrapped.txt', content);
        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, fileName);
        await openFolderFile(page, fileName);
        const editor = getMergeViewEditors(page);
        await expect(editor).toHaveCount(1);
        const mergeView = page.locator('.code-mirror-editor .cm-mergeView');
        // A narrow pane makes line wrapping and merge alignment participate.
        await mergeView.evaluate((node) => { node.style.width = '400px'; });
        await expect(editor.locator('.cm-line').first()).toBeVisible();
        const scroller = editor.locator('.cm-scroller');
        // Off-screen lines have estimated heights. Bound the document using a
        // rendered line instead; all 100 fixture lines have similar lengths.
        const lineHeight = await editor.locator('.cm-line').first()
            .evaluate((node) => node.getBoundingClientRect().height);
        await mergeView.hover();
        for (let index = 0; index < 40; index++) {
            await page.mouse.wheel(0, 600);
            await page.evaluate(() => new Promise((resolve) =>
                requestAnimationFrame(() => requestAnimationFrame(resolve))));
        }
        expect(await scroller.evaluate((node) => node.scrollHeight)).toBeLessThan(lineHeight * 100 * 1.5);
        await expect(editor.locator('.cm-line').filter({ hasText: /^Line 99:/ })).toBeVisible();
    });

    test('updates diff availability while typing in a large file without replacing the editor', async ({ page }) => {
        test.setTimeout(60 * SECOND);
        const original = Array.from({ length: 2000 }, (_, index) => `${index}: ${'unchanged '.repeat(30)}`).join('\n') + '\noriginal';
        const modified = original.slice(0, -8) + 'modified';
        const { baseDir, fileName, filePath } = await createCommittedReadme('large.txt', original);
        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, fileName);
        await openFolderFile(page, fileName);
        const editor = getCodeMirrorContent(page);
        const diffToggle = page.locator('.toggle-editor-diff');
        await expect(editor).toBeVisible();
        await expect(diffToggle).toBeHidden();
        await editor.evaluate((node) => { window.__largeEditor = node; node.focus(); });
        await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowDown' : 'Control+End');
        for (let index = 0; index < 8; index += 1) await page.keyboard.press('Backspace');
        await page.keyboard.type('modified', { delay: 10 });
        await expect(diffToggle).toBeVisible({ timeout: 10 * SECOND });
        await expect.poll(() => editor.evaluate((node) => node === window.__largeEditor)).toBe(true);
        await expect.poll(async () => readFile(filePath, 'utf8'), { timeout: 10 * SECOND }).toBe(modified);
        await expect(getMergeViewEditors(page)).toHaveCount(1);
    });

    test('preserves unchanged regions in a complex 2000-line diff and wraps both panes', async ({ page }) => {
        test.setTimeout(60 * SECOND);
        const lines = Array.from({ length: 2000 }, (_, index) =>
            `Line ${index}: ${'unchanged text '.repeat(12)}`);
        const original = lines.join('\n');
        const modified = lines.map((line, index) => index % 20 === 10
            ? `Replacement ${index}: ${'different content '.repeat(40)}`
            : line).join('\n');
        const { baseDir, fileName, filePath } = await createCommittedReadme('complex.txt', original);
        await writeFile(filePath, modified);
        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, fileName);
        await openFolderFile(page, fileName);
        await page.locator('.toggle-editor-diff').click();
        const editors = getMergeViewEditors(page);
        await expect(editors).toHaveCount(2);
        for (let index = 0; index < 2; index++) {
            await expect(editors.nth(index).locator('.cm-content')).toHaveCSS('white-space', /pre-wrap|break-spaces/);
        }
        // Unchanged context should remain collapsible despite the many edits.
        await expect(page.locator('.code-mirror-editor .cm-collapsedLines').first()).toBeVisible();
        await page.locator('.toggle-unchanged-regions').click();
        const current = editors.nth(1).locator('.cm-content');
        await editors.nth(1).locator('.cm-scroller').evaluate((node) => {
            node.scrollTop = (node.scrollHeight - node.clientHeight) / 2;
        });
        const unchangedMiddle = current.locator('.cm-line').filter({ hasText: /^Line \d+: unchanged text/ }).first();
        await expect(unchangedMiddle).toBeVisible();
        await expect(unchangedMiddle).not.toHaveClass(/cm-changedLine/);
        await current.focus();
        await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowDown' : 'Control+End');
        const lastLine = current.locator('.cm-line').filter({ hasText: 'Line 1999:' });
        await expect(lastLine).toBeVisible();
        await expect(lastLine).not.toHaveClass(/cm-changedLine/);
    });

    test('toggles unchanged regions with diff controls on the same row', async ({ page }) => {
        test.setTimeout(60 * SECOND);
        const original = Array.from({ length: 60 }, (_, index) => `Original line ${index + 1}`).join('\n');
        const modified = original.replace('Original line 30', 'Modified line 30');
        const { baseDir, fileName, filePath } = await createCommittedReadme('context.txt', original);
        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, baseDir, fileName);
        await openFolderFile(page, fileName);
        await replaceEditorText(page, getCodeMirrorContent(page), modified);

        const diffToggle = page.locator('.toggle-editor-diff');
        const contextToggle = page.locator('.toggle-unchanged-regions');
        await expect(diffToggle).toBeVisible();
        await expect(contextToggle).toBeHidden();
        await diffToggle.click();
        await expect(getMergeViewEditors(page)).toHaveCount(2);
        await expect(contextToggle).toHaveAttribute('title', 'Show unchanged regions');
        await expect(contextToggle).toHaveAttribute('src', /chevron-bar-expand\.svg$/);
        const collapsed = page.locator('.code-mirror-editor .cm-collapsedLines');
        await expect(collapsed.first()).toBeVisible();

        // The buttons must be horizontally adjacent, including their actual rendered wrappers.
        await expect.poll(async () => {
            const diff = await diffToggle.boundingBox();
            const context = await contextToggle.boundingBox();
            return diff && context && Math.abs(diff.y - context.y) < 2 && diff.x >= context.x + context.width;
        }).toBe(true);
        const currentEditor = getCodeMirrorContent(page).nth(1);
        await currentEditor.evaluate((node) => { window.__diffEditor = node; });
        await contextToggle.click();
        await expect(collapsed).toHaveCount(0);
        await expect(contextToggle).toHaveAttribute('title', 'Hide unchanged regions');
        await expect(contextToggle).toHaveAttribute('src', /chevron-bar-contract\.svg$/);
        await expect.poll(() => currentEditor.evaluate((node) =>
            window.JsDeps.EditorView.findFromDOM(node).state.doc.toString(),
        )).toBe(modified);
        await contextToggle.click();
        await expect(collapsed.first()).toBeVisible();
        await expect.poll(() => currentEditor.evaluate((node) => node === window.__diffEditor)).toBe(true);
        await expect.poll(async () => readFile(filePath, 'utf8')).toBe(modified);
        await diffToggle.click();
        await expect(contextToggle).toBeHidden();
        await expect(getMergeViewEditors(page)).toHaveCount(1);
        await expect(getCodeMirrorContent(page)).toContainText('Modified line 30');
    });

    test('expands and collapses side-view folder nodes', async ({ page }) => {
        test.setTimeout(60 * SECOND);

        const root = await createFolderTree();

        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await setBasePath(page, root, 'a');
        await openFolderFile(page, 'a/');
        await openFolderFile(page, 'a2.txt');

        await expect(getCodeMirrorContent(page)).toContainText('I am Bob', { timeout: 10 * SECOND });
        await expect(getSideViewFile(page, 'a/a2.txt')).toBeVisible({ timeout: 10 * SECOND });
        await expect(getSideViewFile(page, 'a/a1.txt')).toHaveCount(0);

        const folderA = getSideViewFolder(page, 'a');
        await expect(folderA).toBeVisible({ timeout: 10 * SECOND });
        await folderA.hover();
        await folderA.locator('.side-view-expand-folder').click();

        await expect(getSideViewFile(page, 'a/a1.txt')).toBeVisible({ timeout: 10 * SECOND });
        await expect(getSideViewFolder(page, 'a/c')).toBeVisible({ timeout: 10 * SECOND });
        await expect(getSideViewFile(page, 'a/c/c.txt')).toHaveCount(0);

        await folderA.locator('.side-view-collapse-folder').click();

        await expect(getSideViewFile(page, 'a/a1.txt')).toHaveCount(0, { timeout: 10 * SECOND });
        await expect(getSideViewFolder(page, 'a/c')).toHaveCount(0, { timeout: 10 * SECOND });
    });
});
