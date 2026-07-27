import { invoke } from '@tauri-apps/api/core';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { getUsageOverview } from './tauriApi';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

const invokeMock = vi.mocked(invoke);

describe('getUsageOverview', () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  it('sends the selected heatmap range to the Tauri command', () => {
    void getUsageOverview('7D', 'all', '3M');

    expect(invokeMock).toHaveBeenCalledWith('get_usage_overview', {
      range: '7D',
      sourceFilter: 'all',
      heatmapRange: '3M',
    });
  });

  it('defaults the heatmap to one year', () => {
    void getUsageOverview();

    expect(invokeMock).toHaveBeenCalledWith('get_usage_overview', {
      range: '7D',
      sourceFilter: 'all',
      heatmapRange: '1Y',
    });
  });
});
