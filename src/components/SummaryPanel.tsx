import {
  AlertTriangle,
  Code2,
  Database,
  Moon,
  RefreshCw,
  TerminalSquare,
} from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';

import type { HeatmapRange, UsageOverview, UsageSource } from '../types';

interface SummaryPanelProps {
  overview: UsageOverview | null;
  loading: boolean;
  error: string;
  onRefresh: () => void;
  heatmapRange?: HeatmapRange;
  onHeatmapRangeChange?: (range: HeatmapRange) => void;
  sourceFilter?: UsageSource;
  onSourceFilterChange?: (source: UsageSource) => void;
}

export default function SummaryPanel({
  overview,
  loading,
  error,
  onRefresh,
  heatmapRange,
  onHeatmapRangeChange,
  sourceFilter = 'codex',
  onSourceFilterChange,
}: SummaryPanelProps) {
  const status = overview?.status;
  const sourceStatus = status?.sources.find((source) => source.source === sourceFilter);
  const statusText = statusLabel(status, loading, sourceFilter);
  const warnings = [
    error,
    sourceStatus?.last_error,
    overview?.price_unknown_models.length
      ? `Price missing: ${overview.price_unknown_models.join(', ')}`
      : '',
  ].filter(Boolean);

  return (
    <section className="summary-panel menubar-panel" aria-label="Amos usage overview">
      <header className="panel-header menubar-header">
        <div className="brand">
          <span className="logo" aria-hidden="true" />
          <div className="brand-text">
            <h1 className="menubar-title">Amos</h1>
            <p className="menubar-subtitle">{statusText}</p>
          </div>
        </div>
        {overview ? (
          <button
            className={`icon-button icon-btn${loading ? ' is-loading' : ''}`}
            type="button"
            onClick={onRefresh}
            disabled={loading}
            aria-label="Refresh"
            title="Refresh"
          >
            <RefreshCw size={17} aria-hidden="true" />
          </button>
        ) : null}
      </header>

      <div
        className="panel-body menubar-body"
        data-testid="usage-panel-body"
        data-scrollable="true"
      >
        {warnings.length > 0 ? (
          <div className="warning-stack" role="status">
            {warnings.map((message) => (
              <p className="warning-line" key={message}>
                <AlertTriangle size={14} aria-hidden="true" />
                <span>{message}</span>
              </p>
            ))}
          </div>
        ) : null}

        {overview ? (
          <>
            <TokenStrip overview={overview} />
            <AggregateSummary overview={overview} />
            <SourceUsageCard
              overview={overview}
              source={sourceFilter}
              statusText={statusText}
            />
            <ToolTabs
              activeSource={sourceFilter}
              loading={loading}
              onSourceChange={onSourceFilterChange}
            />
            <ActivityHeatmap
              overview={overview}
              range={heatmapRange ?? overview.heatmap.range}
              loading={loading}
              onRangeChange={onHeatmapRangeChange}
            />

            <section className="models-section" aria-label="Top models">
              <div className="section-heading">
                <span>Top Models</span>
                <span>tokens</span>
              </div>
              <div className="model-list">
                {overview.top_models.slice(0, 3).map((model) => (
                  <div className="model-row" key={model.model}>
                    <span className="model-name" title={model.model}>
                      {model.model}
                    </span>
                    <span className="model-tokens">{formatTokens(model.tokens)}</span>
                  </div>
                ))}
                {overview.top_models.length === 0 ? (
                  <p className="quiet-line">No model usage yet</p>
                ) : null}
              </div>
            </section>
          </>
        ) : (
          <div className="empty-state">
            <Database size={24} aria-hidden="true" />
            <p>Waiting for first scan</p>
            <button type="button" onClick={onRefresh} disabled={loading}>
              Refresh
            </button>
          </div>
        )}
      </div>

      <footer className="panel-footer menubar-footer">
        <span>Source {SOURCE_DETAILS[sourceFilter].name}</span>
        <span>Last sync {formatSyncTime(status?.last_success_at)}</span>
      </footer>
    </section>
  );
}

function ActivityHeatmap({
  overview,
  range,
  loading,
  onRangeChange,
}: {
  overview: UsageOverview;
  range: HeatmapRange;
  loading: boolean;
  onRangeChange?: (range: HeatmapRange) => void;
}) {
  const days = overview.heatmap.days;
  const activeDays = days.filter((day) => day.tokens > 0).length;
  const firstDate = parseHeatmapDate(days[0]?.date);
  const leading = firstDate ? firstDate.getDay() : 0;
  const gridWrapRef = useRef<HTMLDivElement | null>(null);
  const [activeTooltip, setActiveTooltip] = useState('');

  useEffect(() => {
    const wrap = gridWrapRef.current;
    if (!wrap) {
      return;
    }
    wrap.scrollLeft = wrap.scrollWidth;
  }, [days.length, days[days.length - 1]?.date]);

  return (
    <section className="home-heatmap" aria-label="Activity heatmap">
      <div className="heatmap-header">
        <div>
          <div className="heatmap-title">Activity</div>
          <div className="heatmap-subtitle">
            {loading && range !== overview.heatmap.range
              ? `加载中 · ${range}`
              : `${activeDays > 0 ? `${activeDays} 个活跃日` : '暂无用量'} · ${range}`}
          </div>
        </div>
        <select
          className="heatmap-range-select"
          aria-label="Heatmap time range"
          value={range}
          disabled={loading}
          onChange={(event) => onRangeChange?.(event.target.value as HeatmapRange)}
        >
          <option value="7D">7D</option>
          <option value="3M">3M</option>
          <option value="1Y">1Y</option>
        </select>
      </div>

      {days.length > 0 ? (
        <>
          <div className="heatmap-grid-wrap" ref={gridWrapRef}>
            <div className="heatmap-grid" role="list">
              {Array.from({ length: leading }).map((_, index) => (
                <span
                  className="heatmap-cell is-placeholder"
                  aria-hidden="true"
                  key={`placeholder-${index}`}
                />
              ))}
              {days.map((day) => {
                const tooltip = heatmapTooltipText(day);
                const level = Math.max(0, Math.min(4, day.level || 0));
                return (
                  <span
                    className="heatmap-cell"
                    role="listitem"
                    tabIndex={0}
                    title={tooltip}
                    aria-label={tooltip}
                    data-level={String(level)}
                    data-date={day.date}
                    onMouseEnter={() => setActiveTooltip(tooltip)}
                    onMouseLeave={() => setActiveTooltip('')}
                    onFocus={() => setActiveTooltip(tooltip)}
                    onBlur={() => setActiveTooltip('')}
                    key={day.date}
                  />
                );
              })}
            </div>
          </div>
          {activeTooltip ? (
            <div className="heatmap-tooltip" role="tooltip">
              {activeTooltip}
            </div>
          ) : null}
          <div className="heatmap-legend" aria-hidden="true">
            <span>Less</span>
            {[0, 1, 2, 3, 4].map((level) => (
              <span className="heatmap-legend-cell" data-level={String(level)} key={level} />
            ))}
            <span>More</span>
          </div>
        </>
      ) : (
        <div className="heatmap-empty">Daily usage data is not available yet.</div>
      )}
    </section>
  );
}

function TokenStrip({ overview }: { overview: UsageOverview }) {
  return (
    <div className="tokens-strip" data-testid="tokens-strip" aria-label="Token summary">
      <TokenCell label="今日" summary={overview.overall.today} />
      <TokenCell label="7 天" summary={overview.overall.seven_days} />
      <TokenCell label="全部" summary={overview.overall.all_time} />
    </div>
  );
}

function TokenCell({
  label,
  summary,
}: {
  label: string;
  summary: UsageOverview['today'];
}) {
  return (
    <div className="tokens-cell">
      <span className="tokens-cell-label">{label}</span>
      <span className="tokens-cell-value">{formatTokens(summary.tokens)}</span>
      <span className="tokens-cell-cost">{formatCost(summary.estimated_cost_microusd)}</span>
    </div>
  );
}

function AggregateSummary({ overview }: { overview: UsageOverview }) {
  const primary = primaryTokenSummary(overview.overall);
  const topModel = overview.overall.top_models[0];

  return (
    <section
      className="aggregate-summary menubar-summary"
      data-testid="aggregate-summary"
      aria-label="Usage highlights"
    >
      <article className="aggregate-card">
        <strong className="aggregate-value">{primary.headline}</strong>
        <span className="aggregate-label">{primary.label}</span>
      </article>
      <article
        className="aggregate-stats is-top-model"
        title={topModel ? `${topModel.model} · ${overview.range} · ${formatTokens(topModel.tokens)}` : 'Top model unavailable'}
      >
        <strong className="aggregate-model-value" title={topModel?.model}>
          {topModel?.model ?? '-'}
        </strong>
        <span className="aggregate-model-meta">
          {topModel
            ? `Top model · ${overview.range} · ${formatTokens(topModel.tokens)}`
            : `Top model · ${overview.range}`}
        </span>
      </article>
    </section>
  );
}

function primaryTokenSummary(overall: UsageOverview['overall']) {
  if (overall.today.tokens > 0) {
    return {
      headline: formatTokens(overall.today.tokens),
      label: `今日 tokens · ${formatCost(overall.today.estimated_cost_microusd)}`,
    };
  }
  if (overall.seven_days.tokens > 0) {
    return {
      headline: formatTokens(overall.seven_days.tokens),
      label: `7 天 tokens · ${formatCost(overall.seven_days.estimated_cost_microusd)}`,
    };
  }
  return {
    headline: formatTokens(overall.all_time.tokens),
    label: `全部 tokens · ${formatCost(overall.all_time.estimated_cost_microusd)}`,
  };
}

const SOURCE_DETAILS: Record<
  UsageSource,
  { name: string; meta: string; testId: string }
> = {
  codex: {
    name: 'Codex',
    meta: 'Codex Desktop / CLI',
    testId: 'codex-tool-card',
  },
  'claude-code': {
    name: 'Claude Code',
    meta: 'Claude Code local sessions',
    testId: 'claude-code-tool-card',
  },
  'kimi-code': {
    name: 'Kimi Code',
    meta: 'Kimi CLI / Kimi Code',
    testId: 'kimi-code-tool-card',
  },
};

function SourceUsageCard({
  overview,
  source,
  statusText,
}: {
  overview: UsageOverview;
  source: UsageSource;
  statusText: string;
}) {
  const topModel = overview.top_models[0];
  const details = SOURCE_DETAILS[source];

  return (
    <article
      className={`tool-card provider-card ${providerStatusClass(statusText)}`}
      data-testid={details.testId}
      data-tool-provider={source}
      aria-label={`${details.name} usage`}
    >
      <header className="tool-card-header provider-header">
        <div className="provider-title-block">
          <div className="provider-name-row">
            <span className="tool-status-dot provider-status-dot" aria-hidden="true" />
            <h2 className="provider-name">{details.name}</h2>
          </div>
          <div>
            <p className="provider-meta">{details.meta}</p>
          </div>
        </div>
        <div className="provider-header-right">
          <span className="tool-status-pill provider-status-pill">{statusText}</span>
        </div>
      </header>

      <div className="provider-body">
        <p className="provider-detail">
          今日 {formatTokens(overview.today.tokens)} · 7 天 {formatTokens(overview.seven_days.tokens)}
        </p>

        <div className="tool-metric-grid">
          <div className="tool-metric">
            <span>Today</span>
            <strong>{formatTokens(overview.today.tokens)}</strong>
            <small>{formatCost(overview.today.estimated_cost_microusd)}</small>
          </div>
          <div className="tool-metric">
            <span>7 Days</span>
            <strong>{formatTokens(overview.seven_days.tokens)}</strong>
            <small>{formatCost(overview.seven_days.estimated_cost_microusd)}</small>
          </div>
        </div>

        <div className="tool-model-summary">
          <span>Top model</span>
          {topModel ? (
            <>
              <strong title={topModel.model}>{topModel.model}</strong>
              <em>{formatTokens(topModel.tokens)}</em>
            </>
          ) : (
            <strong>No model usage yet</strong>
          )}
        </div>
      </div>
    </article>
  );
}

function ToolTabs({
  activeSource,
  loading,
  onSourceChange,
}: {
  activeSource: UsageSource;
  loading: boolean;
  onSourceChange?: (source: UsageSource) => void;
}) {
  const tab = (
    source: UsageSource,
    label: string,
    icon: ReactNode,
  ) => (
    <button
      className={`tool-tab${activeSource === source ? ' is-active' : ''}`}
      type="button"
      role="tab"
      aria-selected={activeSource === source}
      disabled={loading}
      onClick={() => onSourceChange?.(source)}
    >
      {icon}
      <span>{label}</span>
    </button>
  );

  return (
    <div className="tool-tabs" role="tablist" aria-label="Usage tools">
      {tab('codex', 'Codex', <TerminalSquare size={14} aria-hidden="true" />)}
      {tab('claude-code', 'Claude Code', <Code2 size={14} aria-hidden="true" />)}
      {tab('kimi-code', 'Kimi Code', <Moon size={14} aria-hidden="true" />)}
    </div>
  );
}

function statusLabel(
  status: UsageOverview['status'] | undefined,
  loading: boolean,
  sourceFilter: UsageSource,
): string {
  if (loading || status?.running) {
    return 'Scanning';
  }
  if (status?.paused) {
    return 'Paused';
  }
  const sourceState = status?.sources.find(
    (source) => source.source === sourceFilter,
  )?.state;
  if (sourceState === 'ok') {
    return 'Ready';
  }
  if (sourceState === 'missing') {
    return `No ${SOURCE_DETAILS[sourceFilter].name} data`;
  }
  if (sourceState === 'error') {
    return 'Error';
  }
  return 'Idle';
}

function providerStatusClass(statusText: string): string {
  if (statusText === 'Ready') {
    return 'status-healthy';
  }
  if (statusText === 'Scanning') {
    return 'status-warning';
  }
  if (statusText.startsWith('No ') && statusText.endsWith(' data')) {
    return 'status-error';
  }
  if (statusText === 'Error') {
    return 'status-error';
  }
  return 'status-muted';
}

function formatTokens(tokens: number): string {
  if (tokens >= 1_000_000) {
    return `${formatCompact(tokens / 1_000_000)}M`;
  }
  if (tokens >= 1_000) {
    return `${formatCompact(tokens / 1_000)}K`;
  }
  return String(tokens);
}

function formatCompact(value: number): string {
  return value >= 10 || Number.isInteger(value) ? String(Math.round(value)) : value.toFixed(1);
}

function formatCost(microusd: number): string {
  return (microusd / 1_000_000).toLocaleString('en-US', {
    style: 'currency',
    currency: 'USD',
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
}

function parseHeatmapDate(date: string | undefined): Date | null {
  if (!date) {
    return null;
  }
  const [year, month, day] = date.split('-').map(Number);
  if (!year || !month || !day) {
    return null;
  }
  return new Date(year, month - 1, day);
}

function heatmapTooltipText(day: UsageOverview['heatmap']['days'][number]): string {
  const model = day.top_model?.trim() || '-';
  return [
    day.date,
    `${formatTokens(day.tokens)} tokens`,
    `model ${model}`,
    formatCost(day.estimated_cost_microusd),
  ].join(' · ');
}

function formatSyncTime(value: string | null | undefined): string {
  if (!value) {
    return 'never';
  }
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return 'unknown';
  }
  return date.toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
  });
}
