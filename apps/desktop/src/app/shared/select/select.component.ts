import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  ElementRef,
  inject,
  input,
  model,
  signal,
  viewChild,
  DOCUMENT,
} from '@angular/core';
import {
  LucideCheck,
  LucideChevronDown,
  LucideDynamicIcon,
  type LucideIcon,
} from '@lucide/angular';

export interface SelectOption {
  value: string;
  label: string;
}

export interface SelectOptionGroup {
  key: string;
  label?: string;
  icon?: LucideIcon;
  options: readonly SelectOption[];
}

let nextSelectIdentifier = 0;

@Component({
  selector: 'app-select',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [LucideCheck, LucideChevronDown, LucideDynamicIcon],
  templateUrl: './select.component.html',
  styleUrl: './select.component.css',
  host: {
    '(window:resize)': 'closeOptions()',
  },
})
export class SelectComponent {
  public readonly disabled = input(false);
  public readonly label = input.required<string>();
  public readonly placeholder = input.required<string>();
  public readonly optionGroups = input.required<readonly SelectOptionGroup[]>();
  public readonly value = model<string | null>(null);

  private readonly document = inject(DOCUMENT);
  private readonly listbox = viewChild.required<ElementRef<HTMLElement>>('listbox');
  private readonly trigger = viewChild.required<ElementRef<HTMLButtonElement>>('trigger');
  private readonly options = computed(() =>
    this.optionGroups().flatMap((optionGroup) => optionGroup.options),
  );

  protected readonly listboxIdentifier = `select-listbox-${nextSelectIdentifier++}`;
  protected readonly isOpen = signal(false);
  protected readonly activeOptionValue = signal<string | null>(null);
  protected readonly isDisabled = computed(() => this.disabled() || !this.options().length);
  protected readonly selectedOption = computed(() =>
    this.options().find((option) => option.value === this.value()),
  );
  protected readonly activeOptionIdentifier = computed(() => {
    const activeOption = this.options().find((option) => option.value === this.activeOptionValue());
    return this.isOpen() && activeOption ? this.optionIdentifier(activeOption) : null;
  });

  public constructor() {
    effect((onCleanup) => {
      if (!this.isOpen()) {
        return;
      }

      const handleScroll = (event: Event) => {
        if (!this.listbox().nativeElement.contains(event.target as Node)) {
          this.closeOptions();
        }
      };

      this.document.addEventListener('scroll', handleScroll, true);
      onCleanup(() => this.document.removeEventListener('scroll', handleScroll, true));
    });
  }

  protected optionIdentifier(option: SelectOption): string {
    return `${this.listboxIdentifier}-${encodeURIComponent(option.value)}`;
  }

  protected toggleOptions(): void {
    if (this.isOpen()) {
      this.closeOptions();
      return;
    }

    this.openOptions();
  }

  protected closeOptions(): void {
    if (this.isOpen()) {
      this.listbox().nativeElement.hidePopover();
      this.isOpen.set(false);
    }
  }

  protected updateOpenState(): void {
    this.isOpen.set(this.listbox().nativeElement.matches(':popover-open'));
  }

  protected selectOption(option: SelectOption): void {
    if (this.isDisabled()) {
      return;
    }

    this.value.set(option.value);
    this.closeOptions();
    this.trigger().nativeElement.focus();
  }

  protected handleKeyDown(event: KeyboardEvent): void {
    switch (event.key) {
      case 'ArrowDown':
      case 'ArrowUp':
      case 'Home':
      case 'End':
        event.preventDefault();
        this.navigateOptions(event.key);
        break;
      case 'Enter':
      case ' ':
        if (this.isOpen()) {
          event.preventDefault();
          const activeOption = this.options().find(
            (option) => option.value === this.activeOptionValue(),
          );
          if (activeOption) {
            this.selectOption(activeOption);
          }
        }
        break;
      case 'Escape':
        if (this.isOpen()) {
          event.preventDefault();
          this.closeOptions();
        }
        break;
      case 'Tab':
        this.closeOptions();
        break;
    }
  }

  private openOptions(): void {
    if (this.isDisabled()) {
      return;
    }

    this.positionListbox();
    this.listbox().nativeElement.showPopover();
    this.isOpen.set(true);
    this.setActiveOption(this.selectedOption() ?? this.options()[0]);
  }

  private navigateOptions(key: string): void {
    const options = this.options();

    if (!this.isOpen()) {
      this.openOptions();

      if (!this.isOpen()) {
        return;
      }

      if (key === 'ArrowUp' && !this.selectedOption()) {
        this.setActiveOption(options.at(-1));
        return;
      }

      if (key === 'ArrowDown' || key === 'ArrowUp') {
        return;
      }
    }

    const activeOptionIndex = options.findIndex(
      (option) => option.value === this.activeOptionValue(),
    );

    const nextOptionIndex =
      key === 'Home'
        ? 0
        : key === 'End'
          ? options.length - 1
          : Math.max(
              0,
              Math.min(options.length - 1, activeOptionIndex + (key === 'ArrowDown' ? 1 : -1)),
            );

    this.setActiveOption(options[nextOptionIndex]);
  }

  private setActiveOption(option: SelectOption | undefined): void {
    this.activeOptionValue.set(option?.value ?? null);

    if (option) {
      this.document
        .getElementById(this.optionIdentifier(option))
        ?.scrollIntoView({ block: 'nearest' });
    }
  }

  private positionListbox(): void {
    const triggerBounds = this.trigger().nativeElement.getBoundingClientRect();
    const listbox = this.listbox().nativeElement;
    const viewportHeight = this.document.documentElement.clientHeight;
    const popupGap = 4;
    const preferredHeight = 260;
    const availableBelow = viewportHeight - triggerBounds.bottom - popupGap;
    const availableAbove = triggerBounds.top - popupGap;
    const opensAbove = availableBelow < Math.min(preferredHeight, availableAbove);

    listbox.style.left = `${triggerBounds.left}px`;
    listbox.style.width = `${triggerBounds.width}px`;
    listbox.style.top = opensAbove ? 'auto' : `${triggerBounds.bottom + popupGap}px`;
    listbox.style.bottom = opensAbove
      ? `${viewportHeight - triggerBounds.top + popupGap}px`
      : 'auto';
    listbox.style.maxHeight = `${Math.min(preferredHeight, opensAbove ? availableAbove : availableBelow)}px`;
  }
}
