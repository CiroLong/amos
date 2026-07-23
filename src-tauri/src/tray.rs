use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, Emitter, Manager, PhysicalPosition, WindowEvent};

const MENU_OPEN: &str = "open_statistics";
const MENU_REFRESH: &str = "refresh_now";
const MENU_PAUSE: &str = "pause_collection";
const MENU_QUIT: &str = "quit";
const REFRESH_EVENT: &str = "amos://refresh-requested";
const PANEL_MARGIN: i32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelSize {
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnchorRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupPosition {
    pub x: i32,
    pub y: i32,
}

pub fn popup_position(
    anchor: Option<AnchorRect>,
    work_area: WorkArea,
    panel_size: PanelSize,
) -> PopupPosition {
    let (raw_x, raw_y) = if let Some(anchor) = anchor {
        let x = (anchor.x + anchor.width / 2.0 - f64::from(panel_size.width) / 2.0).round() as i32;
        let mut y = (anchor.y + anchor.height + f64::from(PANEL_MARGIN)).round() as i32;
        if y + panel_size.height + PANEL_MARGIN > work_area.y + work_area.height {
            y = (anchor.y - f64::from(panel_size.height + PANEL_MARGIN)).round() as i32;
        }
        (x, y)
    } else {
        (
            work_area.x + work_area.width - panel_size.width - PANEL_MARGIN,
            work_area.y + PANEL_MARGIN,
        )
    };

    PopupPosition {
        x: clamp_axis(
            raw_x,
            work_area.x + PANEL_MARGIN,
            work_area.x + work_area.width - panel_size.width - PANEL_MARGIN,
        ),
        y: clamp_axis(
            raw_y,
            work_area.y + PANEL_MARGIN,
            work_area.y + work_area.height - panel_size.height - PANEL_MARGIN,
        ),
    }
}

pub fn setup_tray(app: &App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, MENU_OPEN, "Open Statistics", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, MENU_REFRESH, "Refresh Now", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, MENU_PAUSE, "Pause Collection", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &refresh, &pause, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .tooltip("Amos")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle(), Some(rect));
            }
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => show_main_window(app, None),
            MENU_REFRESH => {
                let _ = app.emit(REFRESH_EVENT, ());
            }
            MENU_PAUSE => {
                if let Some(state) = app.try_state::<crate::state::AppState>() {
                    let paused = !state.scanner.status().paused;
                    state.scanner.set_paused(paused);
                }
            }
            MENU_QUIT => app.exit(0),
            _ => {}
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

pub fn setup_background_app(app: &mut App) {
    #[cfg(target_os = "macos")]
    app.set_dock_visibility(false);

    #[cfg(target_os = "windows")]
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_skip_taskbar(true);
    }
}

pub fn setup_main_window_auto_hide(app: &App) {
    if let Some(window) = app.get_webview_window("main") {
        let window_to_hide = window.clone();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Focused(false)) {
                let _ = window_to_hide.hide();
            }
        });
    }
}

fn toggle_main_window<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    tray_rect: Option<tauri::Rect>,
) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
            return;
        }
    }
    show_main_window(app, tray_rect);
}

fn show_main_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>, tray_rect: Option<tauri::Rect>) {
    if let Some(window) = app.get_webview_window("main") {
        let scale_factor = window.scale_factor().unwrap_or(1.0);
        let anchor = tray_rect.map(|rect| AnchorRect::from_tauri(rect, scale_factor));
        let panel_size = window
            .outer_size()
            .ok()
            .map(|size| PanelSize {
                width: size.width as i32,
                height: size.height as i32,
            })
            .unwrap_or(PanelSize {
                width: 360,
                height: 520,
            });
        let work_area = best_work_area(&window, anchor).unwrap_or(WorkArea {
            x: 0,
            y: 0,
            width: panel_size.width + PANEL_MARGIN * 2,
            height: panel_size.height + PANEL_MARGIN * 2,
        });
        let position = popup_position(anchor, work_area, panel_size);
        let _ = window.set_position(PhysicalPosition::new(position.x, position.y));
        let _ = window.show();
        let _ = window.set_focus();
    }
}

impl AnchorRect {
    fn from_tauri(rect: tauri::Rect, scale_factor: f64) -> Self {
        let position = rect.position.to_physical::<f64>(scale_factor);
        let size = rect.size.to_physical::<f64>(scale_factor);
        Self {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
        }
    }
}

fn best_work_area<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
    anchor: Option<AnchorRect>,
) -> Option<WorkArea> {
    let monitor = anchor
        .and_then(|anchor| window.monitor_from_point(anchor.x, anchor.y).ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten())?;
    let area = monitor.work_area();
    Some(WorkArea {
        x: area.position.x,
        y: area.position.y,
        width: area.size.width as i32,
        height: area.size.height as i32,
    })
}

fn clamp_axis(value: i32, min: i32, max: i32) -> i32 {
    if max < min {
        return min;
    }
    value.clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_position_anchors_under_tray_and_clamps_to_work_area() {
        let work_area = WorkArea {
            x: 0,
            y: 0,
            width: 1200,
            height: 800,
        };
        let panel_size = PanelSize {
            width: 360,
            height: 520,
        };

        let centered = popup_position(
            Some(AnchorRect {
                x: 980.0,
                y: 0.0,
                width: 32.0,
                height: 24.0,
            }),
            work_area,
            panel_size,
        );
        assert_eq!(centered, PopupPosition { x: 816, y: 32 });

        let clamped = popup_position(
            Some(AnchorRect {
                x: 1190.0,
                y: 0.0,
                width: 32.0,
                height: 24.0,
            }),
            work_area,
            panel_size,
        );
        assert_eq!(clamped, PopupPosition { x: 832, y: 32 });
    }

    #[test]
    fn popup_position_falls_back_to_top_right_when_tray_rect_is_missing() {
        let pos = popup_position(
            None,
            WorkArea {
                x: 0,
                y: 0,
                width: 1200,
                height: 800,
            },
            PanelSize {
                width: 360,
                height: 520,
            },
        );

        assert_eq!(pos, PopupPosition { x: 832, y: 8 });
    }
}
