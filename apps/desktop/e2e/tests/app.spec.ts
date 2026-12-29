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
              controls: ['close', 'minimize', 'maximize'],
              controlsSide: 'left',
              leftControlCount: 1,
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
              id: 'medgemma2:e4b',
              displayName: 'medgemma2:e4b',
            },
            { provider: 'ollama', providerName: 'Ollama', id: 'gpt-oss', displayName: 'gpt-oss' },
            { provider: 'ollama', providerName: 'Ollama', id: 'llama3.2', displayName: 'llama3.2' },
            { provider: 'ollama', providerName: 'Ollama', id: 'legacy', displayName: 'legacy' },
          ];
        case 'search_workspace_files': {
          if ((payload as { rootDirectory: string }).rootDirectory !== '/workspace')
            throw new Error('Missing workspace root');
          const query = (payload as { query: string }).query.toLowerCase();
          return [
            { name: 'README.md', absolutePath: '/workspace/README.md', relativePath: 'README.md' },
            {
              name: 'README.txt',
              absolutePath: '/workspace/docs/README.txt',
              relativePath: 'docs/README.txt',
            },
          ].filter((file) => file.name.toLowerCase().includes(query));
        }
        case 'get_model_reasoning_capabilities':
          switch ((payload as { model: string }).model) {
            case 'medgemma2:e4b':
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
    const closeWindow = page.getByRole('button', { name: 'Close', exact: true });
    await expect(closeWindow).toHaveCount(1);
    const spacer = page.locator('.window-frame__titlebar-space');
    const space = await spacer.boundingBox();
    expect((await closeWindow.boundingBox())!.x).toBeLessThan(space!.x);
    expect((await minimize.boundingBox())!.x).toBeGreaterThanOrEqual(space!.x + space!.width);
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

    const newChat = gallery.getByRole('button', { name: 'New chat', exact: true });
    await expect(newChat.first()).toBeEnabled();
    await expect(newChat.first().locator('svg[aria-hidden="true"]')).toBeVisible();
    await expect(newChat.nth(1)).toBeDisabled();

    const code = gallery.locator('app-code-block');
    await expect(code.first().locator('.hljs-keyword').first()).toHaveText('export');
    await expect(code.nth(1).locator('code')).toContainText('def greet');
    await expect(code.nth(2).locator('code')).toContainText('# Greetings');
    await expect(code.nth(3).locator('code')).toHaveText('Expected output:\n  Hello, world!', {
      useInnerText: true,
    });
    const sql = code.filter({ hasText: 'queries/greetings.sql' });
    await expect(sql.locator('.hljs-keyword').first()).toHaveText('SELECT');
    const diff = gallery.locator('app-diff-block');
    await expect(diff.locator('summary')).toContainText('+2');
    await expect(diff.locator('summary')).toContainText('−1');
    await expect(diff.locator('code .added')).toHaveCount(2);
    await expect(diff.locator('code .removed')).toHaveCount(1);
    const cmd = gallery.locator('app-cmd-block');
    await expect(cmd.locator('summary')).toContainText('Exit code 0');
    await expect(cmd.getByRole('region')).toContainText(/npm test.*stdout.*stderr.*stdout/s);

    for (const block of [code.first(), diff, cmd]) {
      const summary = block.locator('summary');
      await summary.click();
      await expect(block.getByRole('region', { includeHidden: true })).toBeHidden();
      await expect(code.nth(1).getByRole('region')).toBeVisible();
      await summary.press('Enter');
      await expect(block.getByRole('region')).toBeVisible();
    }

    const firstCheckbox = gallery.getByRole('checkbox', { name: 'Option 1' });
    const secondCheckbox = gallery.getByRole('checkbox', { name: 'Option 2' });
    const firstRadio = gallery.getByRole('radio', { name: 'Option 1' });
    const secondRadio = gallery.getByRole('radio', { name: 'Option 2' });
    await expect(gallery.getByRole('checkbox', { name: 'Disabled' })).toBeDisabled();
    await expect(gallery.getByRole('radio', { name: 'Disabled' })).toBeDisabled();
    await expect(firstCheckbox).toBeChecked();
    await expect(secondCheckbox).not.toBeChecked();
    await secondCheckbox.press('Space');
    await expect(firstCheckbox).toBeChecked();
    await expect(secondCheckbox).toBeChecked();
    await expect(firstRadio).toBeChecked();
    await firstRadio.press('ArrowRight');
    await expect(firstRadio).not.toBeChecked();
    await expect(secondRadio).toBeChecked();
    await expect(secondCheckbox).toHaveCSS('background-color', 'rgb(250, 250, 250)');
    await expect(secondRadio).toHaveCSS('background-color', 'rgb(250, 250, 250)');

    const projectTree = gallery.getByRole('tree', { name: 'Project chat tree' });
    const treeItems = projectTree.getByRole('treeitem');
    const desktopProject = projectTree.getByRole('treeitem', { name: 'Ollatom Desktop' });
    const titleEditor = projectTree.getByRole('textbox', { name: 'Rename' });
    const navigationChat = projectTree.getByRole('treeitem', { name: 'Add keyboard navigation' });
    const accessibilityChat = projectTree.getByRole('treeitem', { name: 'Accessibility review' });
    await expect(treeItems).toHaveCount(12);
    await desktopProject.press('F2');
    await expect(titleEditor).toBeFocused();
    const folderBounds = await desktopProject.locator(':scope > svg').boundingBox();
    const projectEditorBounds = await titleEditor.boundingBox();
    expect(projectEditorBounds!.x - folderBounds!.x - folderBounds!.width).toBeGreaterThanOrEqual(
      8,
    );
    await titleEditor.press('Escape');
    await expect(navigationChat).toHaveAttribute('aria-selected', 'true');
    await navigationChat.press('ArrowRight');
    await expect(accessibilityChat).toBeFocused();
    await accessibilityChat.press('Enter');
    await expect(accessibilityChat).toHaveCSS('background-color', 'rgb(24, 24, 24)');
    await expect(navigationChat).toHaveAttribute('aria-selected', 'false');
    await accessibilityChat.press('ArrowLeft');
    await expect(navigationChat).toBeFocused();
    await navigationChat.press('ArrowLeft');
    await expect(treeItems).toHaveCount(10);
    await desktopProject.click();
    await expect(treeItems).toHaveCount(4);
    await desktopProject.click();
    await expect(navigationChat).toHaveAttribute('aria-expanded', 'false');
    await navigationChat.press('ArrowRight');
    await expect(accessibilityChat).toHaveAttribute('aria-selected', 'true');

    const conversation = gallery.getByRole('region', { name: 'Chat message container' });
    const userMessage = conversation.getByRole('article').first();
    const assistantMessage = conversation.getByRole('article').last();
    await expect(userMessage).toContainText('Can you review the changes');
    await expect(assistantMessage).toContainText('I’ll check the diff');
    await expect(userMessage).toHaveCSS('background-color', 'rgb(24, 24, 24)');
    await expect(assistantMessage).toHaveCSS('background-color', 'rgb(0, 0, 0)');

    const thumbs = userMessage.getByRole('button', { name: /👍/ });
    await expect(thumbs).toHaveAccessibleName('👍 · Assistant');
    await thumbs.click();
    await expect(thumbs).toHaveAttribute('aria-pressed', 'true');
    await expect(thumbs).toContainText('2');
    await thumbs.click();
    await expect(thumbs).toHaveAccessibleName('👍 · Assistant');

    const addReaction = assistantMessage.getByRole('button', { name: 'Add reaction' });
    const picker = assistantMessage.getByRole('dialog', { name: 'Add reaction' });
    const search = picker.getByRole('searchbox');
    await addReaction.click();
    await expect(search).toBeFocused();
    await search.fill('otter');
    await picker.getByRole('button', { name: 'otter', exact: true }).click();
    await expect(picker).toBeHidden();
    await expect(assistantMessage.getByRole('button', { name: '🦦 · You' })).toBeVisible();
    await conversation.getByRole('radio', { name: 'Assistant' }).check();
    await addReaction.click();
    await search.fill('🦦');
    await search.press('Enter');
    await expect(assistantMessage.getByRole('button', { name: /🦦/ })).toContainText('2');
    await conversation.getByRole('radio', { name: 'You' }).check();
    await assistantMessage.getByRole('button', { name: /🦦/ }).click();
    await expect(assistantMessage.getByRole('button', { name: '🦦 · Assistant' })).toBeVisible();
    for (const emoji of ['👩🏿‍🚀', '🇺🇦', '1️⃣', '👨‍👨‍👧‍👦']) {
      await addReaction.click();
      await search.fill(emoji);
      await search.press('Enter');
      const reaction = assistantMessage.getByRole('button', { name: emoji + ' · You' });
      await expect(reaction).toHaveAttribute('aria-pressed', 'true');
      await reaction.click();
      await expect(reaction).toHaveCount(0);
    }
    await addReaction.click();
    await search.press('Escape');
    await expect(picker).toBeHidden();

    const chatComposer = gallery.getByRole('textbox', { name: 'Chat message' });
    await expect(chatComposer).toBeVisible();
    await gallery.getByLabel(/Workspace folder/).fill('/workspace');
    await chatComposer.pressSequentially('Read @read');
    const fileSuggestions = gallery.getByRole('listbox', { name: 'Files' });
    await expect(fileSuggestions.getByRole('option')).toHaveCount(2);
    await chatComposer.press('ArrowDown');
    await chatComposer.press('Enter');
    const fileReference = chatComposer.locator('[data-reference-kind="file"]');
    await expect(fileReference).toHaveText('README.txt');
    await expect(fileReference).toHaveAttribute(
      'data-reference-value',
      '/workspace/docs/README.txt',
    );
    await expect(fileReference).toHaveCSS('color', 'rgb(128, 185, 251)');
    await expect(chatComposer).not.toContainText('/workspace/docs/README.txt');
    await chatComposer.pressSequentially('/rev');
    await expect(gallery.getByRole('option', { name: /review/ })).toBeVisible();
    await chatComposer.press('Enter');
    const skillReference = chatComposer.locator('[data-reference-kind="skill"]');
    await expect(skillReference).toHaveText('/review');
    await chatComposer.pressSequentially('/help');
    await gallery.getByRole('option', { name: /help/ }).click();
    const commandReference = chatComposer.locator('[data-reference-kind="command"]');
    await expect(commandReference).toHaveText('/help');
    await chatComposer.press('Enter');
    await chatComposer.pressSequentially('Continue here');
    await expect(chatComposer.locator('p')).toHaveCount(2);

    const determinateProgressBar = gallery.getByRole('progressbar', {
      name: 'Determinate progress',
      exact: true,
    });
    const indeterminateProgressBar = gallery.getByRole('progressbar', {
      name: 'Indeterminate progress',
      exact: true,
    });
    const circularDeterminateProgressBar = gallery.getByRole('progressbar', {
      name: 'Circular determinate progress',
      exact: true,
    });
    const circularIndeterminateProgressBar = gallery.getByRole('progressbar', {
      name: 'Circular indeterminate progress',
      exact: true,
    });
    const determinateProgressIndicator = determinateProgressBar.locator('.progress-bar__indicator');
    const indeterminateProgressIndicator = indeterminateProgressBar.locator(
      '.progress-bar__indicator',
    );
    const circularDeterminateProgressIndicator = circularDeterminateProgressBar.locator(
      '.progress-bar__indicator',
    );
    const circularIndeterminateProgressIndicator = circularIndeterminateProgressBar.locator(
      '.progress-bar__indicator',
    );
    const progressInput = gallery.getByRole('slider');
    await expect(determinateProgressBar).toHaveAttribute('aria-valuenow', '60');
    await expect(determinateProgressBar).toHaveCSS('background-color', 'rgb(46, 46, 46)');
    await expect(determinateProgressIndicator).toHaveCSS('background-color', 'rgb(250, 250, 250)');
    await expect(indeterminateProgressBar).toBeVisible();
    expect(await indeterminateProgressBar.getAttribute('aria-valuenow')).toBeNull();
    await expect(indeterminateProgressIndicator).toHaveCSS('animation-iteration-count', 'infinite');
    await expect(circularDeterminateProgressBar).toHaveAttribute('aria-valuenow', '60');
    await expect(circularDeterminateProgressBar).toHaveCSS('width', '40px');
    await expect(circularDeterminateProgressBar).toHaveCSS('height', '40px');
    await expect(circularDeterminateProgressIndicator).toHaveCSS(
      'background-image',
      'conic-gradient(rgb(250, 250, 250) 60%, rgb(46, 46, 46) 60%)',
    );
    await expect(circularIndeterminateProgressBar).toBeVisible();
    expect(await circularIndeterminateProgressBar.getAttribute('aria-valuenow')).toBeNull();
    await expect(circularIndeterminateProgressIndicator).toHaveCSS(
      'animation-iteration-count',
      'infinite',
    );
    await progressInput.press('Home');
    await expect(determinateProgressBar).toHaveAttribute('aria-valuenow', '0');
    await expect(determinateProgressIndicator).toHaveCSS('width', '0px');
    await expect(circularDeterminateProgressBar).toHaveAttribute('aria-valuenow', '0');
    await expect(circularDeterminateProgressIndicator).toHaveCSS(
      'background-image',
      'conic-gradient(rgb(250, 250, 250) 0%, rgb(46, 46, 46) 0%)',
    );
    await progressInput.press('End');
    await expect(determinateProgressBar).toHaveAttribute('aria-valuenow', '100');
    await expect(determinateProgressIndicator).toHaveCSS(
      'width',
      await determinateProgressBar.evaluate((progressBar) => getComputedStyle(progressBar).width),
    );
    await expect(circularDeterminateProgressBar).toHaveAttribute('aria-valuenow', '100');
    await expect(circularDeterminateProgressIndicator).toHaveCSS(
      'background-image',
      'conic-gradient(rgb(250, 250, 250) 100%, rgb(46, 46, 46) 100%)',
    );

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
    await expect(modelSelect).toHaveText('medgemma2:e4b');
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
    await expect(accessibilityChat).toHaveCSS('background-color', 'rgb(237, 237, 237)');
    await accessibilityChat.scrollIntoViewIfNeeded();
    const originalTitle = await accessibilityChat.getByText('Accessibility review').boundingBox();
    const originalRow = await accessibilityChat.boundingBox();
    await accessibilityChat.press('F2');
    await expect(titleEditor).toBeFocused();
    const editorBounds = await titleEditor.boundingBox();
    expect(await accessibilityChat.boundingBox()).toMatchObject({ height: originalRow!.height });
    expect(editorBounds!.x).toBeCloseTo(originalTitle!.x, 0);
    expect(editorBounds!.y).toBeCloseTo(originalTitle!.y, 0);
    await expect(accessibilityChat).toHaveText('');
    await titleEditor.fill('Discard this name');
    await titleEditor.press('Escape');
    await expect(accessibilityChat).toBeFocused();
    await expect(accessibilityChat).toHaveText('Accessibility review');
    await accessibilityChat.press('F2');
    await titleEditor.fill('   ');
    await expect(projectTree.getByRole('button', { name: 'Save' })).toBeDisabled();
    await titleEditor.fill('  Check contrast  ');
    await titleEditor.press('Enter');
    const renamedChat = projectTree.getByRole('treeitem', { name: 'Check contrast', exact: true });
    await expect(renamedChat).toHaveAttribute('aria-selected', 'true');
    await navigationChat.press('Delete');
    await expect(projectTree.getByText('This also deletes all nested chats.')).toBeVisible();
    await projectTree.getByRole('button', { name: 'Cancel' }).click();
    await expect(renamedChat).toBeVisible();
    await navigationChat.press('Delete');
    await projectTree.getByRole('button', { name: 'Delete', exact: true }).click();
    await expect(treeItems).toHaveCount(9);
    await expect(projectTree.getByRole('treeitem', { selected: true })).toHaveCount(0);
    await desktopProject.hover();
    await projectTree.getByRole('button', { name: 'Rename Ollatom Desktop' }).click();
    await titleEditor.fill('Desktop client');
    await projectTree.getByRole('button', { name: 'Save' }).click();
    const renamedProject = projectTree.getByRole('treeitem', { name: 'Desktop client' });
    await renamedProject.hover();
    await projectTree.getByRole('button', { name: 'Delete Desktop client' }).click();
    await projectTree.getByRole('button', { name: 'Delete', exact: true }).click();
    await expect(treeItems).toHaveCount(3);
    await expect(userMessage).toHaveCSS('background-color', 'rgb(237, 237, 237)');
    await expect(assistantMessage).toHaveCSS('background-color', 'rgb(255, 255, 255)');
    await expect(button).toHaveCSS('background-color', 'rgb(237, 237, 237)');
    await expect(secondCheckbox).toHaveCSS('background-color', 'rgb(10, 10, 10)');
    await expect(secondRadio).toHaveCSS('background-color', 'rgb(10, 10, 10)');
    await expect(modelSelect).toHaveCSS('background-color', 'rgb(237, 237, 237)');
    await expect(fileReference).toHaveCSS('color', 'rgb(23, 88, 168)');
    await expect(skillReference).toHaveCSS('color', 'rgb(105, 69, 170)');
    await expect(commandReference).toHaveCSS('color', 'rgb(153, 92, 13)');
    await expect(determinateProgressBar).toHaveCSS('background-color', 'rgb(214, 214, 214)');
    await expect(determinateProgressIndicator).toHaveCSS('background-color', 'rgb(10, 10, 10)');
    await expect(indeterminateProgressIndicator).toHaveCSS('background-color', 'rgb(10, 10, 10)');
    await expect(circularDeterminateProgressIndicator).toHaveCSS(
      'background-image',
      'conic-gradient(rgb(10, 10, 10) 100%, rgb(214, 214, 214) 100%)',
    );
    await expect(circularIndeterminateProgressIndicator).toHaveCSS(
      'background-image',
      'conic-gradient(rgb(10, 10, 10) 40%, rgb(214, 214, 214) 40%)',
    );
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await expect(indeterminateProgressIndicator).toHaveCSS('animation-name', 'none');
    await expect(circularIndeterminateProgressIndicator).toHaveCSS('animation-name', 'none');

    await gallery.getByRole('button', { name: 'Close', exact: true }).click();
    await expect(gallery).toHaveCount(0);
    await expect(toggle).toHaveAttribute('aria-pressed', 'false');
  });
}
