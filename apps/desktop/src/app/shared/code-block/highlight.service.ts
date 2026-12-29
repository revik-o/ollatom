import { afterNextRender, Injectable, signal } from '@angular/core';
import type { HLJSApi } from 'highlight.js';

@Injectable({ providedIn: 'root' })
export class HighlightService {
  private readonly highlighter = signal<HLJSApi | null>(null);

  public constructor() {
    afterNextRender(() => this.initialize());
  }

  public highlight(source: string, language: string): string | null {
    const highlighter = this.highlighter();

    if (!highlighter) {
      return null;
    }

    const grammar = highlighter.getLanguage(language);

    if (!grammar || grammar === highlighter.getLanguage('plaintext')) {
      return null;
    }

    return highlighter.highlight(source, { language }).value;
  }

  private async initialize(): Promise<void> {
    try {
      const { default: highlighter } = await import('highlight.js');
      this.highlighter.set(highlighter);
    } catch (error) {
      console.warn('Syntax highlighting unavailable. Displaying plain text.', error);
    }
  }
}
