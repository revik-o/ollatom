import { ChangeDetectionStrategy, Component, input } from '@angular/core';
import { LucideBot, LucideUser } from '@lucide/angular';
import { I18nTxt } from '../../core/i18n/i18n';

@Component({
  selector: 'app-chat-message-container',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [I18nTxt, LucideBot, LucideUser],
  template: ` <div class="chat-message__content"><ng-content /></div> `,
  styleUrl: './chat-message-container.component.css',
  host: {
    role: 'article',
    '[class.chat-message--user]': 'sender() === "user"',
  },
})
export class ChatMessageContainerComponent {
  public readonly sender = input.required<'user' | 'assistant'>();
}
