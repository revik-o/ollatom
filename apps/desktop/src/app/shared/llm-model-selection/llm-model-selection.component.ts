import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  linkedSignal,
  resource,
  signal,
} from '@angular/core';
import { LucideServer } from '@lucide/angular';
import { I18nTxt } from '../../core/i18n/i18n';
import { LanguageService } from '../../core/i18n/language.service';
import {
  IpcService,
  LlmModelSummary,
  ModelReasoningCapabilities,
} from '../../core/ipc/ipc.service';
import { ButtonComponent } from '../button/button.component';
import { SelectComponent, SelectOption, SelectOptionGroup } from '../select/select.component';

function modelOptionValue(modelInformation: LlmModelSummary): string {
  return JSON.stringify([modelInformation.provider, modelInformation.id]);
}

function reasoningLevelLabel(reasoningLevel: string): string {
  if (reasoningLevel === 'xhigh') {
    return 'Extra high';
  }

  const reasoningLevelName = reasoningLevel.replaceAll(/[_-]+/g, ' ');
  return reasoningLevelName.charAt(0).toUpperCase() + reasoningLevelName.slice(1);
}

@Component({
  selector: 'app-llm-model-selection',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [ButtonComponent, I18nTxt, SelectComponent],
  templateUrl: './llm-model-selection.component.html',
  styleUrl: './llm-model-selection.component.css',
})
export class LlmModelSelectionComponent {
  private readonly ipcService = inject(IpcService);

  protected readonly languageService = inject(LanguageService);
  protected readonly selectedModelValue = signal<string | null>(null);
  protected readonly localModels = resource({
    loader: () => this.ipcService.listLocalModels(),
  });
  protected readonly modelReasoningCapabilities = resource({
    params: () => this.selectedModel(),
    loader: ({ params: modelInformation }) =>
      this.ipcService.getModelReasoningCapabilities(modelInformation.provider, modelInformation.id),
  });

  private readonly availableReasoningCapabilities = computed(() => {
    if (!this.modelReasoningCapabilities.hasValue()) {
      return null;
    }

    const capabilities = this.modelReasoningCapabilities.value();

    return capabilities.kind === 'boolean' || capabilities.kind === 'granular'
      ? capabilities
      : null;
  });

  protected readonly selectedReasoningMode = linkedSignal(() =>
    this.availableReasoningCapabilities() ? 'auto' : null,
  );

  private readonly selectedModel = computed(() =>
    this.localModels.hasValue()
      ? this.localModels
          .value()
          .find(
            (modelInformation) => modelOptionValue(modelInformation) === this.selectedModelValue(),
          )
      : undefined,
  );

  protected readonly modelOptionGroups = computed<readonly SelectOptionGroup[]>(() => {
    if (!this.localModels.hasValue()) {
      return [];
    }

    const providerOptionGroups = new Map<string, SelectOptionGroup & { options: SelectOption[] }>();

    for (const modelInformation of this.localModels.value()) {
      let providerOptionGroup = providerOptionGroups.get(modelInformation.provider);

      if (!providerOptionGroup) {
        providerOptionGroup = {
          key: modelInformation.provider,
          label: this.languageService.text.modelSelection.providerModels({
            providerName: modelInformation.providerName,
          }),
          icon: LucideServer,
          options: [],
        };
        providerOptionGroups.set(modelInformation.provider, providerOptionGroup);
      }

      providerOptionGroup.options.push({
        value: modelOptionValue(modelInformation),
        label: modelInformation.displayName,
      });
    }

    return [...providerOptionGroups.values()];
  });

  protected readonly reasoningOptionGroups = computed<readonly SelectOptionGroup[]>(() => {
    const capabilities = this.availableReasoningCapabilities();

    if (!capabilities) {
      return [];
    }

    const messages = this.languageService.text.modelSelection;
    const defaultLabel = this.reasoningDefaultLabel(capabilities);
    const options: SelectOption[] = [
      {
        value: 'auto',
        label:
          defaultLabel === null
            ? messages.reasoningAuto
            : messages.reasoningAutoDefault({ defaultLabel }),
      },
    ];

    if (capabilities.canDisable) {
      options.push({ value: 'disabled', label: messages.reasoningOff });
    }

    if (capabilities.kind === 'boolean') {
      options.push({ value: 'enabled', label: messages.reasoningOn });
    } else {
      for (const reasoningLevel of capabilities.levels) {
        options.push({
          value: `level:${reasoningLevel}`,
          label: reasoningLevelLabel(reasoningLevel),
        });
      }
    }

    return [{ key: 'reasoning-modes', options }];
  });

  private reasoningDefaultLabel(
    capabilities: Extract<ModelReasoningCapabilities, { kind: 'boolean' | 'granular' }>,
  ): string | null {
    const messages = this.languageService.text.modelSelection;

    if (capabilities.kind === 'boolean') {
      if (capabilities.defaultEnabled === null) {
        return null;
      }

      return capabilities.defaultEnabled ? messages.reasoningOn : messages.reasoningOff;
    }

    if (capabilities.default?.mode === 'level') {
      return reasoningLevelLabel(capabilities.default.level);
    }

    return capabilities.default?.mode === 'disabled' ? messages.reasoningOff : null;
  }

  protected readonly modelPlaceholder = computed(() => {
    const messages = this.languageService.text.modelSelection;

    if (this.localModels.isLoading()) {
      return messages.loadingModels;
    }

    if (this.localModels.error()) {
      return messages.modelLoadError;
    }

    return this.modelOptionGroups().length ? messages.selectModel : messages.noModels;
  });

  protected readonly reasoningPlaceholder = computed(() => {
    const messages = this.languageService.text.modelSelection;

    if (!this.selectedModel()) {
      return messages.selectModelFirst;
    }

    if (this.modelReasoningCapabilities.isLoading()) {
      return messages.loadingReasoning;
    }

    if (this.modelReasoningCapabilities.error()) {
      return messages.reasoningLoadError;
    }

    if (
      this.modelReasoningCapabilities.hasValue() &&
      this.modelReasoningCapabilities.value().kind === 'unknown'
    ) {
      return messages.unknownReasoning;
    }

    return this.reasoningOptionGroups()[0]?.options.length
      ? messages.selectReasoning
      : messages.reasoningUnsupported;
  });
}
