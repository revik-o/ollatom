import { Messages } from '../../messages';
import { pluralizeSlavic } from './pluralize';

export const ru = {
  common: {
    close: 'Закрыть',
    welcome: 'Добро пожаловать',
  },
  designSystem: {
    title: 'Дизайн-система',
    button: 'Кнопка',
    disabled: 'Неактивная',
    select: 'Список выбора',
  },
  modelSelection: {
    unknownReasoning: 'Возможности рассуждения неизвестны',
    reasoningAuto: 'Авто',
    reasoningOn: 'Вкл.',
    reasoningOff: 'Выкл.',
    reasoningAutoDefault: ({ defaultLabel }: { defaultLabel: string }) => `Авто (${defaultLabel})`,
    model: 'Модель ИИ',
    reasoning: 'Рассуждение',
    providerModels: ({ providerName }: { providerName: string }) => `Модели ${providerName}`,
    selectModel: 'Выберите модель',
    selectReasoning: 'Выберите режим рассуждения',
    selectModelFirst: 'Сначала выберите модель',
    loadingModels: 'Загрузка моделей…',
    loadingReasoning: 'Загрузка возможностей рассуждения…',
    noModels: 'Нет установленных моделей',
    reasoningUnsupported: 'Рассуждение не поддерживается',
    modelLoadError: 'Не удалось загрузить модели',
    reasoningLoadError: 'Не удалось загрузить возможности рассуждения',
    refresh: 'Обновить',
  },
  files: {
    selected: ({ count = 0 }: { count?: number } = {}) =>
      `Выбрано ${count} ${pluralizeSlavic(count, { one: 'файл', few: 'файла', many: 'файлов' })}`,
  },
  language: {
    english: 'Английский',
    russian: 'Русский',
    ukrainian: 'Украинский',
  },
} satisfies Messages;
