import { ChangeDetectionStrategy, Component, computed, input } from '@angular/core';

@Component({
  selector: 'app-progress-bar',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: '<div class="progress-bar__indicator"></div>',
  styleUrl: './progress-bar.component.css',
  host: {
    role: 'progressbar',
    'aria-valuemin': '0',
    'aria-valuemax': '100',
    '[attr.aria-label]': 'label()',
    '[attr.aria-valuenow]': 'normalizedProgress()',
    '[class.progress-bar--circle]': 'shape() === "circle"',
    '[class.progress-bar--indeterminate]': 'normalizedProgress() === null',
    '[style.--progress-bar-percentage]': '(normalizedProgress() ?? 40) + "%"',
  },
})
export class ProgressBarComponent {
  public readonly label = input.required<string>();
  public readonly progress = input<number | null>(null);
  public readonly shape = input<'linear' | 'circle'>('linear');

  protected readonly normalizedProgress = computed(() => {
    const progress = this.progress();
    return progress === null || !Number.isFinite(progress)
      ? null
      : Math.min(100, Math.max(0, progress));
  });
}
