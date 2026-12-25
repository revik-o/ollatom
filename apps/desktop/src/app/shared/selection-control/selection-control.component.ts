import { ChangeDetectionStrategy, Component } from '@angular/core';

@Component({
  selector: 'input[type=checkbox][appCheckbox], input[type=radio][appRadioButton]',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: '',
  styleUrl: './selection-control.component.css',
})
export class SelectionControlComponent {}
