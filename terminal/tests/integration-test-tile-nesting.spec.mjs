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
