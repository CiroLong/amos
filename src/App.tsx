import { useCallback, useEffect, useRef, useState } from 'react';

import SummaryPanel from './components/SummaryPanel';
import { getUsageOverview, refreshUsage } from './lib/tauriApi';
import type { HeatmapRange, UsageOverview, UsageSource } from './types';

export default function App() {
  const [overview, setOverview] = useState<UsageOverview | null>(null);
  const [heatmapRange, setHeatmapRange] = useState<HeatmapRange>('1Y');
  const [sourceFilter, setSourceFilter] = useState<UsageSource>('codex');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const requestIdRef = useRef(0);
  const lastLoadedHeatmapRangeRef = useRef<HeatmapRange>('1Y');
  const lastLoadedSourceFilterRef = useRef<UsageSource>('codex');

  const loadOverview = useCallback(
    async (
      requestedHeatmapRange: HeatmapRange,
      requestedSourceFilter: UsageSource,
    ) => {
      const requestId = ++requestIdRef.current;
      setLoading(true);
      try {
        const nextOverview = await getUsageOverview(
          '7D',
          requestedSourceFilter,
          requestedHeatmapRange,
        );
        if (requestId !== requestIdRef.current) {
          return;
        }
        setOverview(nextOverview);
        setHeatmapRange(nextOverview.heatmap.range);
        setSourceFilter(requestedSourceFilter);
        lastLoadedHeatmapRangeRef.current = nextOverview.heatmap.range;
        lastLoadedSourceFilterRef.current = requestedSourceFilter;
        setError('');
      } catch (err) {
        if (requestId !== requestIdRef.current) {
          return;
        }
        setHeatmapRange(lastLoadedHeatmapRangeRef.current);
        setSourceFilter(lastLoadedSourceFilterRef.current);
        setError(errorMessage(err));
      } finally {
        if (requestId === requestIdRef.current) {
          setLoading(false);
        }
      }
    },
    [],
  );

  useEffect(() => {
    void loadOverview('1Y', 'codex');
  }, [loadOverview]);

  const handleRefresh = useCallback(async () => {
    const requestId = ++requestIdRef.current;
    setLoading(true);
    try {
      await refreshUsage();
      const nextOverview = await getUsageOverview('7D', sourceFilter, heatmapRange);
      if (requestId !== requestIdRef.current) {
        return;
      }
      setOverview(nextOverview);
      setHeatmapRange(nextOverview.heatmap.range);
      lastLoadedHeatmapRangeRef.current = nextOverview.heatmap.range;
      setError('');
    } catch (err) {
      if (requestId !== requestIdRef.current) {
        return;
      }
      setError(errorMessage(err));
    } finally {
      if (requestId === requestIdRef.current) {
        setLoading(false);
      }
    }
  }, [heatmapRange, sourceFilter]);

  const handleHeatmapRangeChange = useCallback(
    (nextRange: HeatmapRange) => {
      setHeatmapRange(nextRange);
      void loadOverview(nextRange, sourceFilter);
    },
    [loadOverview, sourceFilter],
  );

  const handleSourceFilterChange = useCallback(
    (nextSource: UsageSource) => {
      setSourceFilter(nextSource);
      void loadOverview(heatmapRange, nextSource);
    },
    [heatmapRange, loadOverview],
  );

  return (
    <main className="app-shell">
      <SummaryPanel
        overview={overview}
        loading={loading}
        error={error}
        onRefresh={handleRefresh}
        heatmapRange={heatmapRange}
        onHeatmapRangeChange={handleHeatmapRangeChange}
        sourceFilter={sourceFilter}
        onSourceFilterChange={handleSourceFilterChange}
      />
    </main>
  );
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}
