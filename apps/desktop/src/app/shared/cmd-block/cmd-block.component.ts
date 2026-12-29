import { ChangeDetectionStrategy, Component, input } from '@angular/core';
import { LucideTerminal } from '@lucide/angular';
import { I18nTxt } from '../../core/i18n/i18n';
import { OutputBlockComponent } from '../output-block/output-block.component';

export interface CommandLog {
  stream: 'stdout' | 'stderr';
  text: string;
}

@Component({
  selector: 'app-cmd-block',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OutputBlockComponent, I18nTxt],
  templateUrl: './cmd-block.component.html',
  styleUrl: './cmd-block.component.css',
})
export class CmdBlockComponent {
  public readonly command = input.required<string>();
  public readonly logs = input<readonly CommandLog[]>([]);
  public readonly exitCode = input<number | null>(null);
  protected readonly terminal = LucideTerminal;
}
