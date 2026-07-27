import { invoke } from '@tauri-apps/api/core';
import type {
  HeatmapRange,
  ScanStatus,
  SourceFilter,
  UsageOverview,
} from '../types';

export function getUsageOverview(
  range = '7D',
  sourceFilter: SourceFilter = 'all',
  heatmapRange: HeatmapRange = '1Y',
): Promise<UsageOverview> {
  return invoke<UsageOverview>('get_usage_overview', {
    range,
    sourceFilter,
    heatmapRange,
  });
}

export function refreshUsage(): Promise<ScanStatus> {
  return invoke<ScanStatus>('refresh_usage');
}

export function getScanStatus(): Promise<ScanStatus> {
  return invoke<ScanStatus>('get_scan_status');
}

export function setCollectionPaused(paused: boolean): Promise<ScanStatus> {
  return invoke<ScanStatus>('set_collection_paused', { paused });
}

export function clearUsageData(): Promise<void> {
  return invoke<void>('clear_usage_data');
}
