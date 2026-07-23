import { useCallback, useEffect, useState } from 'react';

import SummaryPanel from './components/SummaryPanel';
import { getUsageOverview, refreshUsage } from './lib/tauriApi';
import type { UsageOverview } from './types';

export default function App() {
  const [overview, setOverview] = useState<UsageOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');

  const loadOverview = useCallback(async () => {
    setLoading(true);
    try {
      const nextOverview = await getUsageOverview('7D', 'all');
      setOverview(nextOverview);
      setError('');
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadOverview();
  }, [loadOverview]);

  const handleRefresh = useCallback(async () => {
    setLoading(true);
    try {
      await refreshUsage();
      const nextOverview = await getUsageOverview('7D', 'all');
      setOverview(nextOverview);
      setError('');
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  return (
    <main className="app-shell">
      <SummaryPanel
        overview={overview}
        loading={loading}
        error={error}
        onRefresh={handleRefresh}
        sourceFilter="all"
      />
    </main>
  );
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}
