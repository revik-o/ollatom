import { expect, test } from '@playwright/test';
import { emitMockTauriEvent, installTauriIpcMock } from '../support/ipc.mock';
import { WINDOW_APPEARANCE_CHANGED_EVENT_NAME } from '../../src/app/core/ipc/ipc-events';

const INITIAL_STARTUP_SNAPSHOT = {
  isDebugBuild: false,
  backdrop: 'opaque',
  chrome: {
    mode: 'native_standard',
    controls: [],
    titleBarHeight: 0,
    controlsSide: 'right',
    controlsInsetStart: 0,
    controlsInsetEnd: 0,
    scaleFactor: 1,
  },
};

test('opens the desktop application UI with mocked IPC', async ({ page }) => {
  const pageErrors: string[] = [];
  const consoleErrors: string[] = [];
  const invokedCommands: string[] = [];

  page.on('pageerror', (error) => pageErrors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') {
      consoleErrors.push(message.text());
    }
  });

  await installTauriIpcMock(page, (command, payload) => {
    invokedCommands.push(command);

    switch (command) {
      case 'get_application_config_value_by_key': {
        const configurationRequest = payload as { key?: string } | undefined;
        if (configurationRequest?.key !== 'app.language') {
          throw new Error(`Unexpected application configuration key: ${configurationRequest?.key}`);
        }
        return 'en';
      }
      case 'wait_for_background_ready':
        return INITIAL_STARTUP_SNAPSHOT;
      case 'set_window_interactive_regions':
        return null;
      case 'set_window_appearance':
        return 'opaque';
      default:
        throw new Error(`Unexpected IPC command: ${command}`);
    }
  });

  await page.goto('/');

  await expect(page.locator('app-window-frame')).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect.poll(() => invokedCommands).toContain('set_window_interactive_regions');

  await emitMockTauriEvent(page, WINDOW_APPEARANCE_CHANGED_EVENT_NAME, {
    ...INITIAL_STARTUP_SNAPSHOT,
    backdrop: 'wayland_blur',
  });
  await expect(page.locator('html')).toHaveAttribute('data-backdrop', 'wayland_blur');

  expect(pageErrors).toEqual([]);
  expect(consoleErrors).toEqual([]);
});

for (const isDebugBuild of [true, false]) {
  test(`design system visibility and behavior in ${isDebugBuild ? 'debug' : 'release'} builds`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme: 'dark' });
    await installTauriIpcMock(page, (command, payload) => {
      switch (command) {
        case 'get_application_config_value_by_key':
          return (payload as { key: string }).key === 'app.theme' ? 'system' : 'en';
        case 'wait_for_background_ready':
          return {
            ...INITIAL_STARTUP_SNAPSHOT,
            isDebugBuild,
            chrome: {
              ...INITIAL_STARTUP_SNAPSHOT.chrome,
              mode: 'client_drawn',
              controls: ['minimize', 'maximize', 'close'],
              titleBarHeight: 40,
            },
          };
        case 'set_window_interactive_regions':
          return null;
        case 'set_window_appearance':
          return 'opaque';
        case 'list_local_models':
          return [
            {
              provider: 'ollama',
              providerName: 'Ollama',
              id: 'gemma4:e2b',
              displayName: 'gemma4:e2b',
            },
            { provider: 'ollama', providerName: 'Ollama', id: 'gpt-oss', displayName: 'gpt-oss' },
            { provider: 'ollama', providerName: 'Ollama', id: 'llama3.2', displayName: 'llama3.2' },
            { provider: 'ollama', providerName: 'Ollama', id: 'legacy', displayName: 'legacy' },
          ];
        case 'get_model_reasoning_capabilities':
          switch ((payload as { model: string }).model) {
            case 'gemma4:e2b':
              return {
                kind: 'boolean',
                canDisable: true,
                defaultEnabled: true,
                provenance: 'api_reported',
              };
            case 'gpt-oss':
              return {
                kind: 'granular',
                levels: ['low', 'medium', 'high', 'xhigh', 'very-high', 'very_low'],
                canDisable: false,
                default: { mode: 'level', level: 'medium' },
                provenance: 'api_reported',
              };
            case 'llama3.2':
              return { kind: 'unsupported', provenance: 'api_reported' };
            default:
              return { kind: 'unknown', provenance: 'unknown' };
          }
        default:
          throw new Error(`Unexpected IPC command: ${command}`);
      }
    });

    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('data-ui-exposed', 'true');
    const minimize = page.getByRole('button', { name: 'Minimize', exact: true });
    const toggle = page.getByRole('button', { name: 'Design system', exact: true });
    await expect(minimize).toBeVisible();
    if (!isDebugBuild) {
      await expect(toggle).toHaveCount(0);
      await expect(page.locator('app-design-system')).toHaveCount(0);
      return;
    }

    await expect(toggle).toBeVisible();
    const toggleBounds = await toggle.boundingBox();
    const minimizeBounds = await minimize.boundingBox();
    expect(toggleBounds!.x + toggleBounds!.width).toBeCloseTo(minimizeBounds!.x);
    await toggle.click();
    const gallery = page.locator('app-design-system');
    const button = gallery.getByRole('button', { name: 'Button', exact: true });
    await expect(gallery).toBeVisible();
    await expect(button).toBeEnabled();
    await expect(gallery.getByRole('button', { name: 'Disabled' })).toBeDisabled();
    await expect(button).toHaveCSS('background-color', 'rgb(24, 24, 24)');

    const modelSelect = gallery.getByRole('combobox', { name: 'AI model' });
    const reasoningSelect = gallery.getByRole('combobox', { name: 'Reasoning' });
    await expect(modelSelect).toBeEnabled();
    await expect(reasoningSelect).toBeDisabled();
    await modelSelect.click();
    const modelGroup = gallery.getByRole('group', { name: 'Ollama models' });
    await expect(modelGroup).toBeVisible();
    await expect(modelGroup.getByRole('option')).toHaveCount(4);
    await expect(modelGroup.locator('.select__group-label svg')).toBeVisible();
    await modelSelect.press('Enter');
    await expect(modelSelect).toHaveText('gemma4:e2b');
    await expect(reasoningSelect).toHaveText('Auto (On)');
    await reasoningSelect.click();
    await expect(gallery.getByRole('option')).toHaveCount(3);
    await expect(gallery.getByRole('option', { name: 'Off', exact: true })).toBeVisible();
    await expect(gallery.getByRole('option', { name: 'On', exact: true })).toBeVisible();
    await gallery.getByRole('option', { name: 'On', exact: true }).click();
    await expect(reasoningSelect).toHaveText('On');

    await modelSelect.click();
    await gallery.getByRole('option', { name: 'gpt-oss', exact: true }).click();
    await expect(modelSelect).toHaveText('gpt-oss');
    await expect(reasoningSelect).toHaveText('Auto (Medium)');
    await reasoningSelect.click();
    await expect(gallery.getByRole('option')).toHaveCount(7);
    await expect(gallery.getByRole('option', { name: 'Extra high', exact: true })).toBeVisible();
    await expect(gallery.getByRole('option', { name: 'Very high', exact: true })).toBeVisible();
    await expect(gallery.getByRole('option', { name: 'Very low', exact: true })).toBeVisible();
    await expect(gallery.getByRole('option', { name: 'Off', exact: true })).toHaveCount(0);
    await reasoningSelect.press('Escape');
    await expect(reasoningSelect).toHaveAttribute('aria-expanded', 'false');

    await modelSelect.click();
    await gallery.getByRole('option', { name: 'llama3.2', exact: true }).click();
    await expect(reasoningSelect).toBeDisabled();
    await expect(reasoningSelect).toHaveText('Reasoning not supported');

    await modelSelect.click();
    await gallery.getByRole('option', { name: 'legacy', exact: true }).click();
    await expect(reasoningSelect).toBeDisabled();
    await expect(reasoningSelect).toHaveText('Reasoning capabilities unknown');

    await page.emulateMedia({ colorScheme: 'light' });
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'white');
    await expect(button).toHaveCSS('background-color', 'rgb(237, 237, 237)');
    await expect(modelSelect).toHaveCSS('background-color', 'rgb(237, 237, 237)');

    await gallery.getByRole('button', { name: 'Close', exact: true }).click();
    await expect(gallery).toHaveCount(0);
    await expect(toggle).toHaveAttribute('aria-pressed', 'false');
  });
}
