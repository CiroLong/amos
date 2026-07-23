use chrono::Utc;

use crate::analytics::{Analytics, UsageOverview, UsageRange};
use crate::scanner::ScanStatus;
use crate::state::AppState;

#[tauri::command]
pub fn get_usage_overview(
    state: tauri::State<'_, AppState>,
    range: String,
    source_filter: String,
) -> Result<UsageOverview, String> {
    let range = parse_usage_range(&range);
    let status = state.scanner.status();
    let storage = state
        .storage
        .lock()
        .map_err(|_| "storage lock poisoned".to_string())?;
    Analytics::usage_overview(&storage, range, &source_filter, status, Utc::now())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_usage_range_accepts_known_ranges_and_defaults_to_seven_days() {
        assert_eq!(parse_usage_range("1D"), UsageRange::OneDay);
        assert_eq!(parse_usage_range("7D"), UsageRange::SevenDays);
        assert_eq!(parse_usage_range("unexpected"), UsageRange::SevenDays);
    }
}
