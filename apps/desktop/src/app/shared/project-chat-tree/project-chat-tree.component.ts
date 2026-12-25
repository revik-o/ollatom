import {
  afterNextRender,
  ChangeDetectionStrategy,
  Component,
  computed,
  ElementRef,
  inject,
  Injector,
  input,
  model,
  signal,
  viewChild,
  viewChildren,
} from '@angular/core';
import {
  LucideBot,
  LucideCheck,
  LucideChevronRight,
  LucideFolder,
  LucideMessageSquare,
  LucidePencil,
  LucideTrash2,
  LucideX,
} from '@lucide/angular';
import { LanguageService } from '../../core/i18n/language.service';
import { ButtonComponent } from '../button/button.component';
import {
  containsChat,
  type ProjectChatTreeItem,
  type TreeRow,
  updateTreeItems,
  visibleTreeRows,
} from './project-chat-tree';

@Component({
  selector: 'app-project-chat-tree',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    ButtonComponent,
    LucideBot,
    LucideCheck,
    LucideChevronRight,
    LucideFolder,
    LucideMessageSquare,
    LucidePencil,
    LucideTrash2,
    LucideX,
  ],
  templateUrl: './project-chat-tree.component.html',
  styleUrl: './project-chat-tree.component.css',
})
export class ProjectChatTreeComponent {
  public readonly label = input.required<string>();
  public readonly projects = model.required<readonly ProjectChatTreeItem[]>();
  public readonly selectedChatId = model<string | null>(null);

  private readonly treeItems = viewChildren<ElementRef<HTMLButtonElement>>('treeItem');
  private readonly editor = viewChild<ElementRef<HTMLInputElement>>('editor');
  private readonly cancelButton = viewChild<ElementRef<HTMLButtonElement>>('cancelButton');
  private readonly injector = inject(Injector);
  private readonly languageService = inject(LanguageService);
  private readonly collapsedRows = signal(new Set<string>());
  private readonly focusedRowId = signal<string | null>(null);
  protected readonly action = signal<{ id: string; type: 'rename' | 'delete' } | null>(null);
  protected readonly draftTitle = signal('');
  protected readonly messages = computed(() => this.languageService.text.projectChatTree);

  protected readonly visibleRows = computed(() =>
    visibleTreeRows(this.projects(), this.collapsedRows()),
  );

  protected readonly tabStop = computed(() => {
    const rows = this.visibleRows();
    return rows.find((row) => row.id === this.focusedRowId()) ?? rows[0];
  });

  protected focusRow(row: TreeRow): void {
    this.focusedRowId.set(row.id);
    this.action.set(null);
  }

  protected startAction(row: TreeRow, type: 'rename' | 'delete'): void {
    this.draftTitle.set(row.title);
    this.action.set({ id: row.id, type });
    afterNextRender(
      () => {
        const editor = this.editor()?.nativeElement;
        (editor ?? this.cancelButton()?.nativeElement)?.focus();
        editor?.select();
      },
      { injector: this.injector },
    );
  }

  protected cancelAction(index: number): void {
    this.action.set(null);
    this.treeItems()[index].nativeElement.focus();
  }

  protected confirmAction(row: TreeRow, index: number): void {
    const deleting = this.action()?.type === 'delete';
    const title = this.draftTitle().trim();
    if (!deleting && !title) {
      return;
    }

    this.projects.update((projects) => updateTreeItems(projects, row.id, deleting ? null : title));
    const selectedChatId = this.selectedChatId();
    if (deleting && selectedChatId !== null && containsChat(row, selectedChatId)) {
      this.selectedChatId.set(null);
    }
    this.action.set(null);
    afterNextRender(
      () => {
        const treeItems = this.treeItems();
        treeItems[Math.min(index, treeItems.length - 1)]?.nativeElement.focus();
      },
      { injector: this.injector },
    );
  }

  protected activateRow(row: TreeRow): void {
    if (row.kind === 'project') {
      this.toggleRow(row);
    } else {
      this.selectedChatId.set(row.id);
    }
  }

  protected toggleRow(row: TreeRow): void {
    const collapsedRows = new Set(this.collapsedRows());
    if (row.expanded) {
      collapsedRows.add(row.id);
    } else {
      collapsedRows.delete(row.id);
    }
    this.collapsedRows.set(collapsedRows);
  }

  protected handleKeyDown(event: KeyboardEvent, row: TreeRow, index: number): void {
    const rows = this.visibleRows();
    let destination = index;
    switch (event.key) {
      case 'F2':
        this.startAction(row, 'rename');
        break;
      case 'Delete':
        this.startAction(row, 'delete');
        break;
      case 'ArrowDown':
        destination++;
        break;
      case 'ArrowUp':
        destination--;
        break;
      case 'Home':
        destination = 0;
        break;
      case 'End':
        destination = rows.length - 1;
        break;
      case 'ArrowRight':
        if (row.expanded === false) {
          this.toggleRow(row);
        } else if (row.expanded) {
          destination++;
        }
        break;
      case 'ArrowLeft':
        if (row.expanded) {
          this.toggleRow(row);
        } else if (row.parent) {
          destination = rows.indexOf(row.parent);
        }
        break;
      default:
        return;
    }
    event.preventDefault();
    this.treeItems()[destination]?.nativeElement.focus();
  }
}
