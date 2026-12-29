import { ChangeDetectionStrategy, Component, input } from '@angular/core';
import { LucideDynamicIcon, type LucideIcon } from '@lucide/angular';

@Component({
  selector: 'button[appButton]',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [LucideDynamicIcon],
  template: `
    @if (icon(); as buttonIcon) {
      <svg [lucideIcon]="buttonIcon" size="16" aria-hidden="true" />
    }

    <ng-content />
  `,
  styleUrl: './button.component.css',
  host: { type: 'button' },
})
export class ButtonComponent {
  public readonly icon = input<LucideIcon>();
}
