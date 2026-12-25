import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  effect,
  ElementRef,
  inject,
  input,
  model,
  resource,
  signal,
  viewChild,
  ViewEncapsulation,
} from '@angular/core';
import { baseKeymap, splitBlock } from 'prosemirror-commands';
import { history, redo, undo } from 'prosemirror-history';
import { keymap } from 'prosemirror-keymap';
import { EditorState } from 'prosemirror-state';
import { EditorView } from 'prosemirror-view';
import { LanguageService } from '../../core/i18n/language.service';
import {
  chatComposerSchema,
  ChatMessagePart,
  ChatSuggestion,
  createChatDocument,
  readChatDocument,
} from './chat-composer-document';

interface ChatInvocation {
  trigger: '@' | '/';
  query: string;
  from: number;
  to: number;
}

let nextChatComposerIdentifier = 0;

@Component({
  selector: 'app-chat-composer',
  changeDetection: ChangeDetectionStrategy.OnPush,
  encapsulation: ViewEncapsulation.None,
  templateUrl: './chat-composer.component.html',
  styleUrl: './chat-composer.component.css',
})
export class ChatComposerComponent implements AfterViewInit {
  public readonly label = input.required<string>();
  public readonly placeholder = input('');
  public readonly message = model<readonly ChatMessagePart[]>([]);
  public readonly searchFiles =
    input.required<(query: string) => Promise<readonly ChatSuggestion[]>>();
  public readonly slashSuggestions = input<readonly ChatSuggestion[]>([]);

  protected readonly languageService = inject(LanguageService);
  protected readonly suggestionListIdentifier = `chat-composer-suggestions-${nextChatComposerIdentifier++}`;
  protected readonly invocation = signal<ChatInvocation | null>(null);
  protected readonly activeSuggestionIndex = signal(0);

  private readonly editorContainer = viewChild.required<ElementRef<HTMLElement>>('editorContainer');
  private readonly editorView = signal<EditorView | null>(null);
  private renderedMessage: readonly ChatMessagePart[] = [];
  private readonly fileSearch = resource({
    params: () => {
      const invocation = this.invocation();
      return invocation?.trigger === '@'
        ? { query: invocation.query, search: this.searchFiles() }
        : undefined;
    },
    loader: async ({ params, abortSignal }) => {
      await new Promise<void>((resolve) => setTimeout(resolve, 120));
      return abortSignal.aborted ? [] : params.search(params.query);
    },
  });

  protected readonly isSearching = computed(
    () => this.invocation()?.trigger === '@' && this.fileSearch.isLoading(),
  );
  protected readonly searchError = computed(
    () => this.invocation()?.trigger === '@' && !!this.fileSearch.error(),
  );
  protected readonly suggestions = computed(() => {
    const invocation = this.invocation();
    if (!invocation) {
      return [];
    }
    if (invocation.trigger === '@') {
      return !this.fileSearch.isLoading() && this.fileSearch.hasValue()
        ? this.fileSearch.value()
        : [];
    }

    const query = invocation.query.toLowerCase();
    return this.slashSuggestions().filter(
      (suggestion) => suggestion.kind !== 'file' && suggestion.label.toLowerCase().includes(query),
    );
  });

  public constructor() {
    inject(DestroyRef).onDestroy(() => this.editorView()?.destroy());

    effect(() => {
      const editorView = this.editorView();
      const message = this.message();
      if (editorView && message !== this.renderedMessage) {
        this.renderedMessage = message;
        editorView.updateState(this.createEditorState(message));
        this.invocation.set(null);
      }
    });

    effect(() => {
      const editorView = this.editorView();
      const suggestions = this.suggestions();
      const invocation = this.invocation();
      const activeSuggestionIndex = this.activeSuggestionIndex();
      editorView?.setProps({
        attributes: {
          role: 'textbox',
          'aria-multiline': 'true',
          'aria-label': this.label(),
          'aria-placeholder': this.placeholder(),
          'data-placeholder': this.placeholder(),
          'aria-autocomplete': 'list',
          'aria-controls': invocation ? this.suggestionListIdentifier : '',
          'aria-activedescendant': suggestions[activeSuggestionIndex]
            ? this.suggestionIdentifier(activeSuggestionIndex)
            : '',
        },
      });
    });
  }

  public ngAfterViewInit(): void {
    this.renderedMessage = this.message();
    const editorView = new EditorView(this.editorContainer().nativeElement, {
      state: this.createEditorState(this.renderedMessage),
      dispatchTransaction: (transaction) => {
        editorView.updateState(editorView.state.apply(transaction));
        if (transaction.docChanged) {
          this.renderedMessage = readChatDocument(editorView.state.doc);
          this.message.set(this.renderedMessage);
        }
        this.updateInvocation(editorView);
      },
      handleKeyDown: (_editorView, keyboardEvent) => this.handleKeyDown(keyboardEvent),
      handleDOMEvents: {
        blur: () => {
          this.invocation.set(null);
          return false;
        },
      },
    });
    this.editorView.set(editorView);
  }

  protected suggestionIdentifier(suggestionIndex: number): string {
    return `${this.suggestionListIdentifier}-${suggestionIndex}`;
  }

  protected selectSuggestion(suggestion: ChatSuggestion): void {
    const editorView = this.editorView();
    const invocation = this.invocation();
    if (!editorView || !invocation) {
      return;
    }

    const reference = chatComposerSchema.nodes['reference'].create(suggestion);
    editorView.dispatch(
      editorView.state.tr
        .replaceWith(invocation.from, invocation.to, [reference, chatComposerSchema.text(' ')])
        .scrollIntoView(),
    );
    this.invocation.set(null);
    editorView.focus();
  }

  private createEditorState(message: readonly ChatMessagePart[]): EditorState {
    return EditorState.create({
      doc: createChatDocument(message),
      plugins: [
        history(),
        keymap({ 'Mod-z': undo, 'Mod-y': redo, 'Mod-Shift-z': redo, 'Shift-Enter': splitBlock }),
        keymap(baseKeymap),
      ],
    });
  }

  private updateInvocation(editorView: EditorView): void {
    const selection = editorView.state.selection;
    const textBeforeCursor = selection.$from.parent.textBetween(
      0,
      selection.$from.parentOffset,
      '\n',
      '\ufffc',
    );
    const match = selection.empty ? /(?:^|\s)([@/])([^\s\ufffc]*)$/.exec(textBeforeCursor) : null;
    if (!match) {
      this.invocation.set(null);
      return;
    }

    const query = match[2];
    const trigger = match[1] as '@' | '/';
    const currentInvocation = this.invocation();
    if (
      currentInvocation?.query === query &&
      currentInvocation.trigger === trigger &&
      currentInvocation.to === selection.from
    ) {
      return;
    }

    this.activeSuggestionIndex.set(0);
    this.invocation.set({
      trigger,
      query,
      from: selection.from - query.length - 1,
      to: selection.from,
    });
  }

  private handleKeyDown(keyboardEvent: KeyboardEvent): boolean {
    if (
      !this.invocation() ||
      keyboardEvent.isComposing ||
      keyboardEvent.shiftKey ||
      keyboardEvent.ctrlKey ||
      keyboardEvent.metaKey
    ) {
      return false;
    }

    if (keyboardEvent.key === 'Escape') {
      this.invocation.set(null);
      return true;
    }

    const suggestions = this.suggestions();
    if (!suggestions.length) {
      return false;
    }

    const selectedIndex = this.activeSuggestionIndex();
    switch (keyboardEvent.key) {
      case 'ArrowDown':
      case 'ArrowUp': {
        const nextIndex =
          (selectedIndex + (keyboardEvent.key === 'ArrowDown' ? 1 : -1) + suggestions.length) %
          suggestions.length;
        this.activeSuggestionIndex.set(nextIndex);
        document
          .getElementById(this.suggestionIdentifier(nextIndex))
          ?.scrollIntoView({ block: 'nearest' });
        return true;
      }
      case 'Enter':
      case 'Tab':
        this.selectSuggestion(suggestions[selectedIndex] ?? suggestions[0]);
        return true;
      default:
        return false;
    }
  }
}
