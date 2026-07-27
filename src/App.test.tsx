import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import App from './App';
import { getUsageOverview, refreshUsage } from './lib/tauriApi';
import type {
  HeatmapRange,
  SourceFilter,
  UsageOverview,
} from './types';

vi.mock('./lib/tauriApi', () => ({
  getUsageOverview: vi.fn(),
  refreshUsage: vi.fn(),
}));

const getUsageOverviewMock = vi.mocked(getUsageOverview);
const refreshUsageMock = vi.mocked(refreshUsage);

function overview(
  range: HeatmapRange,
  source: SourceFilter = 'codex',
): UsageOverview {
  const topModel = {
    codex: 'gpt-5-codex',
    'claude-code': 'claude-sonnet-4-6',
    'kimi-code': 'kimi-code/kimi-for-coding',
    all: 'gpt-5-codex',
  }[source];
  return {
    generated_at: '2026-07-20T12:00:00Z',
    range: '7D',
    overall: {
      today: { tokens: 600, estimated_cost_microusd: 6_000 },
      seven_days: { tokens: 4_200, estimated_cost_microusd: 42_000 },
      all_time: { tokens: 10_000, estimated_cost_microusd: 100_000 },
      top_models: [
        {
          model: 'gpt-5-codex',
          tokens: 2_000,
          estimated_cost_microusd: 20_000,
        },
      ],
    },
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
          top_model: topModel,
          level: 4,
        },
      ],
    },
    top_models: [
      {
        model: topModel,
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
      sources: [
        { source: 'codex', state: 'ok', last_error: '' },
        { source: 'claude-code', state: 'ok', last_error: '' },
        { source: 'kimi-code', state: 'ok', last_error: '' },
      ],
    },
  };
}

describe('App heatmap range', () => {
  beforeEach(() => {
    getUsageOverviewMock.mockReset();
    refreshUsageMock.mockReset();
    getUsageOverviewMock.mockImplementation(async (_range, source, heatmapRange) =>
      overview(heatmapRange ?? '1Y', source ?? 'all'),
    );
  });

  it('loads one year initially and reloads backend data for a selected range', async () => {
    const user = userEvent.setup();
    render(<App />);

    const rangeSelect = await screen.findByRole('combobox', {
      name: 'Heatmap time range',
    });
    expect(getUsageOverviewMock).toHaveBeenCalledWith('7D', 'codex', '1Y');
    expect(rangeSelect).toHaveValue('1Y');

    await user.selectOptions(rangeSelect, '3M');

    await waitFor(() =>
      expect(getUsageOverviewMock).toHaveBeenLastCalledWith('7D', 'codex', '3M'),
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
    expect(getUsageOverviewMock).toHaveBeenLastCalledWith('7D', 'codex', '7D');
  });

  it('loads source-specific overview data when switching tools', async () => {
    const user = userEvent.setup();
    render(<App />);

    const claudeTab = await screen.findByRole('tab', { name: 'Claude Code' });
    await user.click(claudeTab);

    await waitFor(() =>
      expect(getUsageOverviewMock).toHaveBeenLastCalledWith(
        '7D',
        'claude-code',
        '1Y',
      ),
    );
    const claudeCard = await screen.findByTestId('claude-code-tool-card');
    expect(claudeCard).toHaveTextContent('claude-sonnet-4-6');

    await user.click(screen.getByRole('tab', { name: 'Kimi Code' }));
    await waitFor(() =>
      expect(getUsageOverviewMock).toHaveBeenLastCalledWith(
        '7D',
        'kimi-code',
        '1Y',
      ),
    );
    expect(await screen.findByTestId('kimi-code-tool-card')).toHaveTextContent(
      'kimi-code/kimi-for-coding',
    );
  });
});
