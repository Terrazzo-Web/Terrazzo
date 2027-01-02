import { test, expect } from '@playwright/test';

const BASE_URL = (process.env.BASE_URL ?? 'http://127.0.0.1:3000').split(';')[0];

test('figure style presets, custom values, and commit timing', async ({ page }) => {
    page.setDefaultTimeout(10_000);
    await page.goto(BASE_URL, { waitUntil: 'networkidle' });
    await page.locator('.app-menu-trigger').first().hover();
    await page.getByText('Geometry', { exact: true }).click();
    const canvas = page.getByRole('application', { name: 'Geometry canvas' });
    const points = canvas.locator('[data-point-kind="native"]');
    await points.nth(0).click();
    await points.nth(1).click({ modifiers: ['Shift'] });

    const actions = page.getByRole('complementary', { name: 'Geometry actions' });
    const circleButton = actions.getByRole('button', { name: /^Circle:/ });
    await circleButton.click();
    const editor = page.getByRole('dialog', { name: 'Figure name and style' });
    await expect(editor).toBeVisible();
    await expect(editor.getByRole('textbox', { name: 'Figure name', exact: true })).toBeFocused();
    await expect(editor.locator('svg')).toHaveCount(6);
    for (const label of ['Line color', 'Fill color', 'Thickness', 'Line pattern', 'Opacity']) {
        const input = editor.getByRole('textbox', { name: label, exact: true });
        const presets = editor.getByRole('combobox', { name: `${label} presets`, exact: true });
        expect(await presets.locator('option').count()).toBeGreaterThan(3);
        await expect(input.locator('xpath=../..').locator('svg')).toHaveCount(1);
    }

    const shape = canvas.locator('[data-figure-shape-id]').filter({ has: page.locator('circle') });
    await expect(shape).toHaveCount(1);
    await page.clock.install({ time: new Date('2026-01-01T00:00:00Z') });
    await page.clock.pauseAt(new Date('2026-01-01T00:00:01Z'));
    const color = editor.getByRole('textbox', { name: 'Line color', exact: true });
    await color.fill('oklch(0.55 0.2 260)');
    await page.clock.runFor(99);
    await expect(shape).toHaveAttribute('stroke', '#2563eb');
    await page.clock.runFor(1);
    await expect(shape).toHaveAttribute('stroke', 'oklch(0.55 0.2 260)');
    await expect(color).toBeFocused();
    const colors = editor.getByRole('combobox', { name: 'Line color presets', exact: true });
    // Custom input never filters or removes any preset.
    await expect(colors.locator('option', { hasText: /^red$/ })).toHaveCount(1);
    await expect(colors.locator('option', { hasText: /^white$/ })).toHaveCount(1);
    await colors.selectOption('red');
    await expect(color).toHaveValue('red');
    await expect(shape).toHaveAttribute('stroke', 'red');
    await color.fill('oklch(0.55 0.2 260)');
    await color.press('Enter');

    const fill = editor.getByRole('textbox', { name: 'Fill color', exact: true });
    await fill.fill('rgb(20 30 40 / 25%)');
    const thickness = editor.getByRole('textbox', { name: 'Thickness', exact: true });
    await thickness.click();
    await expect(shape).toHaveAttribute('fill', 'rgb(20 30 40 / 25%)');
    await thickness.fill('4');
    await thickness.press('Enter');
    const pattern = editor.getByRole('textbox', { name: 'Line pattern', exact: true });
    await pattern.fill('dashed');
    await pattern.press('Enter');
    await expect(shape).toHaveAttribute('stroke-dasharray', '8 4');
    await pattern.fill('12, 3, 2, 3');
    await pattern.press('Enter');
    await expect(shape).toHaveAttribute('stroke-dasharray', '12, 3, 2, 3');
    await editor.getByRole('textbox', { name: 'Opacity', exact: true }).fill('75%');
    await actions.getByRole('button', { name: /^Segment:/ }).click();
    await expect(shape).toHaveAttribute('opacity', '75%');
    await expect(editor.getByRole('textbox', { name: 'Line color', exact: true })).toHaveValue('#2563eb');
    await circleButton.hover();
    await expect(shape).toHaveAttribute('stroke-width', 'calc(4px + 2px)');
    await page.mouse.move(10, 10);
    await expect(shape).toHaveAttribute('stroke-width', '4');

    await circleButton.click();
    await expect(editor.getByRole('textbox', { name: 'Line color', exact: true })).toHaveValue('oklch(0.55 0.2 260)');
    await editor.getByRole('textbox', { name: 'Figure name', exact: true }).fill('Orbit');
    await editor.getByRole('textbox', { name: 'Figure name', exact: true }).press('Enter');
    await expect(actions.getByRole('button', { name: 'Orbit', exact: true })).toBeVisible();
    await expect(canvas.locator('[data-figure-label-id]')).toHaveText('Orbit');
});

test('figures match subsets of the selected points', async ({ page }) => {
    await page.goto(BASE_URL, { waitUntil: 'networkidle' });
    await page.locator('.app-menu-trigger').first().hover();
    await page.getByText('Geometry', { exact: true }).click();
    const canvas = page.getByRole('application', { name: 'Geometry canvas' });
    const points = canvas.locator('[data-point-kind="native"]');
    const actions = page.getByRole('complementary', { name: 'Geometry actions' });
    const circles = actions.getByRole('button', { name: /^Circle:/ });
    const segments = actions.getByRole('button', { name: /^Segment:/ });
    const lines = actions.getByRole('button', { name: /^Line:/ });
    const create = actions.getByRole('button', { name: /^Create / });

    await points.nth(0).click();
    await expect(circles).toHaveCount(0);
    await points.nth(1).click({ modifiers: ['Shift'] });
    await expect(circles).toHaveCount(1);
    await expect(segments).toHaveCount(1);
    await expect(lines).toHaveCount(0);
    await expect(create).toHaveCount(4);

    await points.nth(2).click({ modifiers: ['Shift'] });
    await expect(actions.locator('[data-selected-point-id]')).toHaveCount(3);
    await expect(circles).toHaveCount(1);
    await expect(segments).toHaveCount(2);
    await expect(lines).toHaveCount(1);
    await expect(create).toHaveCount(0);

    // Removing a defining point hides its figures, even with two points left.
    await points.nth(1).click({ modifiers: ['Shift'] });
    await expect(circles).toHaveCount(0);
    await expect(segments).toHaveCount(0);
    await expect(lines).toHaveCount(0);
    await expect(create).toHaveCount(4);
});

test('figures have a 3px invisible hit surround and points still take priority', async ({ page }) => {
    await page.goto(BASE_URL, { waitUntil: 'networkidle' });
    await page.locator('.app-menu-trigger').first().hover();
    await page.getByText('Geometry', { exact: true }).click();
    const canvas = page.getByRole('application', { name: 'Geometry canvas' });
    const actions = page.getByRole('complementary', { name: 'Geometry actions' });
    const nativePoints = await canvas.locator('[data-point-kind="native"]').evaluateAll(nodes =>
        nodes.map(node => ({ id: node.dataset.pointId, x: +node.getAttribute('cx'), y: +node.getAttribute('cy') })));
    const [a, b, c] = nativePoints;
    const bounds = await canvas.boundingBox();
    const selected = actions.locator('[data-selected-point-id]');
    const shapes = canvas.locator('[data-figure-shape-id]');
    const ab = Math.hypot(b.x - a.x, b.y - a.y);
    const bc = Math.hypot(c.x - b.x, c.y - b.y);
    const cases = [
        { shape: shapes.nth(0), x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, nx: -(b.y - a.y) / ab, ny: (b.x - a.x) / ab, ids: [a.id, b.id] },
        { shape: shapes.nth(2), x: c.x + 100 * (c.x - b.x) / bc, y: c.y + 100 * (c.y - b.y) / bc, nx: -(c.y - b.y) / bc, ny: (c.x - b.x) / bc, ids: [b.id, c.id] },
        { shape: shapes.nth(3), x: a.x, y: a.y + ab, nx: 0, ny: 1, ids: [a.id, b.id] },
    ];
    for (const { shape, x, y, nx, ny, ids } of cases) {
        const hit = shape.locator('[data-figure-hit-id]');
        await expect(hit).toHaveAttribute('stroke', 'transparent');
        await expect(hit).toHaveAttribute('stroke-width', 'calc(1px + 6px)');
        await expect(hit).toHaveAttribute('stroke-dasharray', 'none');
        // The visible 1px stroke ends at 0.5px; its surround ends at 3.5px.
        await page.mouse.move(bounds.x + x + nx * 3.6, bounds.y + y + ny * 3.6);
        await expect(shape).toHaveAttribute('stroke-width', '1');
        await page.mouse.move(bounds.x + x + nx * 3.4, bounds.y + y + ny * 3.4);
        await expect(shape).toHaveAttribute('stroke-width', 'calc(1px + 2px)');
        await page.mouse.click(bounds.x + x + nx * 3.4, bounds.y + y + ny * 3.4);
        await expect(selected).toHaveCount(2);
        expect(await selected.evaluateAll(nodes => nodes.map(node => node.dataset.selectedPointId).sort())).toEqual([...ids].sort());
        await page.mouse.move(bounds.x + x + nx * 3.6, bounds.y + y + ny * 3.6);
        await expect(shape).toHaveAttribute('stroke-width', '1');
    }
    await page.mouse.click(bounds.x + a.x + 3, bounds.y + a.y);
    await expect(selected).toHaveCount(1);
    await expect(selected).toHaveAttribute('data-selected-point-id', a.id);
});

test('named styles share values and can be edited with no points selected', async ({ page }) => {
    test.setTimeout(60_000);
    await page.goto(BASE_URL, { waitUntil: 'networkidle' });
    await page.locator('.app-menu-trigger').first().hover();
    await page.getByText('Geometry', { exact: true }).click();
    const canvas = page.getByRole('application', { name: 'Geometry canvas' });
    const points = canvas.locator('[data-point-kind="native"]');
    const actions = page.getByRole('complementary', { name: 'Geometry actions' });
    await expect(actions.getByRole('heading', { name: 'Styles', exact: true })).toBeVisible();
    await points.nth(0).click();
    await points.nth(1).click({ modifiers: ['Shift'] });
    await actions.getByRole('button', { name: /^Circle:/ }).click();
    const editor = page.getByRole('dialog', { name: 'Figure name and style' });
    const values = { 'Line color': 'red', 'Fill color': 'rgb(20 30 40 / 25%)', Thickness: '4', 'Line pattern': 'dashed', Opacity: '0.5' };
    for (const [label, value] of Object.entries(values)) {
        const input = editor.getByRole('textbox', { name: label, exact: true });
        await input.fill(value);
        await input.press('Enter');
    }
    await expect(editor.getByRole('textbox').nth(0)).toHaveAttribute('aria-label', 'Figure name');
    await expect(editor.getByRole('textbox').nth(1)).toHaveAttribute('aria-label', 'Style name');
    await editor.getByRole('textbox', { name: 'Style name', exact: true }).fill('Shared');
    await page.clock.install({ time: new Date('2026-01-01T00:00:00Z') });
    await page.clock.pauseAt(new Date('2026-01-01T00:00:01Z'));
    await page.clock.runFor(200);
    await expect(editor.getByRole('combobox', { name: 'Style name presets' }).locator('option', { hasText: /^Shared$/ })).toHaveCount(0);
    await editor.getByRole('textbox', { name: 'Style name', exact: true }).press('Enter');
    await expect(editor.getByRole('combobox', { name: 'Style name presets' }).locator('option', { hasText: /^Shared$/ })).toHaveCount(1);
    await expect(editor).toBeVisible();

    await actions.getByRole('button', { name: /^Segment:/ }).click();
    await expect(editor.getByRole('textbox', { name: 'Thickness', exact: true })).toHaveValue('1');
    await editor.getByRole('combobox', { name: 'Style name presets' }).selectOption('Shared');
    for (const [label, value] of Object.entries(values)) {
        await expect(editor.getByRole('textbox', { name: label, exact: true })).toHaveValue(value);
    }
    const thickness = editor.getByRole('textbox', { name: 'Thickness', exact: true });
    await thickness.fill('6');
    await thickness.press('Enter');
    const shapes = canvas.locator('[data-figure-shape-id]');
    await expect(shapes.nth(3)).toHaveAttribute('stroke-width', '6');
    await thickness.press('Escape');
    await actions.getByRole('button', { name: /^Deselect / }).first().click();
    await actions.getByRole('button', { name: /^Deselect / }).first().click();

    const group = actions.getByRole('region', { name: 'Style Shared', exact: true });
    await expect(group.getByRole('list', { name: 'Figures using Shared' }).getByRole('listitem')).toHaveCount(2);
    await group.getByRole('button', { name: 'Shared', exact: true }).click();
    const saved = page.getByRole('dialog', { name: 'Named figure style', exact: true });
    await saved.getByRole('textbox', { name: 'Line color', exact: true }).fill('blue');
    await saved.getByRole('textbox', { name: 'Line color', exact: true }).press('Enter');
    await expect(shapes.nth(0)).toHaveAttribute('stroke', 'blue');
    await expect(shapes.nth(3)).toHaveAttribute('stroke', 'blue');
    await saved.getByRole('textbox', { name: 'Style name', exact: true }).fill('Renamed');
    await saved.getByRole('textbox', { name: 'Style name', exact: true }).press('Enter');
    const renamed = actions.getByRole('region', { name: 'Style Renamed', exact: true });
    await expect(renamed.getByRole('list', { name: 'Figures using Renamed' }).getByRole('listitem')).toHaveCount(2);
    await renamed.getByRole('button', { name: /^Circle:/ }).click();
    await editor.getByRole('textbox', { name: 'Style name', exact: true }).fill('Other');
    await editor.getByRole('textbox', { name: 'Style name', exact: true }).press('Enter');
    await expect(renamed.getByRole('listitem')).toHaveCount(1);
    const other = actions.getByRole('region', { name: 'Style Other', exact: true });
    await expect(other.getByRole('listitem')).toHaveCount(1);
    await other.getByRole('button', { name: /^Circle:/ }).click();
    await editor.getByRole('textbox', { name: 'Style name', exact: true }).fill('');
    await editor.getByRole('textbox', { name: 'Style name', exact: true }).press('Enter');
    await expect(other.getByRole('listitem')).toHaveCount(0);
    await renamed.getByRole('button', { name: 'Renamed', exact: true }).click();
    await saved.getByRole('textbox', { name: 'Line color', exact: true }).fill('green');
    await saved.getByRole('textbox', { name: 'Line color', exact: true }).press('Enter');
    await expect(shapes.nth(0)).toHaveAttribute('stroke', 'green');
    await expect(shapes.nth(3)).toHaveAttribute('stroke', 'blue');
});
