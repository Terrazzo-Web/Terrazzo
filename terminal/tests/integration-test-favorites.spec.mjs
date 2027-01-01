import { test, expect } from '@playwright/test';
import { resetTileLayout } from './tile-helpers.mjs';

const BASE_URL = (process.env.BASE_URL ?? 'http://127.0.0.1:3000').split(';')[0];

async function control(tile, title) {
    await tile.locator('.app-menu-trigger').first().hover();
    await tile.getByTitle(title, { exact: true }).click();
}

async function choose(tile, app) {
    await tile.locator('.app-menu-trigger').first().hover();
    await tile.locator('li').filter({ hasText: new RegExp(`^${app}$`) }).click();
}

test('favorites move the original live nodes and restore them when the host closes', async ({ page }) => {
    test.setTimeout(90000);
    page.setDefaultTimeout(10000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(BASE_URL);
    const password = page.locator('input[type="password"]');
    if (await password.isVisible().catch(() => false)) {
        await password.fill('123');
        await password.dispatchEvent('change');
    }
    await resetTileLayout(page);
    const tiles = page.locator('.app-tile');
    await expect(tiles).toHaveCount(1);
    await choose(tiles.nth(0), 'Converter');
    await control(tiles.nth(0), 'Split into side-by-side tiles');
    await expect(tiles).toHaveCount(2);
    await control(tiles.nth(1), 'Split into side-by-side tiles');
    await expect(tiles).toHaveCount(3);

    const inputs = page.locator('textarea.converter-input');
    await expect(inputs).toHaveCount(3);
    await inputs.nth(0).fill('favorite alpha');
    await inputs.nth(1).fill('favorite beta');
    await inputs.evaluateAll(nodes => {
        window.favoriteA = nodes[0];
        window.favoriteB = nodes[1];
    });
    await control(tiles.nth(0), 'Add to Favorites');
    await expect(tiles.nth(0).getByTitle('Remove from Favorites')).toHaveCount(1);
    await control(tiles.nth(1), 'Add to Favorites');
    await choose(tiles.nth(2), 'Favorites');

    const center = page.locator('.favorite-center');
    const entries = page.locator('.favorite-entry');
    await expect(entries).toHaveCount(2);
    await expect(center.locator('textarea')).toHaveValue('favorite alpha');
    await expect.poll(() => page.evaluate(() => (
        document.querySelector('.favorite-center textarea') === window.favoriteA &&
        document.querySelector('.favorite-preview textarea') === window.favoriteB
    ))).toBe(true);
    await expect(page.locator('.favorite-preview [inert]')).toHaveCount(1);
    expect(await page.locator('.favorite-preview [inert]').evaluate(node => node.inert)).toBe(true);
    await expect(entries.nth(0)).toContainText('Open in center');
    const scale = await page.locator('.favorite-preview [inert]').evaluate(node =>
        new DOMMatrixReadOnly(getComputedStyle(node).transform).a);
    expect(scale).toBeGreaterThan(0);
    expect(scale).toBeLessThan(1);

    for (let i = 0; i < 4; i++) {
        const index = i % 2 ? 0 : 1;
        await entries.nth(index).getByRole('button', { name: /^Open favorite / }).click();
        await expect(center.locator('textarea')).toHaveValue(index ? 'favorite beta' : 'favorite alpha');
        await expect.poll(() => page.evaluate(index => (
            document.querySelector('.favorite-center textarea') === (index ? window.favoriteB : window.favoriteA)
        ), index)).toBe(true);
    }
    await center.locator('textarea').fill('alpha updated in center');
    await entries.nth(1).getByRole('button', { name: /^Open favorite / }).click();
    await expect(page.locator('.favorite-preview textarea')).toHaveValue('alpha updated in center');

    // Unfavoriting the selected tile restores its original node immediately.
    await control(center, 'Remove from Favorites');
    await expect(entries).toHaveCount(1);
    await expect(tiles.nth(1).locator('textarea')).toHaveValue('favorite beta');
    expect(await tiles.nth(1).locator('textarea').evaluate(node => node === window.favoriteB)).toBe(true);
    await control(tiles.nth(1), 'Add to Favorites');
    await expect(entries).toHaveCount(2);

    // A second host explicitly takes ownership, without creating app instances.
    const header = tiles.nth(2).locator('.favorites-app > div').first();
    await control(header, 'Split into side-by-side tiles');
    await expect(tiles).toHaveCount(4);
    await tiles.nth(3).getByRole('button', { name: 'View here', exact: true }).click();
    await expect(tiles.nth(3).locator('.favorite-center textarea')).toHaveValue('alpha updated in center');
    expect(await tiles.nth(3).locator('.favorite-center textarea').evaluate(node => node === window.favoriteA)).toBe(true);
    await tiles.nth(2).getByRole('button', { name: 'View here', exact: true }).click();
    await control(tiles.nth(3).locator('.favorites-app > div').first(), 'Close this tile');
    await expect(tiles).toHaveCount(3);

    // Cached, hidden Favorites tabs must release their borrowed nodes.
    await control(header, 'Add a new tab to this tile');
    const tabs = page.locator('.tile-tab-title');
    await expect(tabs).toHaveCount(2);
    await tabs.nth(1).click();
    await expect(tiles.nth(0).locator('textarea')).toHaveValue('alpha updated in center');
    expect(await tiles.nth(0).locator('textarea').evaluate(node => node === window.favoriteA)).toBe(true);
    await tabs.nth(0).click();
    await expect(center.locator('textarea')).toHaveValue('alpha updated in center');
    // Remove the temporary empty tab, leaving the original three tiles.
    await tabs.nth(1).hover();
    await tabs.nth(1).locator('.close-icon').click();
    await expect(tiles).toHaveCount(3);

    // Closing a Favorites host must restore the exact nodes and their drafts.
    await tiles.nth(2).locator('.favorites-app > div').first().locator('.app-menu-trigger').hover();
    await tiles.nth(2).locator('.favorites-app > div').first().getByTitle('Close this tile', { exact: true }).click();
    await expect(tiles).toHaveCount(2);
    await expect(page.locator('.favorites-app')).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => (
        document.querySelectorAll('textarea.converter-input')[0] === window.favoriteA &&
        document.querySelectorAll('textarea.converter-input')[1] === window.favoriteB
    ))).toBe(true);
    await expect(tiles.nth(0).locator('textarea')).toHaveValue('alpha updated in center');
    await page.reload();
    await expect(tiles).toHaveCount(2);
    await tiles.nth(0).locator('.app-menu-trigger').hover();
    await expect(tiles.nth(0).getByTitle('Remove from Favorites')).toBeVisible();
    await control(tiles.nth(0), 'Remove from Favorites');
    await tiles.nth(0).locator('.app-menu-trigger').hover();
    await expect(tiles.nth(0).getByTitle('Add to Favorites')).toBeVisible();
    expect(errors).toEqual([]);
});
