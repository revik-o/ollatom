import {
  afterNextRender,
  ChangeDetectionStrategy,
  Component,
  computed,
  ElementRef,
  inject,
  output,
  resource,
  signal,
  viewChild,
} from '@angular/core';
import { LanguageService } from '../../core/i18n/language.service';

const catalogs = {
  en: () => import('emojibase-data/en/compact.json'),
  ua: () => import('emojibase-data/uk/compact.json'),
  ru: () => import('emojibase-data/ru/compact.json'),
};

const segmenter = new Intl.Segmenter(undefined, { granularity: 'grapheme' });

function isEmoji(value: string): boolean {
  return (
    segmenter.segment(value).containing(0)?.segment === value &&
    /\p{Extended_Pictographic}|\p{Emoji_Presentation}|\u20e3/u.test(value)
  );
}

@Component({
  selector: 'app-emoji-picker',
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: './emoji-picker.component.html',
  styleUrl: './emoji-picker.component.css',
})
export class EmojiPickerComponent {
  public readonly selected = output<string>();
  private readonly searchBox = viewChild.required<ElementRef<HTMLInputElement>>('searchBox');
  protected readonly language = inject(LanguageService);
  protected readonly quick = ['👍', '❤️', '😂', '🎉', '🔥', '👀', '🙏'];
  protected readonly query = signal('');
  private readonly pageSize = 84;
  protected readonly limit = signal(this.pageSize);
  private readonly catalog = resource({
    params: () => this.language.currentLocale,
    loader: async ({ params }) => {
      const { default: entries } = await catalogs[params]();
      return entries
        .filter((entry) => entry.group !== undefined)
        .flatMap((entry) => [entry, ...(entry.skins ?? [])]);
    },
    defaultValue: [],
  });

  protected readonly matches = computed(() => {
    const query = this.query().trim();

    if (isEmoji(query)) {
      return [{ unicode: query, label: query }];
    }

    const emojis = this.catalog.hasValue() ? this.catalog.value() : [];

    if (!query) {
      return emojis;
    }

    const term = query.toLowerCase();

    return emojis.filter(
      (emoji) =>
        emoji.label.toLowerCase().includes(term) ||
        emoji.tags?.some((tag) => tag.toLowerCase().includes(term)),
    );
  });

  public constructor() {
    afterNextRender(() => this.searchBox().nativeElement.focus({ preventScroll: true }));
  }

  protected search(value: string, grid: HTMLElement): void {
    this.query.set(value);
    this.limit.set(this.pageSize);
    grid.scrollTop = 0;
  }

  protected showMore(): void {
    this.limit.update((limit) => limit + this.pageSize);
  }

  protected onScroll(grid: HTMLElement): void {
    if (
      grid.scrollHeight - grid.scrollTop - grid.clientHeight < 80 &&
      this.limit() < this.matches().length
    ) {
      this.showMore();
    }
  }

  protected submit(event: KeyboardEvent): void {
    const first = this.matches()[0];

    if (event.key === 'Enter' && first && this.query().trim() && !event.isComposing) {
      event.preventDefault();
      this.selected.emit(first.unicode);
    }
  }
}
