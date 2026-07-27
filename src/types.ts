export interface UsageSummary {
  tokens: number;
  estimated_cost_microusd: number;
}

export interface TrendPoint {
  date: string;
  tokens: number;
  estimated_cost_microusd: number;
}

export interface ModelSummary {
  model: string;
  tokens: number;
  estimated_cost_microusd: number;
}

export interface HeatmapDay {
  date: string;
  tokens: number;
  estimated_cost_microusd: number;
  top_model?: string;
  level: number;
}

export type HeatmapRange = '7D' | '3M' | '1Y';

export interface ActivityHeatmap {
  range: HeatmapRange;
  days: HeatmapDay[];
}

export interface SourceScanStatus {
  source: string;
  state: string;
  last_error: string;
}

export interface ScanStatus {
  running: boolean;
  paused: boolean;
  last_success_at: string | null;
  last_error: string;
  sources: SourceScanStatus[];
}

export interface UsageOverview {
  generated_at: string;
  range: string;
  today: UsageSummary;
  seven_days: UsageSummary;
  all_time: UsageSummary;
  trend: TrendPoint[];
  heatmap: ActivityHeatmap;
  top_models: ModelSummary[];
  price_unknown_models: string[];
  status: ScanStatus;
}
