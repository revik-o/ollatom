function pluralizeFiles({ count = 0 }: { count?: number } = {}): string {
  return `${count} ${count === 1 ? 'file' : 'files'} selected`;
}

export const en = {
  common: {
    close: 'Close',
    welcome: 'Welcome',
  },
  designSystem: {
    title: 'Design system',
    button: 'Button',
    disabled: 'Disabled',
    select: 'Select',
  },
  modelSelection: {
    unknownReasoning: 'Reasoning capabilities unknown',
    reasoningAuto: 'Auto',
    reasoningOn: 'On',
    reasoningOff: 'Off',
    reasoningAutoDefault: ({ defaultLabel }: { defaultLabel: string }) => `Auto (${defaultLabel})`,
    model: 'AI model',
    reasoning: 'Reasoning',
    providerModels: ({ providerName }: { providerName: string }) => `${providerName} models`,
    selectModel: 'Select a model',
    selectReasoning: 'Select reasoning mode',
    selectModelFirst: 'Select a model first',
    loadingModels: 'Loading models…',
    loadingReasoning: 'Loading reasoning capabilities…',
    noModels: 'No installed models',
    reasoningUnsupported: 'Reasoning not supported',
    modelLoadError: 'Could not load models',
    reasoningLoadError: 'Could not load reasoning capabilities',
    refresh: 'Refresh',
  },
  files: {
    selected: pluralizeFiles,
  },
  language: {
    english: 'English',
    russian: 'Russian',
    ukrainian: 'Ukrainian',
  },
} as const;
