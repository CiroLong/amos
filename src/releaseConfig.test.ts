import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

type TauriConfig = {
  app: {
    windows: Array<{
      label: string;
      visible?: boolean;
      skipTaskbar?: boolean;
    }>;
  };
  bundle: {
    active: boolean;
    targets: string;
    icon?: string[];
  };
};

function readText(path: string): string {
  return readFileSync(join(process.cwd(), path), 'utf8');
}

function readTauriConfig(): TauriConfig {
  return JSON.parse(readText('src-tauri/tauri.conf.json')) as TauriConfig;
}

describe('release configuration', () => {
  it('keeps the v0.1.2 release version consistent across manifests and release docs', () => {
    const expectedVersion = '0.1.2';
    const packageJson = JSON.parse(readText('package.json')) as { version?: string };
    const packageLock = JSON.parse(readText('package-lock.json')) as {
      version?: string;
      packages?: Record<string, { version?: string }>;
    };
    const tauriConfig = JSON.parse(readText('src-tauri/tauri.conf.json')) as {
      version?: string;
    };
    const cargoManifest = readText('src-tauri/Cargo.toml');
    const cargoLock = readText('src-tauri/Cargo.lock');
    const readme = readText('README.md');
    const releaseGuide = readText('docs/release-build.md');
    const releaseWorkflow = readText('.github/workflows/release.yml');

    expect(packageJson.version).toBe(expectedVersion);
    expect(packageLock.version).toBe(expectedVersion);
    expect(packageLock.packages?.['']?.version).toBe(expectedVersion);
    expect(tauriConfig.version).toBe(expectedVersion);
    expect(cargoManifest).toMatch(
      new RegExp(`\\[package\\][\\s\\S]*?version = "${expectedVersion}"`),
    );
    expect(cargoLock).toMatch(
      new RegExp(`name = "amos"\\nversion = "${expectedVersion}"`),
    );
    expect(readme).toContain(`version-${expectedVersion}-`);
    expect(releaseGuide).toContain(`git tag v${expectedVersion}`);
    expect(releaseWorkflow).toContain(`default: "v${expectedVersion}"`);
  });

  it('keeps the production window hidden from taskbar-first surfaces', () => {
    const config = readTauriConfig();
    const mainWindow = config.app.windows.find((window) => window.label === 'main');
    const libSource = readText('src-tauri/src/lib.rs');
    const traySource = readText('src-tauri/src/tray.rs');
    const mainSource = readText('src-tauri/src/main.rs');

    expect(mainWindow).toMatchObject({
      visible: false,
      skipTaskbar: true,
    });
    expect(libSource).toContain('tray::setup_background_app(app)');
    expect(traySource).toContain(
      '#[cfg(target_os = "macos")]\n    app.set_dock_visibility(false);',
    );
    expect(traySource).toContain(
      '#[cfg(target_os = "windows")]\n    if let Some(window)',
    );
    expect(mainSource).toContain('windows_subsystem = "windows"');
  });

  it('builds bundled production artifacts with the app icon', () => {
    const config = readTauriConfig();

    expect(config.bundle.active).toBe(true);
    expect(config.bundle.targets).toBe('all');
    expect(config.bundle.icon).toEqual(
      expect.arrayContaining([
        'icons/32x32.png',
        'icons/128x128.png',
        'icons/128x128@2x.png',
        'icons/icon.png',
        'icons/icon.icns',
        'icons/icon.ico',
      ]),
    );
  });

  it('documents how to generate and locate production artifacts', () => {
    const guide = readText('docs/release-build.md');

    expect(guide).toContain('npm run tauri build');
    expect(guide).toContain('src-tauri/target/release/bundle');
    expect(guide).toContain('macOS');
    expect(guide).toContain('Windows');
    expect(guide).toContain('退出');
  });

  it('publishes focused macOS and Windows release installers', () => {
    const workflow = readText('.github/workflows/release.yml');

    expect(workflow).toContain('macos-latest');
    expect(workflow).toContain('windows-latest');
    expect(workflow).toContain('registry-url: https://registry.npmjs.org/');
    expect(workflow).toContain('--target universal-apple-darwin --bundles dmg');
    expect(workflow).toContain('--bundles nsis');
    expect(workflow).toContain('releaseDraft: true');
    expect(workflow).toContain('uploadUpdaterJson: false');
  });

  it('declares the MIT license consistently', () => {
    const packageJson = JSON.parse(readText('package.json')) as {
      license?: string;
    };
    const cargoManifest = readText('src-tauri/Cargo.toml');
    const license = readText('LICENSE');
    const readme = readText('README.md');

    expect(packageJson.license).toBe('MIT');
    expect(cargoManifest).toContain('license = "MIT"');
    expect(license).toContain('MIT License');
    expect(license).toContain('Copyright (c) 2026 CiroLong');
    expect(readme).toContain('[MIT License](LICENSE)');
  });

  it('uses only the public npm registry for CI dependencies', () => {
    const npmConfig = readText('.npmrc');
    const lockfile = JSON.parse(readText('package-lock.json')) as {
      packages: Record<string, { resolved?: string }>;
    };
    const resolvedUrls = Object.values(lockfile.packages)
      .map((pkg) => pkg.resolved)
      .filter((url): url is string => Boolean(url));

    expect(npmConfig).toContain('registry=https://registry.npmjs.org/');
    expect(npmConfig).toContain('omit-lockfile-registry-resolved=true');
    expect(resolvedUrls).toEqual([]);
  });
});
