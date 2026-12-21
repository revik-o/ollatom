import { ChangeDetectionStrategy, Component, output } from '@angular/core';
import { I18nTxt } from '../../core/i18n/i18n';
import { ButtonComponent } from '../button/button.component';

@Component({
  selector: 'app-design-system',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [ButtonComponent, I18nTxt],
  templateUrl: './design-system.component.html',
  styleUrl: './design-system.component.css',
})
export class DesignSystemComponent {
  public readonly close = output<void>();
}
