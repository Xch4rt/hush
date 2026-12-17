import { expect, test } from '@playwright/test';

const STATES = ['listening', 'paused', 'three-lines', 'finalizing', 'error'] as const;

for (const name of STATES) {
  test(`Dictado · ${name}`, async ({ page }) => {
    await page.goto(`/dev.html?state=${name}&frozen=1&lang=es`);
    const panel = page.locator('section.panel');
    await expect(panel).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    await expect(page).toHaveScreenshot(`${name}.png`);
  });
}
