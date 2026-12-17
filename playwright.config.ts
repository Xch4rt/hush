import { defineConfig, devices } from '@playwright/test';

// Deterministic screenshots of the Dictado panel, rendered by the dev gallery
// (`dev.html?state=<name>&frozen=1`) in WebKit to match WKWebView.
export default defineConfig({
  testDir: 'tests',
  snapshotPathTemplate: '{testDir}/__screenshots__/{arg}{ext}',
  fullyParallel: true,
  reporter: [['list']],
  expect: { toHaveScreenshot: { maxDiffPixelRatio: 0.002, animations: 'disabled', caret: 'hide', scale: 'device' } },
  use: { baseURL: 'http://localhost:1420' },
  projects: [
    {
      name: 'webkit',
      use: { ...devices['Desktop Safari'], deviceScaleFactor: 2, viewport: { width: 464, height: 234 } },
    },
  ],
  webServer: {
    command: 'pnpm dev',
    url: 'http://localhost:1420/dev.html',
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});
