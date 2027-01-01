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
    await expect(editor.locator('svg')).toHaveCount(5);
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
