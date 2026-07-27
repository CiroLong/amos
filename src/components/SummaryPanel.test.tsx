import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import SummaryPanel from './SummaryPanel';
import type { UsageOverview } from '../types';

const overview: UsageOverview = {
  generated_at: '2026-07-20T12:00:00Z',
  range: '7D',
  overall: {
    today: {
      tokens: 125_000,
      estimated_cost_microusd: 1_250_000,
    },
    seven_days: {
      tokens: 900_000,
      estimated_cost_microusd: 9_500_000,
    },
    all_time: {
      tokens: 1_200_000,
      estimated_cost_microusd: 12_000_000,
    },
    top_models: [
      {
        model: 'gpt-5-codex',
        tokens: 820_000,
        estimated_cost_microusd: 8_200_000,
      },
    ],
  },
  today: {
    tokens: 125_000,
    estimated_cost_microusd: 1_250_000,
  },
  seven_days: {
    tokens: 900_000,
    estimated_cost_microusd: 9_500_000,
  },
  all_time: {
    tokens: 1_200_000,
    estimated_cost_microusd: 12_000_000,
  },
  trend: [
    '2026-07-14',
    '2026-07-15',
    '2026-07-16',
    '2026-07-17',
    '2026-07-18',
    '2026-07-19',
    '2026-07-20',
  ].map((date, index) => ({
    date,
    tokens: (index + 1) * 10_000,
    estimated_cost_microusd: (index + 1) * 100_000,
  })),
  top_models: [
    {
      model: 'gpt-5-codex',
      tokens: 820_000,
      estimated_cost_microusd: 8_200_000,
    },
  ],
  heatmap: {
    range: '1Y',
    days: [
      '2026-07-07',
      '2026-07-08',
      '2026-07-09',
      '2026-07-10',
      '2026-07-11',
      '2026-07-12',
      '2026-07-13',
      '2026-07-14',
      '2026-07-15',
      '2026-07-16',
      '2026-07-17',
      '2026-07-18',
      '2026-07-19',
      '2026-07-20',
    ].map((date, index) => {
      const active = index % 2 === 1;
      return {
        date,
        tokens: active ? (index + 1) * 10_000 : 0,
        estimated_cost_microusd: active ? (index + 1) * 100_000 : 0,
        top_model: active ? 'gpt-5-codex' : '',
        level: active ? Math.min(4, Math.floor(index / 3) + 1) : 0,
      };
    }),
  },
  price_unknown_models: [],
  status: {
    running: false,
    paused: false,
    last_success_at: '2026-07-20T11:58:00Z',
    last_error: '',
    sources: [
      {
        source: 'codex',
        state: 'ok',
        last_error: '',
      },
    ],
  },
};

describe('SummaryPanel', () => {
  it('shows the normal usage overview', () => {
    render(
      <SummaryPanel
        overview={overview}
        loading={false}
        error=""
        onRefresh={vi.fn()}
      />,
    );

    expect(screen.getByLabelText('Amos usage overview')).toHaveClass(
      'menubar-panel',
    );
    expect(screen.getByText('Amos')).toBeInTheDocument();
    expect(screen.getByText('Today')).toBeInTheDocument();
    expect(screen.getAllByText('125K').length).toBeGreaterThan(0);
    expect(screen.getByText('7 Days')).toBeInTheDocument();
    expect(screen.getAllByText('900K').length).toBeGreaterThan(0);
    expect(screen.getAllByText('gpt-5-codex').length).toBeGreaterThan(0);
  });

  it('shows an empty state and keeps refresh clickable', async () => {
    const onRefresh = vi.fn();
    const user = userEvent.setup();
    render(
      <SummaryPanel
        overview={null}
        loading={false}
        error=""
        onRefresh={onRefresh}
      />,
    );

    expect(screen.getByText('Waiting for first scan')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: /refresh/i }));
    expect(onRefresh).toHaveBeenCalledTimes(1);
  });

  it('shows a command error while preserving the old overview', () => {
    render(
      <SummaryPanel
        overview={overview}
        loading={false}
        error="Refresh failed"
        onRefresh={vi.fn()}
      />,
    );

    expect(screen.getByText('Refresh failed')).toBeInTheDocument();
    expect(screen.getAllByText('125K').length).toBeGreaterThan(0);
    expect(screen.getAllByText('gpt-5-codex').length).toBeGreaterThan(0);
  });

  it('renders the compact token strip and aggregate summary', () => {
    render(
      <SummaryPanel
        overview={overview}
        loading={false}
        error=""
        onRefresh={vi.fn()}
      />,
    );

    const strip = screen.getByTestId('tokens-strip');
    expect(strip).toHaveClass('tokens-strip');
    expect(within(strip).getByText('今日')).toBeInTheDocument();
    expect(within(strip).getByText('7 天')).toBeInTheDocument();
    expect(within(strip).getByText('全部')).toBeInTheDocument();
    expect(within(strip).getByText('1.2M')).toBeInTheDocument();
    expect(within(strip).getByText('$12.00')).toBeInTheDocument();

    const summary = screen.getByTestId('aggregate-summary');
    expect(summary).toHaveClass('aggregate-summary', 'menubar-summary');
    expect(within(summary).getByText('今日 tokens · $1.25')).toBeInTheDocument();
    expect(within(summary).getByText('Top model · 7D · 820K')).toBeInTheDocument();
  });

  it('keeps the top summaries on all-tool totals when a source is selected', () => {
    const claudeOverview: UsageOverview = {
      ...overview,
      today: { tokens: 10_000, estimated_cost_microusd: 100_000 },
      seven_days: { tokens: 70_000, estimated_cost_microusd: 700_000 },
      all_time: { tokens: 100_000, estimated_cost_microusd: 1_000_000 },
      top_models: [
        {
          model: 'claude-sonnet-4-6',
          tokens: 60_000,
          estimated_cost_microusd: 600_000,
        },
      ],
    };
    render(
      <SummaryPanel
        overview={claudeOverview}
        loading={false}
        error=""
        onRefresh={vi.fn()}
        sourceFilter="claude-code"
      />,
    );

    const strip = screen.getByTestId('tokens-strip');
    expect(within(strip).getByText('125K')).toBeInTheDocument();
    expect(within(strip).getByText('900K')).toBeInTheDocument();
    expect(within(strip).getByText('1.2M')).toBeInTheDocument();

    const aggregate = screen.getByTestId('aggregate-summary');
    expect(within(aggregate).getByText('125K')).toBeInTheDocument();
    expect(within(aggregate).getByText('gpt-5-codex')).toBeInTheDocument();

    const sourceCard = screen.getByTestId('claude-code-tool-card');
    expect(sourceCard).toHaveTextContent('10K');
    expect(sourceCard).toHaveTextContent('70K');
    expect(sourceCard).toHaveTextContent('claude-sonnet-4-6');
  });

  it('keeps usage details inside a scrollable panel body', () => {
    render(
      <SummaryPanel
        overview={overview}
        loading={false}
        error=""
        onRefresh={vi.fn()}
      />,
    );

    const body = screen.getByTestId('usage-panel-body');
    expect(body).toHaveClass('panel-body', 'menubar-body');
    expect(body).toHaveAttribute('data-scrollable', 'true');
    expect(body).toContainElement(screen.getByText('Activity').closest('section'));
    expect(screen.queryByText('Trend')).not.toBeInTheDocument();
    expect(body).toContainElement(screen.getByText('Top Models').closest('section'));
  });

  it('renders the compact activity heatmap in place of the trend chart', () => {
    render(
      <SummaryPanel
        overview={overview}
        loading={false}
        error=""
        onRefresh={vi.fn()}
      />,
    );

    const activity = screen.getByLabelText('Activity heatmap');
    expect(activity).toHaveClass('home-heatmap');
    expect(within(activity).getByText('Activity')).toBeInTheDocument();
    expect(within(activity).getByText('7 个活跃日 · 1Y')).toBeInTheDocument();
    expect(within(activity).getByText('Less')).toBeInTheDocument();
    expect(within(activity).getByText('More')).toBeInTheDocument();
    expect(activity.querySelector('.trend-bars')).toBeNull();

    const cells = activity.querySelectorAll('.heatmap-cell[role="listitem"]');
    expect(cells).toHaveLength(overview.heatmap.days.length);
    expect(cells[cells.length - 1]).toHaveAttribute('data-date', '2026-07-20');
    expect(cells[cells.length - 1]).toHaveAttribute('data-level', '4');
    expect(cells[cells.length - 1]).toHaveAttribute(
      'title',
      '2026-07-20 · 140K tokens · model gpt-5-codex · $1.40',
    );
  });

  it('offers compact heatmap ranges and reports range changes', async () => {
    const onHeatmapRangeChange = vi.fn();
    const user = userEvent.setup();
    render(
      <SummaryPanel
        overview={overview}
        loading={false}
        error=""
        onRefresh={vi.fn()}
        heatmapRange="1Y"
        onHeatmapRangeChange={onHeatmapRangeChange}
      />,
    );

    const rangeSelect = screen.getByRole('combobox', {
      name: 'Heatmap time range',
    });
    expect(rangeSelect).toHaveClass('heatmap-range-select');
    expect(within(rangeSelect).getAllByRole('option').map((option) => option.textContent))
      .toEqual(['7D', '3M', '1Y']);

    await user.selectOptions(rangeSelect, '3M');
    expect(onHeatmapRangeChange).toHaveBeenCalledWith('3M');
  });

  it('disables heatmap range changes while data is loading', () => {
    render(
      <SummaryPanel
        overview={overview}
        loading
        error=""
        onRefresh={vi.fn()}
        heatmapRange="1Y"
        onHeatmapRangeChange={vi.fn()}
      />,
    );

    expect(
      screen.getByRole('combobox', { name: 'Heatmap time range' }),
    ).toBeDisabled();
  });

  it('shows day details in a tooltip when hovering or focusing a heatmap day', async () => {
    const user = userEvent.setup();
    render(
      <SummaryPanel
        overview={overview}
        loading={false}
        error=""
        onRefresh={vi.fn()}
      />,
    );

    const activity = screen.getByLabelText('Activity heatmap');
    const latestCell = activity.querySelector<HTMLElement>(
      '.heatmap-cell[role="listitem"][data-date="2026-07-20"]',
    );
    expect(latestCell).not.toBeNull();

    expect(within(activity).queryByRole('tooltip')).not.toBeInTheDocument();
    await user.hover(latestCell as HTMLElement);
    expect(within(activity).getByRole('tooltip')).toHaveTextContent(
      '2026-07-20 · 140K tokens · model gpt-5-codex · $1.40',
    );

    await user.unhover(latestCell as HTMLElement);
    expect(within(activity).queryByRole('tooltip')).not.toBeInTheDocument();

    fireEvent.focus(latestCell as HTMLElement);
    expect(within(activity).getByRole('tooltip')).toHaveTextContent(
      '2026-07-20 · 140K tokens · model gpt-5-codex · $1.40',
    );

    fireEvent.blur(latestCell as HTMLElement);
    expect(within(activity).queryByRole('tooltip')).not.toBeInTheDocument();
  });

  it('scrolls the activity heatmap to the latest day on first render', async () => {
    const scrollValues: number[] = [];
    const originalScrollWidth = Object.getOwnPropertyDescriptor(
      HTMLElement.prototype,
      'scrollWidth',
    );
    const originalClientWidth = Object.getOwnPropertyDescriptor(
      HTMLElement.prototype,
      'clientWidth',
    );
    const originalScrollLeft = Object.getOwnPropertyDescriptor(
      HTMLElement.prototype,
      'scrollLeft',
    );

    Object.defineProperty(HTMLElement.prototype, 'scrollWidth', {
      configurable: true,
      get() {
        return this.classList?.contains('heatmap-grid-wrap') ? 640 : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, 'clientWidth', {
      configurable: true,
      get() {
        return this.classList?.contains('heatmap-grid-wrap') ? 220 : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, 'scrollLeft', {
      configurable: true,
      get() {
        return 0;
      },
      set(value: number) {
        if (this.classList?.contains('heatmap-grid-wrap')) {
          scrollValues.push(value);
        }
      },
    });

    try {
      render(
        <SummaryPanel
          overview={overview}
          loading={false}
          error=""
          onRefresh={vi.fn()}
        />,
      );

      await waitFor(() => expect(scrollValues).toContain(640));
    } finally {
      restoreHTMLElementDescriptor('scrollWidth', originalScrollWidth);
      restoreHTMLElementDescriptor('clientWidth', originalClientWidth);
      restoreHTMLElementDescriptor('scrollLeft', originalScrollLeft);
    }
  });

  it('renders the selected source card and exposes supported source tabs', async () => {
    const onSourceFilterChange = vi.fn();
    const user = userEvent.setup();
    const { rerender } = render(
      <SummaryPanel
        overview={overview}
        loading={false}
        error=""
        onRefresh={vi.fn()}
        sourceFilter="codex"
        onSourceFilterChange={onSourceFilterChange}
      />,
    );

    const codexCard = screen.getByTestId('codex-tool-card');
    expect(codexCard).toHaveClass('provider-card');
    expect(codexCard).toHaveAttribute('data-tool-provider', 'codex');
    expect(within(codexCard).getByText('Codex')).toHaveClass('provider-name');
    expect(
      codexCard.querySelector('.provider-header'),
    ).not.toBeNull();
    expect(codexCard.querySelector('.provider-body')).not.toBeNull();
    expect(codexCard).toHaveTextContent('Ready');
    expect(codexCard).toHaveTextContent('125K');
    expect(codexCard).toHaveTextContent('900K');
    expect(codexCard).toHaveTextContent('gpt-5-codex');

    const tabs = screen.getByRole('tablist', { name: 'Usage tools' });
    expect(tabs).toHaveClass('tool-tabs');
    expect(screen.getByRole('tab', { name: 'Codex' })).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('tab', { name: 'Claude Code' })).toBeEnabled();
    expect(screen.getByRole('tab', { name: 'Kimi Code' })).toBeEnabled();

    await user.click(screen.getByRole('tab', { name: 'Claude Code' }));
    expect(onSourceFilterChange).toHaveBeenCalledWith('claude-code');

    rerender(
      <SummaryPanel
        overview={overview}
        loading={false}
        error=""
        onRefresh={vi.fn()}
        sourceFilter="claude-code"
        onSourceFilterChange={onSourceFilterChange}
      />,
    );
    const claudeCard = screen.getByTestId('claude-code-tool-card');
    expect(claudeCard).toHaveAttribute('data-tool-provider', 'claude-code');
    expect(within(claudeCard).getByText('Claude Code')).toHaveClass('provider-name');
    expect(claudeCard).toHaveTextContent('Claude Code local sessions');
    expect(screen.getByRole('tab', { name: 'Claude Code' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
  });

  it('shows only the selected source scan error', () => {
    const sourceErrorOverview: UsageOverview = {
      ...overview,
      status: {
        ...overview.status,
        last_error: 'Claude parse failed',
        sources: [
          { source: 'codex', state: 'ok', last_error: '' },
          {
            source: 'claude-code',
            state: 'error',
            last_error: 'Claude parse failed',
          },
          {
            source: 'kimi-code',
            state: 'error',
            last_error: 'Kimi parse failed',
          },
        ],
      },
    };
    render(
      <SummaryPanel
        overview={sourceErrorOverview}
        loading={false}
        error=""
        onRefresh={vi.fn()}
        sourceFilter="claude-code"
      />,
    );

    expect(screen.getByTestId('claude-code-tool-card')).toHaveTextContent('Error');
    expect(screen.getByText('Claude parse failed')).toBeInTheDocument();
    expect(screen.queryByText('Kimi parse failed')).not.toBeInTheDocument();
  });
});

function restoreHTMLElementDescriptor(
  name: 'scrollWidth' | 'clientWidth' | 'scrollLeft',
  descriptor: PropertyDescriptor | undefined,
) {
  if (descriptor) {
    Object.defineProperty(HTMLElement.prototype, name, descriptor);
    return;
  }
  delete (HTMLElement.prototype as Record<string, unknown>)[name];
}
