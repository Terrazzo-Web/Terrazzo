import { expect as baseExpect, test } from '@playwright/test';
import { execFile } from 'node:child_process';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';
import { BASE_URL, SECOND, replaceEditorText, setBasePath } from './text-editor-helpers.mjs';

// Debug WASM and debounced Git refreshes share CPU with other CI browser tests.
const expect = baseExpect.configure({ timeout: 10 * SECOND });
const exec = promisify(execFile);
const git = async (cwd, ...args) => (await exec('git', args, { cwd })).stdout;
const card = (page, file) => page.locator(`.folder-diff-file[data-file-path="${file}"]`);
const current = (file) => file.locator('.cm-content[contenteditable="true"]');
const viewedTitle = 'Mark as unviewed';
const unviewedTitle = 'Mark as viewed';
const original = Array.from({ length: 60 }, (_, i) => `line ${i}`).join('\n');

async function repository(committed = true) {
    const base = await mkdtemp(path.join(process.env.TEST_TMPDIR ?? tmpdir(), 'folder-diff-'));
    await git(base, 'init');
    await git(base, 'config', 'user.email', 'test@example.com');
    await git(base, 'config', 'user.name', 'Test User');
    await mkdir(path.join(base, 'nested'));
    await mkdir(path.join(base, 'clean-folder'));
    await mkdir(path.join(base, 'nested-other'));
    for (const file of ['one.txt', 'two.md', 'deleted.txt', 'clean.txt', 'nested/inside.txt', 'nested-other/outside.txt', 'clean-folder/clean.txt']) {
        await writeFile(path.join(base, file), original);
    }
    if (committed) {
        await git(base, 'add', '.');
        await git(base, 'commit', '-m', 'Initial files');
        for (const file of ['one.txt', 'two.md', 'nested/inside.txt', 'nested-other/outside.txt']) {
            await writeFile(path.join(base, file), original.replace('line 30', 'changed line'));
        }
        await rm(path.join(base, 'deleted.txt'));
    }
    await writeFile(path.join(base, 'new.txt'), 'new text');
    await writeFile(path.join(base, 'binary.bin'), Buffer.from([0, 1, 2, 255]));
    return base;
}

async function open(page, base) {
    await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
    await setBasePath(page, base, 'new.txt');
    await page.getByTitle('Show Git changes', { exact: true }).click();
    await expect(page.locator('.folder-diff')).toBeVisible();
}

test.describe('Git folder diffs', () => {
    test.setTimeout(60 * SECOND);
    test.beforeEach(async ({ page }) => {
        page.setDefaultTimeout(20 * SECOND);
    });

    test('hides the branch status outside Git repositories', async ({ page }) => {
        const base = await repository();
        // Bazel's TEST_TMPDIR can be inside the workspace's Git repository.
        const plain = await mkdtemp('/tmp/terrazzo-plain-folder-');
        try {
            expect(await git(plain, 'rev-parse', '--is-inside-work-tree').then(() => true, () => false)).toBe(false);
            await writeFile(path.join(plain, 'plain.txt'), 'plain');
            await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
            await setBasePath(page, base, 'new.txt');
            const status = page.locator('[role="status"]');
            await expect(status).toHaveText((await git(base, 'branch', '--show-current')).trim());
            await setBasePath(page, plain, 'plain.txt');
            await expect(status).toBeHidden();
            await expect(status).toHaveCSS('display', 'none');
            await setBasePath(page, base, 'new.txt');
            await expect(status).toBeVisible();
        } finally {
            await rm(base, { recursive: true, force: true });
            await rm(plain, { recursive: true, force: true });
        }
    });

    test('scopes recursive text diffs and toggles each file independently', async ({ page }, testInfo) => {
        const base = await repository();
        try {
            await open(page, base);
            await expect(page.locator('.folder-diff')).not.toContainText(base);
            await expect(page.locator('.folder-diff')).not.toContainText('5 files');
            await expect(page.locator('.folder-diff-file')).toHaveCount(6);
            for (const file of ['clean.txt', 'binary.bin']) await expect(card(page, file)).toHaveCount(0);
            const deleted = card(page, 'deleted.txt');
            await expect(deleted).toBeVisible();
            await expect(deleted.getByText('deleted.txt', { exact: true })).toHaveCSS('text-decoration-line', 'line-through');
            await expect(deleted.locator('.cm-editor')).toHaveCount(0);
            await expect(deleted.getByRole('button')).toHaveCount(0);
            const deletedSideView = page.locator('.side-view [data-file-path="deleted.txt"]');
            await expect(deletedSideView.getByText('deleted.txt', { exact: true })).toHaveCSS('text-decoration-line', 'line-through');
            await deletedSideView.getByText('deleted.txt', { exact: true }).click();
            await expect(page.locator('.folder-diff')).toBeVisible();
            await expect(page.locator('input.file-path-selector-field')).toHaveValue('');
            await expect(card(page, 'one.txt').locator('.cm-mergeView')).toBeVisible();
            await expect(card(page, 'two.md').locator('.cm-mergeView')).toBeVisible();
            await expect(page.locator('.folder-diff .milkdown-editor')).toHaveCount(0);
            await expect(card(page, 'new.txt').locator('.cm-mergeView')).toHaveCount(0);
            await expect(current(card(page, 'new.txt'))).toBeVisible();
            await expect(card(page, 'new.txt').getByTitle('Show unchanged regions')).toHaveCount(0);
            await card(page, 'one.txt').getByTitle('Show unchanged regions').click();
            await expect(card(page, 'one.txt').getByTitle('Hide unchanged regions')).toBeVisible();
            await expect(card(page, 'two.md').getByTitle('Show unchanged regions')).toBeVisible();
            await page.screenshot({ path: testInfo.outputPath('folder-diffs.png') });
            await page.locator('.side-view [data-folder-path="nested"] .side-view-folder-row > div').first().click();
            await expect(page.locator('.folder-diff-file')).toHaveCount(1);
            await expect(card(page, 'nested/inside.txt')).toBeVisible();
        } finally { await rm(base, { recursive: true, force: true }); }
    });

    test('saves independent editors and marks files viewed without changing Git', async ({ page }) => {
        const base = await repository();
        try {
            await open(page, base);
            // Expand collapsed regions before replacing the entire document:
            // Chromium's native select-all can corrupt CodeMirror's DOM reader
            // when the selection crosses collapsed merge widgets.
            await card(page, 'one.txt').getByTitle('Show unchanged regions').click();
            await card(page, 'two.md').getByTitle('Show unchanged regions').click();
            await replaceEditorText(page, current(card(page, 'one.txt')), 'latest first edit');
            await replaceEditorText(page, current(card(page, 'two.md')), 'latest second edit');
            await expect(card(page, 'one.txt').getByTitle('Hide unchanged regions')).toBeVisible();
            await card(page, 'one.txt').getByTitle(unviewedTitle).click();
            await expect(card(page, 'one.txt').getByTitle(viewedTitle)).toHaveText('');
            await expect(card(page, 'one.txt').getByTitle(viewedTitle).locator('img')).toBeVisible();
            await expect(card(page, 'one.txt').getByTitle(viewedTitle)).toBeVisible();
            await expect(card(page, 'one.txt').getByTitle('Hide unchanged regions')).toBeHidden();
            await expect(card(page, 'one.txt').locator('.cm-editor')).toHaveCount(0);
            await expect.poll(() => readFile(path.join(base, 'one.txt'), 'utf8')).toBe('latest first edit');
            expect(await git(base, 'show', ':one.txt')).toBe(original);
            await expect.poll(() => readFile(path.join(base, 'two.md'), 'utf8')).toBe('latest second edit');
            expect(await git(base, 'diff', '--name-only', '--', 'one.txt')).toBe('one.txt\n');
            expect(await git(base, 'show', ':two.md')).toBe(original);
            await card(page, 'one.txt').getByTitle('Expand file', { exact: true }).click();
            await expect(card(page, 'one.txt').getByTitle('Hide unchanged regions')).toBeHidden();
            await expect(current(card(page, 'one.txt'))).toContainText('latest first edit');
            await expect(card(page, 'one.txt').getByTitle(viewedTitle)).toBeVisible();
            await card(page, 'one.txt').getByTitle(viewedTitle).click();
            await expect(current(card(page, 'one.txt'))).toContainText('latest first edit');
            await expect(card(page, 'one.txt').getByTitle('Hide unchanged regions')).toBeVisible();
            await card(page, 'one.txt').getByTitle('Hide unchanged regions').click();
            await expect(card(page, 'one.txt').getByTitle('Show unchanged regions')).toBeVisible();
            await expect(card(page, 'one.txt').getByTitle(unviewedTitle)).toHaveText('');
            await expect.poll(() => card(page, 'one.txt').getByTitle(unviewedTitle).locator('img').evaluate(img => img.complete && img.naturalWidth > 0)).toBe(true);
            await expect(card(page, 'one.txt').getByTitle(unviewedTitle)).toBeVisible();
            expect(await git(base, 'diff', '--cached', '--name-only', '--', 'one.txt')).toBe('');
        } finally { await rm(base, { recursive: true, force: true }); }
    });

    test('does not derive Viewed state from Git staging', async ({ page }) => {
        const base = await repository();
        try {
            await git(base, 'add', 'one.txt', 'two.md');
            await writeFile(path.join(base, 'two.md'), 'unstaged addition');
            await open(page, base);
            await expect(card(page, 'one.txt').getByTitle(unviewedTitle)).toBeVisible();
            await expect(current(card(page, 'one.txt'))).toBeVisible();
            await expect(card(page, 'two.md').getByTitle(unviewedTitle)).toBeVisible();
            await expect(current(card(page, 'two.md'))).toContainText('unstaged addition');
        } finally { await rm(base, { recursive: true, force: true }); }
    });

    test('marks new files viewed without a first commit', async ({ page }) => {
        const base = await repository(false);
        try {
            await open(page, base);
            await card(page, 'new.txt').getByTitle(unviewedTitle).click();
            await expect(card(page, 'new.txt').getByTitle(viewedTitle)).toBeVisible();
            await expect(card(page, 'new.txt').locator('.cm-editor')).toHaveCount(0);
            expect(await git(base, 'ls-files', '--', 'new.txt')).toBe('');
            await card(page, 'new.txt').getByTitle(viewedTitle).click();
            await expect(current(card(page, 'new.txt'))).toContainText('new text');
            await expect(card(page, 'new.txt').locator('.cm-mergeView')).toHaveCount(0);
            expect(await git(base, 'ls-files', '--', 'new.txt')).toBe('');
            expect(await readFile(path.join(base, 'new.txt'), 'utf8')).toBe('new text');
        } finally { await rm(base, { recursive: true, force: true }); }
    });
    test('preserves editors during refresh and retains Viewed paths after file removal', async ({ page }) => {
        const base = await repository();
        try {
            await open(page, base);
            const first = card(page, 'one.txt');
            const editor = await current(first).elementHandle();
            await writeFile(path.join(base, 'another.txt'), 'another change');
            await page.locator('.side-view').hover();
            await expect(card(page, 'another.txt')).toBeVisible();
            expect(await editor.evaluate((element) => element.isConnected)).toBe(true);
            await first.getByTitle(unviewedTitle).click();
            await expect(first.getByTitle(viewedTitle)).toBeVisible();
            await rm(path.join(base, 'one.txt'));
            await page.locator('.folder-diff').hover();
            await expect(first.getByText('one.txt', { exact: true })).toHaveCSS('text-decoration-line', 'line-through');
            await expect(first.locator('.cm-editor')).toHaveCount(0);
            await expect(first.getByRole('button')).toHaveCount(0);
            await writeFile(path.join(base, 'one.txt'), 'restored change');
            await page.locator('.side-view').hover();
            await expect(first.getByTitle(viewedTitle)).toBeVisible();
            await expect(first.locator('.cm-editor')).toHaveCount(0);
        } finally { await rm(base, { recursive: true, force: true }); }
    });

    test('shows an empty state for a clean subfolder used as the base path', async ({ page }) => {
        const base = await repository();
        try {
            await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
            await setBasePath(page, path.join(base, 'clean-folder'), 'clean.txt');
            await page.getByTitle('Show Git changes', { exact: true }).click();
            await expect(page.locator('.folder-diff')).toContainText('No changes in this folder');
            await expect(page.locator('.folder-diff-file')).toHaveCount(0);
        } finally { await rm(base, { recursive: true, force: true }); }
    });

    test('mounts offscreen editors when scrolled into view', async ({ page }) => {
        const base = await repository();
        try {
            for (let i = 0; i < 30; i++) {
                await writeFile(path.join(base, `lazy-${String(i).padStart(2, '0')}.txt`), 'new file');
            }
            await open(page, base);
            const last = card(page, 'lazy-29.txt');
            await expect(last).toHaveCount(1);
            await expect(last.locator('.cm-editor')).toHaveCount(0);
            await last.scrollIntoViewIfNeeded();
            await expect(current(last)).toContainText('new file');
            // Hovering another editor must not steal focus and scroll a header
            // away between the pointer's mouse-down and mouse-up.
            await last.getByTitle(unviewedTitle).focus();
            await current(last).hover();
            await expect(last.getByTitle(unviewedTitle)).toBeFocused();
            await last.getByTitle(unviewedTitle).click();
            await expect(last.getByTitle(viewedTitle)).toBeVisible();
            await expect(last.locator('.cm-editor')).toHaveCount(0);
            await last.getByTitle('Expand file', { exact: true }).click();
            await expect(current(last)).toContainText('new file');
        } finally { await rm(base, { recursive: true, force: true }); }
    });

    test('uses the existing loader to exclude invalid UTF-8 files', async ({ page }) => {
        const base = await repository();
        try {
            await writeFile(path.join(base, 'content-nul.bin'), Buffer.from([65, 0, 66]));
            await writeFile(path.join(base, 'late-invalid.txt'), Buffer.concat([Buffer.alloc(9000, 65), Buffer.from([255])]));
            await open(page, base);
            await expect(card(page, 'content-nul.bin')).toHaveCount(1);
            await expect(page.locator('.folder-diff')).not.toContainText('Loading Git changes');
            await expect(card(page, 'late-invalid.txt')).toHaveCount(0);
        } finally { await rm(base, { recursive: true, force: true }); }
    });

    test('clears Viewed paths when the base folder changes', async ({ page }) => {
        const base = await repository();
        const other = await repository();
        try {
            await open(page, base);
            await card(page, 'one.txt').getByTitle(unviewedTitle).click();
            await expect(card(page, 'one.txt').getByTitle(viewedTitle)).toBeVisible();
            await setBasePath(page, other, 'new.txt');
            await page.getByTitle('Show Git changes', { exact: true }).click();
            await expect(card(page, 'one.txt').getByTitle(unviewedTitle)).toBeVisible();
            await setBasePath(page, base, 'new.txt');
            await page.getByTitle('Show Git changes', { exact: true }).click();
            await expect(card(page, 'one.txt').getByTitle(unviewedTitle)).toBeVisible();
        } finally {
            await rm(base, { recursive: true, force: true });
            await rm(other, { recursive: true, force: true });
        }
    });

    test('clears Viewed paths on browser reload', async ({ page }) => {
        const base = await repository();
        try {
            await open(page, base);
            await card(page, 'one.txt').getByTitle(unviewedTitle).click();
            await expect(card(page, 'one.txt').getByTitle(viewedTitle)).toBeVisible();
            await page.reload({ waitUntil: 'domcontentloaded' });
            await page.getByTitle('Show Git changes', { exact: true }).click();
            await expect(card(page, 'one.txt').getByTitle(unviewedTitle)).toBeVisible();
        } finally { await rm(base, { recursive: true, force: true }); }
    });
});
