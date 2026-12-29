import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  input,
  model,
  signal,
} from '@angular/core';
import { LucideBot, LucideSmilePlus, LucideUser } from '@lucide/angular';
import { LanguageService } from '../../core/i18n/language.service';
import { EmojiPickerComponent } from './emoji-picker.component';

export type ChatRole = 'user' | 'assistant';

export interface ChatReaction {
  sender: ChatRole;
  emoji: string;
}

@Component({
  selector: 'app-chat-message-container',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [EmojiPickerComponent, LucideBot, LucideSmilePlus, LucideUser],
  templateUrl: './chat-message-container.component.html',
  styleUrl: './chat-message-container.component.css',
  host: {
    role: 'article',
    '[class.chat-message--user]': 'sender() === "user"',
  },
})
export class ChatMessageContainerComponent {
  public readonly sender = input.required<ChatRole>();
  public readonly reactAs = input<ChatRole>('user');
  public readonly reactions = model<readonly ChatReaction[]>([]);

  protected readonly language = inject(LanguageService);
  protected readonly open = signal(false);
  protected readonly groups = computed(() => {
    const groups = new Map<string, Set<ChatRole>>();

    for (const { emoji, sender } of this.reactions()) {
      const roles = groups.get(emoji) ?? new Set<ChatRole>();
      roles.add(sender);
      groups.set(emoji, roles);
    }

    return Array.from(groups, ([emoji, roles]) => ({
      emoji,
      selected: roles.has(this.reactAs()),
      user: roles.has('user'),
      count: roles.size,
      label: [...roles].map((role) => this.language.text.chatMessage[role]).join(', '),
    }));
  });

  public toggleReaction(emoji: string, sender: ChatRole = this.reactAs()): void {
    this.reactions.update((current) => {
      const remaining = current.filter((item) => item.sender !== sender || item.emoji !== emoji);
      return remaining.length < current.length ? remaining : [...current, { sender, emoji }];
    });
  }

  protected positionPicker(trigger: HTMLButtonElement, panel: HTMLElement): void {
    const rect = trigger.getBoundingClientRect();
    const gap = 6;
    const below = window.innerHeight - rect.bottom;
    const above = rect.top > below && below < 332;
    panel.style.left = Math.max(gap, Math.min(rect.left, window.innerWidth - 312 - gap)) + 'px';
    panel.style.top = above ? 'auto' : rect.bottom + gap + 'px';
    panel.style.bottom = above ? window.innerHeight - rect.top + gap + 'px' : 'auto';
    panel.style.maxHeight = Math.max(rect.top, below) - 2 * gap + 'px';
    this.open.set(true);
  }
}
