import { Node, Schema } from 'prosemirror-model';

export type ChatReferenceKind = 'file' | 'skill' | 'command';

export interface ChatReference {
  kind: ChatReferenceKind;
  label: string;
  value: string;
}

export interface ChatSuggestion extends ChatReference {
  description?: string;
}

export type ChatMessagePart = { kind: 'text'; text: string } | ChatReference;

function referenceText(reference: ChatReference): string {
  return reference.kind === 'file' ? reference.label : `/${reference.label}`;
}

export const chatComposerSchema = new Schema({
  nodes: {
    doc: { content: 'paragraph+' },
    paragraph: {
      content: 'inline*',
      parseDOM: [{ tag: 'p' }],
      toDOM: () => ['p', 0],
    },
    text: { group: 'inline' },
    reference: {
      group: 'inline',
      inline: true,
      atom: true,
      attrs: { kind: {}, label: {}, value: {} },
      toDOM: (node) => {
        const reference = node.attrs as ChatReference;
        return [
          'span',
          {
            class: 'chat-composer__reference',
            'data-reference-kind': reference.kind,
            'data-reference-label': reference.label,
            'data-reference-value': reference.value,
            title: reference.value,
          },
          referenceText(reference),
        ];
      },
      parseDOM: [
        {
          tag: 'span[data-reference-kind][data-reference-label][data-reference-value]',
          getAttrs: (element) => {
            const kind = element.getAttribute('data-reference-kind');
            const label = element.getAttribute('data-reference-label');
            const value = element.getAttribute('data-reference-value');

            return (kind === 'file' || kind === 'skill' || kind === 'command') && label && value
              ? { kind, label, value }
              : false;
          },
        },
      ],
      leafText: (node) =>
        node.attrs['kind'] === 'file'
          ? node.attrs['value']
          : referenceText(node.attrs as ChatReference),
    },
  },
});

export function createChatDocument(message: readonly ChatMessagePart[]): Node {
  const paragraphs: Node[] = [];
  let paragraph: Node[] = [];

  for (const messagePart of message) {
    if (messagePart.kind === 'text') {
      const lines = messagePart.text.split('\n');
      lines.forEach((line, lineIndex) => {
        if (lineIndex > 0) {
          paragraphs.push(chatComposerSchema.nodes['paragraph'].create(null, paragraph));
          paragraph = [];
        }
        if (line) {
          paragraph.push(chatComposerSchema.text(line));
        }
      });
    } else {
      paragraph.push(chatComposerSchema.nodes['reference'].create(messagePart));
    }
  }

  paragraphs.push(chatComposerSchema.nodes['paragraph'].create(null, paragraph));
  return chatComposerSchema.nodes['doc'].create(null, paragraphs);
}

export function readChatDocument(document: Node): readonly ChatMessagePart[] {
  const message: ChatMessagePart[] = [];

  const appendText = (text: string) => {
    const previousPart = message.at(-1);
    if (previousPart?.kind === 'text') {
      previousPart.text += text;
    } else if (text) {
      message.push({ kind: 'text', text });
    }
  };

  document.forEach((paragraph, _offset, paragraphIndex) => {
    if (paragraphIndex > 0) {
      appendText('\n');
    }
    paragraph.forEach((node) => {
      if (node.isText) {
        appendText(node.text ?? '');
      } else {
        message.push({ ...node.attrs } as ChatReference);
      }
    });
  });

  return message;
}
