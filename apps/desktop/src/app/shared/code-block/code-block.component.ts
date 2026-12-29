import { ChangeDetectionStrategy, Component, computed, inject, input } from '@angular/core';
import { LucideFileCode, LucideFileText } from '@lucide/angular';
import { OutputBlockComponent } from '../output-block/output-block.component';
import { HighlightService } from './highlight.service';

@Component({
  selector: 'app-code-block',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OutputBlockComponent],
  templateUrl: './code-block.component.html',
  styleUrl: './code-block.component.css',
})
export class CodeBlockComponent {
  public readonly code = input.required<string>();
  public readonly fileName = input<string>();
  public readonly language = input<string>();

  private readonly highlighter = inject(HighlightService);

  protected readonly format = computed(() => {
    const fileName = this.fileName();
    return this.language()?.trim() || fileName?.split(/[./\\]/).pop() || 'txt';
  });

  protected readonly highlighted = computed(() =>
    this.highlighter.highlight(this.code(), this.format()),
  );

  protected readonly fileIcon = computed(() =>
    this.highlighted() === null ? LucideFileText : LucideFileCode,
  );
}
