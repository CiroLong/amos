import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

function readStyles(): string {
  return readFileSync(join(process.cwd(), 'src/styles.css'), 'utf8');
}

function readMainWindow() {
  const config = JSON.parse(
    readFileSync(join(process.cwd(), 'src-tauri/tauri.conf.json'), 'utf8'),
  ) as {
    app: {
      windows: Array<{ label: string; width?: number; height?: number }>;
    };
  };
  return config.app.windows.find((window) => window.label === 'main');
}

function ruleBody(styles: string, selector: RegExp): string {
  const match = styles.match(new RegExp(`${selector.source}\\s*\\{([^}]*)\\}`));
  expect(match, `missing CSS rule ${selector.source}`).not.toBeNull();
  return match?.[1] ?? '';
}

describe('compact panel layout', () => {
  it('follows the actual webview client size instead of assuming an exact CSS viewport', () => {
    const styles = readStyles();
    const mainWindow = readMainWindow();
    const rootRule = ruleBody(styles, /html,\s*body,\s*#root/);
    const shellRule = ruleBody(styles, /\.app-shell/);
    const panelRule = ruleBody(styles, /\.menubar-panel/);

    expect(mainWindow).toMatchObject({ width: 360, height: 520 });

    expect(rootRule).toContain('width: 100%');
    expect(rootRule).toContain('height: 100%');
    expect(rootRule).toContain('min-width: 0');
    expect(rootRule).not.toContain('360px');

    expect(shellRule).toContain('width: 100%');
    expect(shellRule).toContain('height: 100%');
    expect(shellRule).toContain('min-width: 0');
    expect(shellRule).not.toContain('360px');

    expect(panelRule).toContain('width: 100%');
    expect(panelRule).toContain('max-width: 100%');
  });

  it('keeps every source tab inside the compact panel width', () => {
    const styles = readStyles();
    const tabsRule = ruleBody(styles, /\.tool-tabs/);
    const tabRule = ruleBody(styles, /\.tool-tab/);
    const tabLabelRule = ruleBody(styles, /\.tool-tab span/);

    expect(tabsRule).toContain('overflow-x: hidden');
    expect(tabRule).toContain('flex: 1 1 0');
    expect(tabRule).toContain('min-width: 0');
    expect(tabRule).not.toContain('min-width: max-content');
    expect(tabLabelRule).toContain('text-overflow: ellipsis');
  });
});
