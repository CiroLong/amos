use chrono::Utc;

use crate::analytics::{Analytics, HeatmapRange, UsageOverview, UsageRange};
use crate::scanner::ScanStatus;
use crate::state::AppState;

#[tauri::command]
pub fn get_usage_overview(
    state: tauri::State<'_, AppState>,
    range: String,
    heatmap_range: String,
    source_filter: String,
) -> Result<UsageOverview, String> {
    let range = parse_usage_range(&range);
    let heatmap_range = parse_heatmap_range(&heatmap_range);
    let status = state.scanner.status();
    let storage = state
        .storage
        .lock()
        .map_err(|_| "storage lock poisoned".to_string())?;
    Analytics::usage_overview(
        &storage,
        range,
        heatmap_range,
        &source_filter,
        status,
        Utc::now(),
    )
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn refresh_usage(state: tauri::State<'_, AppState>) -> Result<ScanStatus, String> {
    state.scanner.scan_once().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn get_scan_status(state: tauri::State<'_, AppState>) -> Result<ScanStatus, String> {
    Ok(state.scanner.status())
}

#[tauri::command]
pub fn set_collection_paused(
    state: tauri::State<'_, AppState>,
    paused: bool,
) -> Result<ScanStatus, String> {
    state.scanner.set_paused(paused);
    Ok(state.scanner.status())
}

#[tauri::command]
pub fn clear_usage_data(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state
        .storage
        .lock()
        .map_err(|_| "storage lock poisoned".to_string())?
        .clear_usage_data()
        .map_err(|err| err.to_string())
}

pub fn parse_usage_range(raw: &str) -> UsageRange {
    match raw {
        "1D" => UsageRange::OneDay,
        "7D" => UsageRange::SevenDays,
        _ => UsageRange::SevenDays,
    }
}

pub fn parse_heatmap_range(raw: &str) -> HeatmapRange {
    match raw {
        "7D" => HeatmapRange::SevenDays,
        "3M" => HeatmapRange::ThreeMonths,
        "1Y" => HeatmapRange::OneYear,
        _ => HeatmapRange::OneYear,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_usage_range_accepts_known_ranges_and_defaults_to_seven_days() {
        assert_eq!(parse_usage_range("1D"), UsageRange::OneDay);
        assert_eq!(parse_usage_range("7D"), UsageRange::SevenDays);
        assert_eq!(parse_usage_range("unexpected"), UsageRange::SevenDays);
    }

    #[test]
    fn parse_heatmap_range_accepts_known_ranges_and_defaults_to_one_year() {
        assert_eq!(parse_heatmap_range("7D"), HeatmapRange::SevenDays);
        assert_eq!(parse_heatmap_range("3M"), HeatmapRange::ThreeMonths);
        assert_eq!(parse_heatmap_range("1Y"), HeatmapRange::OneYear);
        assert_eq!(parse_heatmap_range("unexpected"), HeatmapRange::OneYear);
    }
}
