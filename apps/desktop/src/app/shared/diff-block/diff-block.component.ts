import { ChangeDetectionStrategy, Component, computed, input } from '@angular/core';
import { LucideFileDiff } from '@lucide/angular';
import { OutputBlockComponent } from '../output-block/output-block.component';

@Component({
  selector: 'app-diff-block',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OutputBlockComponent],
  templateUrl: './diff-block.component.html',
  styleUrl: './diff-block.component.css',
})
export class DiffBlockComponent {
  public readonly fileName = input.required<string>();
  public readonly diff = input.required<string>();
  protected readonly fileDiff = LucideFileDiff;

  protected readonly changes = computed(() => {
    let added = 0;
    let removed = 0;
    let inHunk = false;

    const lines = this.diff()
      .split(/\r?\n/)
      .map((text) => {
        if (text.startsWith('@@ ')) {
          inHunk = true;
          return { text, kind: 'hunk' };
        }

        if (text.startsWith('diff --git ')) {
          inHunk = false;
        }

        if (!inHunk && /^(---|\+\+\+)\s/.test(text)) {
          return { text, kind: 'header' };
        }

        if (text.startsWith('+')) {
          added++;
          return { text, kind: 'added' };
        }

        if (text.startsWith('-')) {
          removed++;
          return { text, kind: 'removed' };
        }

        return { text, kind: 'context' };
      });

    return { added, removed, lines };
  });
}
