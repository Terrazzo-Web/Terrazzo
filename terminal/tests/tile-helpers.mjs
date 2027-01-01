import { expect } from '@playwright/test';

// The server persists layout across browser contexts and spec files. Return to
// one tile before a test so grouped specs remain independently runnable.
export async function resetTileLayout(page) {
    const tiles = page.locator('.app-tile');
    await tiles.first().waitFor({ timeout: 10_000 });
    while (await tiles.count() > 1 || await page.locator('.tabbed-tile').count() > 0) {
        const tile = page.locator('.app-tile:visible').last();
        const element = await tile.elementHandle();
        await tile.locator('.app-menu-trigger').hover();
        await tile.locator('li .tile-close').click();
        await expect.poll(() => element.evaluate(node => node.isConnected)).toBe(false);
        await element.dispose();
    }
    await expect(page.locator('.tabbed-tile')).toHaveCount(0);
}
