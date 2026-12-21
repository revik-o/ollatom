import { Messages } from '../../messages';
import { pluralizeSlavic } from './pluralize';

export const ua = {
  common: {
    close: 'Закрити',
    welcome: 'Вітаємо',
  },
  designSystem: {
    title: 'Система дизайну',
    button: 'Кнопка',
    disabled: 'Неактивна',
    select: 'Список вибору',
  },
  modelSelection: {
    unknownReasoning: 'Можливості міркування невідомі',
    reasoningAuto: 'Авто',
    reasoningOn: 'Увімк.',
    reasoningOff: 'Вимк.',
    reasoningAutoDefault: ({ defaultLabel }: { defaultLabel: string }) => `Авто (${defaultLabel})`,
    model: 'Модель ШІ',
    reasoning: 'Міркування',
    providerModels: ({ providerName }: { providerName: string }) => `Моделі ${providerName}`,
    selectModel: 'Виберіть модель',
    selectReasoning: 'Виберіть режим міркування',
    selectModelFirst: 'Спочатку виберіть модель',
    loadingModels: 'Завантаження моделей…',
    loadingReasoning: 'Завантаження можливостей міркування…',
    noModels: 'Немає встановлених моделей',
    reasoningUnsupported: 'Міркування не підтримується',
    modelLoadError: 'Не вдалося завантажити моделі',
    reasoningLoadError: 'Не вдалося завантажити можливості міркування',
    refresh: 'Оновити',
  },
  files: {
    selected: ({ count = 0 }: { count?: number } = {}) =>
      `Вибрано ${count} ${pluralizeSlavic(count, { one: 'файл', few: 'файли', many: 'файлів' })}`,
  },
  language: {
    english: 'Англійська',
    russian: 'Російська',
    ukrainian: 'Українська',
  },
} satisfies Messages;
