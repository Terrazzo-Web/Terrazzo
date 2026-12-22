import { test, expect } from '@playwright/test';

const SECOND = 1000;
const BASE_URL = (process.env.BASE_URL ?? 'http://127.0.0.1:3000')
    .split(';')
    .map((url) => url.trim())
    .filter(Boolean)[0];

test.describe('Tile tabs', () => {
    test.beforeEach(async ({ page }) => {
        page.setDefaultTimeout(5 * SECOND);
        page.setDefaultNavigationTimeout(5 * SECOND);
        await page.goto(BASE_URL, { waitUntil: 'domcontentloaded' });
        await page.locator('.app-tile').first().waitFor({ timeout: 10 * SECOND });
        // The server keeps the layout across Playwright's browser contexts.
        const tiles = page.locator('.app-tile');
        while (await tiles.count() > 1 || await page.locator('.tabbed-tile').count() > 0) {
            const tile = page.locator('.app-tile:visible').last();
            const element = await tile.elementHandle();
            await tile.locator('.app-menu-trigger').hover();
            await tile.locator('li .tile-close').click();
            await expect.poll(() => element.evaluate((tile) => tile.isConnected)).toBe(false);
            await element.dispose();
        }
        await expect(page.locator('.tabbed-tile')).toHaveCount(0);
    });

    test('moves sticky content into a half-scale preview and returns it after hover', async ({ page }) => {
        const pageErrors = [];
        page.on('pageerror', (error) => pageErrors.push(error.message));
        await page.locator('.app-tile').first().locator('.app-menu-trigger').hover();
        await page.locator('.app-tile').first().locator('li .split-tabbed').click();
        const titles = page.locator('.tile-tab-title');
        await expect(titles).toHaveCount(2);
        const selected = page.locator('.tile-tab-title.selected');
        const selectedText = await selected.textContent();
        const inactive = page.locator('.tile-tab-title:not(.selected)');
        const preview = page.locator('.tile-tab-preview:popover-open');
        const home = await page.locator('.tile-tab-item:not(.selected)').elementHandle();

        await inactive.hover();
        await expect(preview).toBeVisible();
        await expect(selected).toHaveText(selectedText);
        const dimensions = await preview.evaluate((item) => ({
            width: item.getBoundingClientRect().width,
            height: item.getBoundingClientRect().height,
            layoutWidth: parseFloat(getComputedStyle(item).width),
            layoutHeight: parseFloat(getComputedStyle(item).height),
            inert: item.inert,
        }));
        expect(dimensions.width).toBeCloseTo(dimensions.layoutWidth / 2, 1);
        expect(dimensions.height).toBeCloseTo(dimensions.layoutHeight / 2, 1);
        expect(dimensions.inert).toBe(true);
        const content = await preview.locator('[class*="app-content"] > *').elementHandle();
        expect(await home.evaluate((node) => node.querySelector('.app-tile') === null)).toBe(true);
        expect(await preview.evaluate((node) => node.closest('.tile-tab-item') === null)).toBe(true);

        await selected.hover();
        await expect(preview).toHaveCount(0);
        await expect(selected).toHaveText(selectedText);
        expect(await content.evaluate((node, home) => home.contains(node), home)).toBe(true);
        await inactive.hover();
        await expect(preview).toBeVisible();
        expect(await content.evaluate((node) => node === document.querySelector('.tile-tab-preview:popover-open [class*="app-content"] > *'))).toBe(true);
        // Each dismissal must restore ownership and release its window listeners.
        for (const eventType of ['resize', 'scroll', 'dragstart', 'keydown']) {
            await page.evaluate((type) => window.dispatchEvent(
                type === 'keydown' ? new KeyboardEvent(type, { key: 'Escape' }) : new Event(type),
            ), eventType);
            await expect(preview).toHaveCount(0);
            expect(await content.evaluate((node, home) => home.contains(node), home)).toBe(true);
            await page.evaluate((type) => window.dispatchEvent(
                type === 'keydown' ? new KeyboardEvent(type, { key: 'Escape' }) : new Event(type),
            ), eventType);
            // Dismissal leaves the pointer in place; leave and reenter to hover again.
            await selected.hover();
            await inactive.hover();
            await expect(preview).toBeVisible();
        }
        await inactive.click();
        await expect(preview).toHaveCount(0);
        expect(await content.evaluate((node) => node.isConnected && node.closest('.tile-tab-item').classList.contains('selected'))).toBe(true);
        await content.dispose();
        await home.dispose();
        expect(pageErrors).toEqual([]);
    });

    test('preserves nested tab groups when tabifying an existing tab', async ({ page }) => {
        const tile = page.locator('.app-tile').first();
        await tile.locator('.app-menu-trigger').hover();
        await tile.locator('li .split-tabbed').click();
        await expect(page.locator('.tabbed-tile')).toHaveCount(1);

        const parentTitles = page.locator('.tile-tab-titles').first()
            .locator(':scope > ul > .tile-tab-title');
        await expect(parentTitles).toHaveCount(2);
        const siblingTitle = await parentTitles.nth(1).textContent();

        await tile.locator('.app-menu-trigger').hover();
        await tile.locator('li .split-tabbed').click();

        await expect(page.locator('.tabbed-tile')).toHaveCount(2);
        await expect(parentTitles).toHaveCount(2);
        const nestedGroup = page.locator('.tabbed-tile .tabbed-tile');
        await expect(nestedGroup).toHaveCount(1);
        const nestedTitles = nestedGroup.locator('.tile-tab-title');
        await expect(nestedTitles).toHaveCount(2);
        await nestedTitles.nth(1).click();
        await expect(nestedGroup.locator('.app-tile').nth(0)).toBeHidden();
        await expect(nestedGroup.locator('.app-tile').nth(1)).toBeVisible();

        await parentTitles.nth(1).click();
        await expect(parentTitles.nth(1)).toHaveText(siblingTitle);
        await expect(nestedGroup).toBeHidden();
        await parentTitles.nth(0).click();
        await expect(nestedGroup).toBeVisible();
        await expect(nestedTitles).toHaveCount(2);
    });

    for (const direction of ['horizontal', 'vertical']) {
        test(`browser title follows the active pane in a ${direction} split`, async ({ page }) => {
            const tiles = page.locator('.app-tile');
            await tiles.first().locator('.app-menu-trigger').hover();
            await tiles.first().locator(`li .split-${direction}`).click();
            await expect(tiles).toHaveCount(2);

            // Give each split pane a separate tab path.
            for (const index of [1, 0]) {
                await tiles.nth(index).locator('.app-menu-trigger').hover();
                await tiles.nth(index).locator('li .split-tabbed').click();
            }
            const groups = page.locator('.tabbed-tile');
            await expect(groups).toHaveCount(2);
            const panes = [];
            const titles = [];
            for (const group of await groups.all()) {
                const tab = group.locator('.tile-tab-title').first();
                titles.push((await tab.textContent()).trim());
                await tab.click();
                panes.push(group.locator('.app-tile:visible').first());
            }
            for (const index of [0, 1, 0]) {
                await panes[index].click({ position: { x: 5, y: 5 } });
                await expect(page).toHaveTitle(`${titles[index]} | Terrazzo`);
            }
            // Focus moving into another pane must also update the title without a click.
            await panes[1].evaluate((pane) => {
                pane.tabIndex = -1;
                pane.focus();
            });
            await expect(page).toHaveTitle(`${titles[1]} | Terrazzo`);
        });
    }

});
