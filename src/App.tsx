import { useCallback, useEffect, useRef, useState } from 'react';

import SummaryPanel from './components/SummaryPanel';
import { getUsageOverview, refreshUsage } from './lib/tauriApi';
import type { HeatmapRange, UsageOverview } from './types';

export default function App() {
  const [overview, setOverview] = useState<UsageOverview | null>(null);
  const [heatmapRange, setHeatmapRange] = useState<HeatmapRange>('1Y');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const requestIdRef = useRef(0);
  const lastLoadedHeatmapRangeRef = useRef<HeatmapRange>('1Y');

  const loadOverview = useCallback(async (requestedHeatmapRange: HeatmapRange) => {
    const requestId = ++requestIdRef.current;
    setLoading(true);
    try {
      const nextOverview = await getUsageOverview('7D', 'all', requestedHeatmapRange);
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
      setHeatmapRange(lastLoadedHeatmapRangeRef.current);
      setError(errorMessage(err));
    } finally {
      if (requestId === requestIdRef.current) {
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    void loadOverview('1Y');
  }, [loadOverview]);

  const handleRefresh = useCallback(async () => {
    const requestId = ++requestIdRef.current;
    setLoading(true);
    try {
      await refreshUsage();
      const nextOverview = await getUsageOverview('7D', 'all', heatmapRange);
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
  }, [heatmapRange]);

  const handleHeatmapRangeChange = useCallback(
    (nextRange: HeatmapRange) => {
      setHeatmapRange(nextRange);
      void loadOverview(nextRange);
    },
    [loadOverview],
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
        sourceFilter="all"
      />
    </main>
  );
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}
