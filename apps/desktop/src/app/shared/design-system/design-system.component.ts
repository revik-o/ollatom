import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  linkedSignal,
  output,
  signal,
} from '@angular/core';
import { I18nTxt } from '../../core/i18n/i18n';
import { LanguageService } from '../../core/i18n/language.service';
import { IpcService } from '../../core/ipc/ipc.service';
import { ButtonComponent } from '../button/button.component';
import { ChatComposerComponent } from '../chat-composer/chat-composer.component';
import { ChatSuggestion } from '../chat-composer/chat-composer-document';
import { ChatMessageContainerComponent } from '../chat-message-container/chat-message-container.component';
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
