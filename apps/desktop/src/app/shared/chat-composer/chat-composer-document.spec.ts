import { ChatMessagePart, createChatDocument, readChatDocument } from './chat-composer-document';

describe('Chat composer document', () => {
  it('preserves text, line breaks, absolute file paths and invocation identifiers', () => {
    const message: readonly ChatMessagePart[] = [
      { kind: 'text', text: 'Review ' },
      { kind: 'file', label: 'README.md', value: '/workspace/docs/README.md' },
      { kind: 'text', text: '\n\n' },
      { kind: 'skill', label: 'review', value: 'code-review' },
      { kind: 'text', text: ' ' },
      { kind: 'command', label: 'help', value: 'help' },
    ];

    expect(readChatDocument(createChatDocument(message))).toEqual(message);
  });
});
