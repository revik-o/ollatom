import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  linkedSignal,
  output,
  signal,
} from '@angular/core';
import { LucidePlus } from '@lucide/angular';
import { I18nTxt } from '../../core/i18n/i18n';
import { LanguageService } from '../../core/i18n/language.service';
import { IpcService } from '../../core/ipc/ipc.service';
import { ButtonComponent } from '../button/button.component';
import { ChatComposerComponent } from '../chat-composer/chat-composer.component';
import { ChatSuggestion } from '../chat-composer/chat-composer-document';
import {
  ChatMessageContainerComponent,
  type ChatRole,
} from '../chat-message-container/chat-message-container.component';
import { CmdBlockComponent, type CommandLog } from '../cmd-block/cmd-block.component';
import { CodeBlockComponent } from '../code-block/code-block.component';
import { DiffBlockComponent } from '../diff-block/diff-block.component';
import { LlmModelSelectionComponent } from '../llm-model-selection/llm-model-selection.component';
import { ProgressBarComponent } from '../progress-bar/progress-bar.component';
import { type ProjectChatTreeItem } from '../project-chat-tree/project-chat-tree';
import { ProjectChatTreeComponent } from '../project-chat-tree/project-chat-tree.component';
import { SelectionControlComponent } from '../selection-control/selection-control.component';

@Component({
  selector: 'app-design-system',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    ButtonComponent,
    ChatComposerComponent,
    ChatMessageContainerComponent,
    CmdBlockComponent,
    CodeBlockComponent,
    DiffBlockComponent,
    I18nTxt,
    LlmModelSelectionComponent,
    ProgressBarComponent,
    ProjectChatTreeComponent,
    SelectionControlComponent,
  ],
  templateUrl: './design-system.component.html',
  styleUrl: './design-system.component.css',
})
export class DesignSystemComponent {
  public readonly close = output<void>();

  protected readonly languageService = inject(LanguageService);
  protected readonly reactAs = signal<ChatRole>('user');
  protected readonly reactionRoles: readonly ChatRole[] = ['user', 'assistant'];
  protected readonly plusIcon = LucidePlus;
  protected readonly files = [
    {
      name: 'src/greet.ts',
      language: 'TypeScript',
      code: [
        'export function greet(name: string): string {',
        "  return 'Hello, ' + name + '!';",
        '}',
      ].join('\n'),
    },
    {
      name: 'scripts/greet.py',
      language: 'Python',
      code: ['def greet(name: str) -> str:', '    return f"Hello, {name}!"'].join('\n'),
    },
    {
      name: 'README.md',
      language: 'Markdown',
      code: ['# Greetings', '', 'Run `npm test` to check the examples.'].join('\n'),
    },
    {
      name: 'notes.txt',
      language: 'txt',
      code: ['Expected output:', '  Hello, world!'].join('\n'),
    },
    { name: 'queries/greetings.sql', code: 'SELECT name FROM greetings ORDER BY name;' },
  ];

  protected readonly diff = [
    '@@ -1,3 +1,4 @@',
    ' export function greet(name: string): string {',
    "-  return 'Hello, ' + name + '!';",
    "+  const displayName = name.trim() || 'world';",
    "+  return 'Hello, ' + displayName + '!';",
    ' }',
  ].join('\n');

  protected readonly logs: readonly CommandLog[] = [
    { stream: 'stdout', text: 'Running tests for src/greet.ts' },
    { stream: 'stderr', text: 'Warning: no local configuration found. Using defaults.' },
    { stream: 'stdout', text: '2 tests passed' },
  ];
  protected readonly progress = signal(60);
  private readonly ipcService = inject(IpcService);

  protected readonly projects = linkedSignal<readonly ProjectChatTreeItem[]>(() => {
    const titles = this.languageService.text.designSystem.projectChatTree;
    return [
      {
        id: 'desktop',
        title: 'Ollatom Desktop',
        children: [
          {
            id: 'review',
            title: titles.reviewChanges,
            children: [{ id: 'regressions', title: titles.regressionReview }],
          },
          { id: 'setup', title: titles.desktopSetup },
          {
            id: 'navigation',
            title: titles.keyboardNavigation,
            children: [
              { id: 'accessibility', title: titles.accessibilityReview },
              { id: 'keyboard-tests', title: titles.keyboardTests },
            ],
          },
          { id: 'dependencies', title: titles.updateDependencies },
          { id: 'release', title: titles.releaseNotes },
        ],
      },
      {
        id: 'documentation',
        title: 'Ollatom Docs',
        children: [
          { id: 'guide', title: titles.gettingStarted },
          { id: 'links', title: titles.checkLinks },
        ],
      },
    ];
  });

  protected readonly workspaceDirectory = signal('');
  protected readonly searchFiles = computed(() => {
    const root = this.workspaceDirectory().trim();
    return async (query: string): Promise<readonly ChatSuggestion[]> => {
      if (!root) {
        return [];
      }

      return (await this.ipcService.searchWorkspaceFiles(query, root)).map((file) => ({
        kind: 'file',
        label: file.name,
        value: file.absolutePath,
        description: file.relativePath,
      }));
    };
  });

  protected readonly slashSuggestions = computed<readonly ChatSuggestion[]>(() => [
    {
      kind: 'skill',
      label: 'review',
      value: 'review',
      description: this.languageService.text.chatComposer.reviewSkill,
    },
    {
      kind: 'skill',
      label: 'summarize',
      value: 'summarize',
      description: this.languageService.text.chatComposer.summarizeSkill,
    },
    {
      kind: 'command',
      label: 'help',
      value: 'help',
      description: this.languageService.text.chatComposer.helpCommand,
    },
  ]);
}
