import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import App from './App';
import { getUsageOverview, refreshUsage } from './lib/tauriApi';
import type { HeatmapRange, UsageOverview } from './types';

vi.mock('./lib/tauriApi', () => ({
  getUsageOverview: vi.fn(),
  refreshUsage: vi.fn(),
}));

const getUsageOverviewMock = vi.mocked(getUsageOverview);
const refreshUsageMock = vi.mocked(refreshUsage);

function overview(range: HeatmapRange): UsageOverview {
  return {
    generated_at: '2026-07-20T12:00:00Z',
    range: '7D',
    today: { tokens: 100, estimated_cost_microusd: 1_000 },
    seven_days: { tokens: 700, estimated_cost_microusd: 7_000 },
    all_time: { tokens: 1_000, estimated_cost_microusd: 10_000 },
    trend: [],
    heatmap: {
      range,
      days: [
        {
          date: '2026-07-20',
          tokens: 100,
          estimated_cost_microusd: 1_000,
          top_model: 'gpt-5-codex',
          level: 4,
        },
      ],
    },
    top_models: [
      {
        model: 'gpt-5-codex',
        tokens: 700,
        estimated_cost_microusd: 7_000,
      },
    ],
    price_unknown_models: [],
    status: {
      running: false,
      paused: false,
      last_success_at: '2026-07-20T11:58:00Z',
      last_error: '',
      sources: [],
    },
  };
}

describe('App heatmap range', () => {
  beforeEach(() => {
    getUsageOverviewMock.mockReset();
    refreshUsageMock.mockReset();
    getUsageOverviewMock.mockImplementation(async (_range, _source, heatmapRange) =>
      overview(heatmapRange ?? '1Y'),
    );
  });

  it('loads one year initially and reloads backend data for a selected range', async () => {
    const user = userEvent.setup();
    render(<App />);

    const rangeSelect = await screen.findByRole('combobox', {
      name: 'Heatmap time range',
    });
    expect(getUsageOverviewMock).toHaveBeenCalledWith('7D', 'all', '1Y');
    expect(rangeSelect).toHaveValue('1Y');

    await user.selectOptions(rangeSelect, '3M');

    await waitFor(() =>
      expect(getUsageOverviewMock).toHaveBeenLastCalledWith('7D', 'all', '3M'),
    );
    await waitFor(() => expect(rangeSelect).toHaveValue('3M'));
    expect(screen.getByText('1 个活跃日 · 3M')).toBeInTheDocument();
  });

  it('refreshes usage without losing the selected heatmap range', async () => {
    const user = userEvent.setup();
    refreshUsageMock.mockResolvedValue({
      running: false,
      paused: false,
      last_success_at: '2026-07-20T12:01:00Z',
      last_error: '',
      sources: [],
    });
    render(<App />);

    const rangeSelect = await screen.findByRole('combobox', {
      name: 'Heatmap time range',
    });
    await user.selectOptions(rangeSelect, '7D');
    await waitFor(() => expect(rangeSelect).toHaveValue('7D'));

    await user.click(screen.getByRole('button', { name: 'Refresh' }));

    await waitFor(() => expect(refreshUsageMock).toHaveBeenCalledTimes(1));
    expect(getUsageOverviewMock).toHaveBeenLastCalledWith('7D', 'all', '7D');
  });
});
