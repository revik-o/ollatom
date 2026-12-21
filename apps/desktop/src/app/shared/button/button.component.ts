import { ChangeDetectionStrategy, Component } from '@angular/core';

@Component({
  selector: 'button[appButton]',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: '<ng-content />',
  styleUrl: './button.component.css',
  host: { type: 'button' },
})
export class ButtonComponent {}
