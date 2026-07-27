import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

function loadIndexDocument(): Document {
  const html = readFileSync(join(process.cwd(), 'index.html'), 'utf8');
  return new DOMParser().parseFromString(html, 'text/html');
}

describe('index.html', () => {
  it('declares the Amos menubar document defaults', () => {
    const doc = loadIndexDocument();

    expect(doc.documentElement.getAttribute('lang')).toBe('zh-CN');
    expect(doc.documentElement.getAttribute('data-theme')).toBe('system');
    expect(doc.documentElement.getAttribute('data-visual-theme')).toBe('genshin');
    expect(doc.title).toBe('Amos Menu Bar');
    expect(
      doc.querySelector('meta[name="color-scheme"]')?.getAttribute('content'),
    ).toBe('light dark');
    expect(
      doc.querySelector('meta[name="description"]')?.getAttribute('content'),
    ).toContain('AI coding token usage');
    expect(doc.getElementById('root')?.getAttribute('data-app-root')).toBe(
      'amos-menubar',
    );
  });
});
