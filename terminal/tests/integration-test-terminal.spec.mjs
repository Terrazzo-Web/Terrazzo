import { test, expect } from '@playwright/test';
import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { spawn } from 'node:child_process';
import path from 'node:path';
import vm from 'node:vm';

const SECOND = 1000;
const BASE_URL = (process.env.BASE_URL ?? 'http://127.0.0.1:3000')
    .split(';')
    .map((url) => url.trim())
    .filter(Boolean)[0];

async function expectStaticAssetLoads(request, path, contentTypePattern) {
    const response = await request.get(`${BASE_URL}${path}`);
    const failureDetails = `status=${response.status()} headers=${JSON.stringify(response.headers())}`;
    expect(response.ok(), `${path} should load successfully (${failureDetails})`).toBeTruthy();
    expect(response.headers()['content-type']).toMatch(contentTypePattern);
    expect(response.headers()['cache-control']).toBe(response.headers()['content-encoding'] === 'zstd' ? 'no-cache' : undefined);
}

function getAddTabButton(page) {
    return page.locator('div.add-tab-icon img[src$="/icons/plus-square.svg"]');
}

function getTabs(page) {
    return page.locator(
        'div.terminals div.titles > ul > li.title:has(img[class~="close-icon"])',
    );
}

function getActiveTerminal(page) {
    return page.locator(
        'div.terminals div.items > ul > li.selected .xterm',
    );
}

function getCloseIcons(tabs) {
    return tabs.locator('img.close-icon');
}

async function closeTab(tab) {
    await tab.locator('img.close-icon').click({ force: true, timeout: 5 * SECOND });
}

async function closeAllTabs(page) {
    for (let attempt = 0; attempt < 10 && await getTabs(page).count() > 0; attempt++) {
        await closeTab(getTabs(page).first()).catch(() => { });
        await page.waitForTimeout(100);
    }
}

async function runTerminalCommand(page, command, expected) {
    const activeTerminal = getActiveTerminal(page);
    await expect(activeTerminal).toHaveCount(1);
    await activeTerminal.click();
    await page.keyboard.type(command);
    await page.keyboard.press('Enter');
    await expect(activeTerminal).toContainText(expected, { timeout: 10 * SECOND });
    return activeTerminal;
}

async function selectTerminalText(page, text) {
    const row = page.locator('.xterm-rows > div')
        .filter({ hasText: text })
        .last();
    await expect(row).toBeVisible();
    const box = await row.boundingBox();
    if (!box) {
        throw new Error(`Could not find terminal text: ${text}`);
    }
    await page.mouse.move(box.x + 1, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width - 1, box.y + box.height / 2, { steps: 20 });
    await page.mouse.up();
}

test.describe('Terminal', () => {
    test.describe.configure({ retries: 5 });

    test.beforeEach(async ({ page }) => {
        page.setDefaultTimeout(5 * SECOND);
        page.setDefaultNavigationTimeout(5 * SECOND);
        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await getAddTabButton(page).waitFor({ timeout: 10 * SECOND });
        await closeAllTabs(page);
    });

    test.afterEach(async ({ page }) => {
        await closeAllTabs(page);
    });

    for (const activity of ['resize', 'select tab', 'enter tile']) {
        test(`recovers a failed terminal attachment on ${activity}`, async ({ page }) => {
            test.setTimeout(60 * SECOND);
            await getAddTabButton(page).click();
            await getAddTabButton(page).click();
            await runTerminalCommand(page, "recovery_token=original_shell; printf 'READY:%s\\n' \"$recovery_token\"", 'READY:original_shell');
            await page.mouse.move(900, 0);
            await page.route('**/api/fn/write*', route => route.abort('failed'), { times: 1 });
            await page.keyboard.type('x');
            await expect(getActiveTerminal(page)).toHaveCount(0, { timeout: 10 * SECOND });

            if (activity === 'resize') {
                await page.setViewportSize({ width: 1100, height: 800 });
            } else if (activity === 'select tab') {
                await getTabs(page).first().click();
                await getTabs(page).last().click();
            } else {
                await page.locator('div.terminals').hover({ position: { x: 10, y: 10 } });
            }
            await expect(getActiveTerminal(page)).toBeVisible({ timeout: 10 * SECOND });
            await runTerminalCommand(page, "printf 'RECOVERED:%s\\n' \"$recovery_token\"", 'RECOVERED:original_shell');
        });
    }

    test('shows login when a terminal failure reveals an expired session', async ({ page }) => {
        await getAddTabButton(page).click();
        await runTerminalCommand(page, "printf 'AUTH_READY\\n'", 'AUTH_READY');
        await page.route('**/api/login*', route => route.fulfill({ status: 401, body: 'Expired session' }));
        await page.route('**/api/fn/write*', route => route.fulfill({ status: 401, body: 'Expired session' }));
        await page.keyboard.type('x');
        await expect(page.locator('input[type="password"]')).toBeVisible({ timeout: 10 * SECOND });
    });

    test('loads /static/common.css with the expected mime type', async ({ request }) => {
        await expectStaticAssetLoads(request, '/static/common.css', /^text\/css\b/i);
    });

    test('returns 304 for a matching ETag and otherwise the complete asset', async ({ request }) => {
        for (const path of ['/', '/static/bootstrap.js', '/static/wasm/terrazzo_terminal_bg.wasm']) {
            const url = `${BASE_URL}${path}`;
            const response = await request.get(url, { headers: { 'Accept-Encoding': 'br' } });
            expect(response.status()).toBe(200);
            const etag = response.headers().etag;
            const conditional = await request.get(url, {
                headers: { 'Accept-Encoding': 'identity', 'If-None-Match': etag ?? '"unused"' },
            });
            if (etag) {
                expect(response.headers()['content-encoding']).toBe('zstd');
                expect(conditional.status()).toBe(304);
                expect(await conditional.body()).toHaveLength(0);
            } else {
                expect(conditional.status()).toBe(200);
                expect(await conditional.body()).toEqual(await response.body());
            }
            const changed = await request.get(url, {
                headers: { 'Accept-Encoding': 'identity', 'If-None-Match': '"old-server-content"' },
            });
            expect(changed.status()).toBe(200);
            expect(changed.headers()['content-encoding']).toBe(response.headers()['content-encoding']);
            expect(await changed.body()).toEqual(await response.body());
        }
    });

    test('loads terminal input overlay icons', async ({ request }) => {
        await expectStaticAssetLoads(request, '/static/icons/paragraph.svg', /^image\/svg\+xml\b/i);
        await expectStaticAssetLoads(request, '/static/icons/mic-fill.svg', /^image\/svg\+xml\b/i);
        await expectStaticAssetLoads(request, '/static/icons/mic-mute-fill.svg', /^image\/svg\+xml\b/i);
        await expectStaticAssetLoads(request, '/static/icons/send-fill.svg', /^image\/svg\+xml\b/i);
    });

    test('defers hidden terminal resizes until its ancestor is visible', async ({ page }) => {
        await getAddTabButton(page).click();
        await runTerminalCommand(page, 'echo resize-ready', 'resize-ready');
        // Let initialization and any outstanding resize debounce finish first.
        await page.waitForTimeout(500);
        await page.evaluate(() => {
            window.__resizeFits = 0;
            const fit = JsDeps.FitAddon.prototype.fit;
            JsDeps.FitAddon.prototype.fit = function () {
                window.__resizeFits++;
                return fit.call(this);
            };
            window.__resizeAncestor = document.querySelector('.terminals').closest('.app-tile');
            window.__resizeAncestor.style.display = 'none';
        });
        await expect(getActiveTerminal(page)).toBeHidden();
        for (let i = 0; i < 3; i++) {
            await page.evaluate(() => window.dispatchEvent(new Event('resize')));
        }
        await page.waitForTimeout(500);
        expect(await page.evaluate(() => window.__resizeFits)).toBe(0);

        await page.evaluate(() => { window.__resizeAncestor.style.display = ''; });
        await expect.poll(() => page.evaluate(() => window.__resizeFits)).toBe(1);

        // A later hide/show with no resize request must not fit again.
        await page.evaluate(() => { window.__resizeAncestor.style.display = 'none'; });
        await expect(getActiveTerminal(page)).toBeHidden();
        await page.evaluate(() => { window.__resizeAncestor.style.display = ''; });
        await expect(getActiveTerminal(page)).toBeVisible();
        await page.waitForTimeout(250);
        expect(await page.evaluate(() => window.__resizeFits)).toBe(1);
    });

    test('opens a new terminal tab and runs a command', async ({ page }) => {
        const addTabButton = getAddTabButton(page);
        await addTabButton.waitFor({ timeout: 10 * SECOND });
        await expect(addTabButton).toHaveCSS('height', '20px');
        await expect(addTabButton).toHaveCSS('filter', 'invert(1)');
        await addTabButton.click();

        const tabs = getTabs(page);
        const activeTerminal = getActiveTerminal(page);
        await expect(tabs).toHaveCount(1);
        await expect(activeTerminal).toHaveCount(1);

        await runTerminalCommand(page, 'echo $((191*7))', '1337');

        await closeTab(tabs);
        await expect(tabs).toHaveCount(0);
    });

    test('copies selected terminal text and pastes clipboard text', async ({ page, context }) => {
        await context.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: BASE_URL });

        const addTabButton = getAddTabButton(page);
        await addTabButton.waitFor({ timeout: 10 * SECOND });
        await addTabButton.click();

        const clipboardText = 'Clipboard Test Environment';
        const activeTerminal = await runTerminalCommand(
            page,
            String.raw`printf '\103\154\151\160\142\157\141\162\144\040\124\145\163\164\040\105\156\166\151\162\157\156\155\145\156\164\n'`,
            clipboardText,
        );
        await selectTerminalText(page, clipboardText);

        await page.keyboard.press('Control+C');
        await expect.poll(() => page.evaluate(() => navigator.clipboard.readText()))
            .toBe(clipboardText);

        await activeTerminal.click();
        await page.keyboard.type('echo ');
        await page.keyboard.press('Control+V');
        await expect(activeTerminal).toContainText(`echo ${clipboardText}`);
        await page.keyboard.press('Enter');
        await expect.poll(() => activeTerminal.evaluate((terminal) => (
            terminal.textContent.match(/Clipboard Test Environment/g) ?? []
        ).length)).toBeGreaterThanOrEqual(3);
    });

    test('sends typed input from the terminal overlay', async ({ page }) => {
        const addTabButton = getAddTabButton(page);
        await addTabButton.waitFor({ timeout: 10 * SECOND });
        await addTabButton.click();

        const activeTerminal = getActiveTerminal(page);
        await expect(activeTerminal).toHaveCount(1);

        const overlayButton = page.locator('li.selected .input-overlay-button');
        await expect(overlayButton).toBeVisible();
        await expect(overlayButton).toHaveCSS('filter', 'invert(1)');
        await expect(overlayButton).toHaveCSS('opacity', '0.3');
        await overlayButton.click();

        const textarea = page.locator('li.selected .input-overlay-textarea');
        const sendButton = page.locator('li.selected .input-overlay-send');
        await expect(textarea).toBeVisible();
        await expect(sendButton).toHaveCSS('filter', 'invert(1)');
        await expect(sendButton).toHaveCSS('opacity', '0.3');
        await textarea.fill('echo overlay-input-31415\n');
        await expect(sendButton).toHaveCSS('opacity', '1');
        await sendButton.click();

        await expect(activeTerminal).toContainText('overlay-input-31415');
        await expect(textarea).toHaveValue('');
        await expect(textarea).toBeHidden();
    });

    test('sends two mocked speech recognition inputs from the terminal overlay', async ({ page }) => {
        await page.evaluate(() => {
            window.__speechRecognitionTranscripts = [
                'echo speech-overlay-27182\n',
                'echo speech-overlay-31415\n',
            ];
            window.__speechRecognitionStops = 0;

            class MockSpeechRecognition {
                constructor() {
                    this.interimResults = false;
                    this.continuous = false;
                    this.lang = 'en-US';
                }

                start() {
                    const transcript = window.__speechRecognitionTranscripts.shift();
                    setTimeout(() => {
                        this.onresult?.({
                            results: [[{ transcript }]],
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
        const addTabButton = getAddTabButton(page);
        await addTabButton.click();

        const activeTerminal = getActiveTerminal(page);
        await expect(activeTerminal).toHaveCount(1);

        const overlayButton = page.locator('li.selected .input-overlay-button');
        const textarea = page.locator('li.selected .input-overlay-textarea');
        const sendButton = page.locator('li.selected .input-overlay-send');

        async function sendSpeechCommand(command, output, stops) {
            await expect(overlayButton).toBeVisible();
            await overlayButton.click();
            await expect(textarea).toBeVisible();
            await overlayButton.click();
            await expect(textarea).toHaveValue(command);
            await expect(sendButton).toHaveCSS('opacity', '1');
            await sendButton.click();

            await expect(activeTerminal).toContainText(output);
            await expect(textarea).toHaveValue('');
            await expect(textarea).toBeHidden();
            await expect.poll(() => page.evaluate(() => window.__speechRecognitionStops)).toBe(stops);
        }

        await sendSpeechCommand('echo speech-overlay-27182\n', 'speech-overlay-27182', 1);
        await sendSpeechCommand('echo speech-overlay-31415\n', 'speech-overlay-31415', 2);
    });

    test('two terminals', async ({ page }) => {
        const addTabButton = getAddTabButton(page);
        await addTabButton.waitFor({ timeout: 10 * SECOND });
        await addTabButton.click();
        await addTabButton.click();

        const tabs = getTabs(page);
        await expect(tabs).toHaveCount(2);

        const firstTab = tabs.nth(0);
        const secondTab = tabs.nth(1);
        const runCommand = async (command, expected) => {
            const activeTerminal = getActiveTerminal(page);
            await getActiveTerminal(page).click();
            await page.keyboard.type(command);
            await page.keyboard.press('Enter');
            await expect(getActiveTerminal(page)).toContainText(expected);
        };

        await firstTab.click();
        await expect(firstTab).toHaveClass(/selected/);
        await expect(page.locator('li.selected .xterm')).toHaveCount(1);

        const activeTerminal = getActiveTerminal(page);
        await runCommand('echo $((191*7))', '1337');

        await secondTab.click();
        await expect(secondTab).toHaveClass(/selected/);
        await expect(page.locator('li.selected .xterm')).toHaveCount(1);

        await runCommand('echo $((191*7*2))', '2674');
        await expect(activeTerminal).not.toContainText('1337');

        const closeIcons = getCloseIcons(tabs);
        await expect(closeIcons).toHaveCount(2);
        await closeTab(tabs.nth(0));
        await expect(tabs).toHaveCount(1);
        await closeTab(tabs.nth(0));
        await expect(tabs).toHaveCount(0);
    });
});

const source = await readFile(process.env.BAZEL
    ? `${process.env.TEST_SRCDIR}/${process.env.TEST_WORKSPACE}/terminal/src/terminal/javascript.js`
    : new URL('../src/terminal/javascript.js', import.meta.url), 'utf8');

test.describe('Terminal pending resize', () => {
    function fixture() {
        let observer;
        let fits = 0;
        let disconnected = false;
        const node = {
            visible: true,
            getClientRects() { return this.visible ? [{}] : []; },
        };
        const context = vm.createContext({
            clearTimeout,
            JsDeps: {
                Terminal: class {
                    loadAddon() { }
                    attachCustomKeyEventHandler() { }
                    open() { }
                    dispose() { }
                },
                SerializeAddon: class { },
                WebLinksAddon: class { dispose() { } },
                FitAddon: class {
                    proposeDimensions() { return this.dimensions; }
                    dimensions = { cols: 80, rows: 24 };
                    fit() { fits++; }
                    dispose() { }
                },
            },
            ResizeObserver: class {
                constructor(callback) { observer = callback; }
                observe(observed) { assert.equal(observed, node); }
                disconnect() { disconnected = true; }
            },
        });
        const TerminalJs = vm.runInContext(source.replace(/export\s*\{[^}]*\};?\s*$/, '') + '\nTerminalJs;', context);
        const terminal = new TerminalJs();
        terminal.open(node);
        return { terminal, node, notify: () => observer(), fits: () => fits, disconnected: () => disconnected };
    }

    test('fits visible content immediately and does not fit on clean activation', () => {
        const f = fixture();
        f.terminal.fit();
        assert.equal(f.fits(), 1);
        f.node.visible = false;
        f.notify();
        f.node.visible = true;
        f.notify();
        assert.equal(f.fits(), 1);
    });

    test('coalesces hidden resize requests and retries only once layout is restored', () => {
        const f = fixture();
        f.node.visible = false;
        f.terminal.fit();
        f.terminal.fit();
        f.terminal.fit();
        f.notify(); // Still hidden, e.g. through an ancestor tab.
        assert.equal(f.fits(), 0);
        f.node.visible = true;
        f.notify();
        assert.equal(f.fits(), 1);
        f.notify();
        assert.equal(f.fits(), 1);
    });

    test('keeps resize pending while dimensions are unavailable', () => {
        const f = fixture();
        f.terminal.fitAddon.dimensions = undefined;
        f.terminal.fit();
        assert.equal(f.fits(), 0);
        f.terminal.fitAddon.dimensions = { cols: 100, rows: 30 };
        f.notify();
        assert.equal(f.fits(), 1);
    });

    test('disconnects observation and ignores queued callbacks after disposal', () => {
        const f = fixture();
        f.node.visible = false;
        f.terminal.fit();
        f.terminal.dispose();
        assert.equal(f.disconnected(), true);
        f.node.visible = true;
        f.notify();
        assert.equal(f.fits(), 0);
    });
});

async function startServer(configFile, endpointFile, request) {
    await rm(endpointFile, { force: true });
    const child = spawn(process.env.TERRAZZO_SERVER_BIN, [
        '--config-file', configFile,
        '--set-current-endpoint', endpointFile,
    ], { env: process.env, stdio: ['ignore', 'pipe', 'pipe'] });
    let output = '';
    let startupError;
    child.stdout.on('data', (chunk) => { output = (output + chunk).slice(-30000); });
    child.stderr.on('data', (chunk) => { output = (output + chunk).slice(-30000); });
    child.on('error', (error) => { startupError = error; });
    const closed = new Promise((resolve) => child.once('close', resolve));
    const stop = async () => {
        if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
        await closed;
    };
    let url;
    try {
        await expect.poll(async () => {
            if (startupError) throw startupError;
            if (child.exitCode !== null || child.signalCode !== null) {
                throw new Error(`Server exited during startup:\n${output}`);
            }
            const endpoints = await readFile(endpointFile, 'utf8').catch(() => '');
            const endpoint = endpoints.split(';')[0].trim();
            if (!endpoint) return false;
            url = `http://${endpoint}`;
            return request.get(url, { timeout: SECOND }).then((response) => response.ok()).catch(() => false);
        }, { timeout: 30 * SECOND, message: 'isolated server should become ready' }).toBe(true);
    } catch (error) {
        await stop();
        throw new Error(`${error.message}\nServer output:\n${output}`);
    }
    return { url, stop };
}

test('restores a terminal after the server crashes and the browser reloads', async ({ browser, request }) => {
    test.setTimeout(120 * SECOND);
    expect(process.env.TERRAZZO_SERVER_BIN).toBeTruthy();
    const dir = await mkdtemp('/tmp/trz-restart-');
    const configFile = path.join(dir, 'config.toml');
    const endpointFile = path.join(dir, 'endpoint');
    let server;
    const context = await browser.newContext();
    const page = await context.newPage();
    page.setDefaultTimeout(30000);
    try {
        await writeFile(configFile, `[server]\nhost = "localhost"\nports = [0]\npidfile = ${JSON.stringify(path.join(dir, 'pid'))}\n[server.tls]\nprivate_root_ca = ${JSON.stringify(path.join(dir, 'root-ca'))}\n`);
        server = await startServer(configFile, endpointFile, request);
        await page.goto(server.url);
        await getAddTabButton(page).click();
        await runTerminalCommand(page, `restart_token=survived; echo "Restarting terminal"`, 'Restarting terminal');
        await expect.poll(async () => JSON.parse(await readFile(path.join(dir, 'terminals/state.json'), 'utf8')).length).toBe(1);
        await server.stop();
        server = await startServer(configFile, endpointFile, request);
        // The isolated server uses a dynamically allocated port after restart.
        await page.goto(server.url);
        await page.reload();
        await expect(getTabs(page)).toHaveCount(1, { timeout: 30000 });
        await expect(getActiveTerminal(page)).toContainText('Restarting terminal', { timeout: 30000 });
        await runTerminalCommand(page, 'echo "RESTORED:$restart_token"', 'RESTORED:survived');
        await closeAllTabs(page);
    } finally {
        await context.close();
        await server?.stop();
        await rm(dir, { recursive: true, force: true });
    }
});
