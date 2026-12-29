import { ChangeDetectionStrategy, Component, input } from '@angular/core';
import { LucideChevronRight, LucideDynamicIcon, type LucideIcon } from '@lucide/angular';

@Component({
  selector: 'app-output-block',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [LucideChevronRight, LucideDynamicIcon],
  templateUrl: './output-block.component.html',
  styleUrl: './output-block.component.css',
})
export class OutputBlockComponent {
  public readonly label = input.required<string>();
  public readonly icon = input.required<LucideIcon>();
}
