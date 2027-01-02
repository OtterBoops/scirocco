use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::config;
use crate::model::Preset;
use crate::{connect_inner, connect_last_target, disconnect_inner, quick_connect_inner, quit_inner};

fn toggle_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        match window.is_visible() {
            Ok(true) => {
                let _ = window.hide();
            }
            _ => {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
    }
}

fn status_text(state: &str, label: Option<&str>) -> String {
    match state {
        "connected" => match label {
            Some(name) => format!("Connected ({name})"),
            None => "Connected".into(),
        },
        "connecting" => "Connecting…".into(),
        "disconnecting" => "Disconnecting…".into(),
        "error" => "Connection failed".into(),
        _ => "Disconnected".into(),
    }
}

fn is_live(state: &str) -> bool {
    matches!(state, "connected" | "connecting" | "disconnecting")
}

fn is_transitioning(state: &str) -> bool {
    matches!(state, "connecting" | "disconnecting")
}

fn menu_flags(state: &str) -> (bool, bool, bool) {
    let live = is_live(state);
    (!is_transitioning(state), !live, live)
}

fn preset_id_from_menu_id(id: &str) -> Option<&str> {
    id.strip_prefix("preset:")
}

fn build_menu(
    app: &AppHandle,
    presets: &[Preset],
    state: &str,
    label: Option<&str>,
) -> tauri::Result<Menu<Wry>> {
    let (quick_enabled, connect_enabled, disconnect_enabled) = menu_flags(state);

    let status = MenuItem::with_id(
        app,
        "status",
        format!("Scirocco: {}", status_text(state, label)),
        false,
        None::<&str>,
    )?;
    let quick = MenuItem::with_id(app, "quick", "Quick Connect", quick_enabled, None::<&str>)?;
    let connect = MenuItem::with_id(app, "connect", "Connect", connect_enabled, None::<&str>)?;
    let disconnect = MenuItem::with_id(app, "disconnect", "Disconnect", disconnect_enabled, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Show / Hide", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let sep4 = PredefinedMenuItem::separator(app)?;

    let mut preset_items = Vec::new();
    for preset in presets {
        let id = format!("preset:{}", preset.id);
        preset_items.push(MenuItem::with_id(
            app,
            id,
            preset.label.as_str(),
            quick_enabled,
            None::<&str>,
        )?);
    }

    let mut entries: Vec<&dyn tauri::menu::IsMenuItem<Wry>> = Vec::new();
    entries.push(&status);
    entries.push(&sep1);
    entries.push(&quick);
    if !preset_items.is_empty() {
        entries.push(&sep2);
        for item in &preset_items {
            entries.push(item);
        }
    }
    entries.push(&sep3);
    entries.push(&connect);
    entries.push(&disconnect);
    entries.push(&sep4);
    entries.push(&toggle);
    entries.push(&quit);

    Menu::with_items(app, &entries)
}

pub fn refresh(app: &AppHandle, state: &str, label: Option<&str>) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id("main") {
        let menu = build_menu(app, &config::presets(app), state, label)?;
        tray.set_menu(Some(menu))?;
        let _ = tray.set_tooltip(Some(format!("Scirocco - {}", status_text(state, label))));
    }
    Ok(())
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_menu(app, &config::presets(app), "disconnected", None)?;

    let mut builder =
        TrayIconBuilder::with_id("main").tooltip(format!("Scirocco - {}", status_text("disconnected", None)));
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref().to_string();
            let handle = app.clone();

            match id.as_str() {
                "quick" => {
                    tauri::async_runtime::spawn(async move {
                        let _ = quick_connect_inner(handle).await;
                    });
                }
                "connect" => {
                    tauri::async_runtime::spawn(async move {
                        connect_last_target(handle).await;
                    });
                }
                "disconnect" => {
                    tauri::async_runtime::spawn(async move {
                        let _ = disconnect_inner(handle).await;
                    });
                }
                "toggle" => toggle_window(app),
                "quit" => {
                    tauri::async_runtime::spawn(async move {
                        quit_inner(handle).await;
                    });
                }
                other => {
                    if let Some(key) = preset_id_from_menu_id(other) {
                        if let Some(preset) = config::presets(app).into_iter().find(|p| p.id == key)
                        {
                            tauri::async_runtime::spawn(async move {
                                let _ = connect_inner(
                                    handle,
                                    preset.endpoint,
                                    preset.label,
                                    preset.region,
                                )
                                .await;
                            });
                        }
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_line_names_the_active_server() {
        assert_eq!(
            status_text("connected", Some("Switzerland")),
            "Connected (Switzerland)"
        );
        assert_eq!(
            format!("Scirocco - {}", status_text("connected", Some("Ain"))),
            "Scirocco - Connected (Ain)"
        );
    }

    #[test]
    fn status_line_covers_the_transition_states() {
        assert_eq!(status_text("disconnected", None), "Disconnected");
        assert_eq!(status_text("connecting", None), "Connecting…");
        assert_eq!(status_text("disconnecting", None), "Disconnecting…");
        assert_eq!(status_text("error", None), "Connection failed");
    }

    #[test]
    fn a_connected_tunnel_without_a_label_still_reads_cleanly() {
        assert_eq!(status_text("connected", None), "Connected");
    }

    #[test]
    fn regions_stay_swappable_while_connected() {
        assert_eq!(menu_flags("connected"), (true, false, true));
        assert_eq!(menu_flags("disconnected"), (true, true, false));
        assert_eq!(menu_flags("error"), (true, true, false));
    }

    #[test]
    fn transitions_lock_every_entry_point() {
        assert_eq!(menu_flags("connecting"), (false, false, true));
        assert_eq!(menu_flags("disconnecting"), (false, false, true));
    }

    #[test]
    fn only_live_states_offer_disconnect() {
        assert!(is_live("connected"));
        assert!(is_live("connecting"));
        assert!(is_live("disconnecting"));
        assert!(!is_live("disconnected"));
        assert!(!is_live("error"));
        assert!(!is_live(""));
    }

    #[test]
    fn preset_menu_id_strips_only_one_prefix() {
        assert_eq!(preset_id_from_menu_id("preset:home"), Some("home"));
        assert_eq!(
            preset_id_from_menu_id("preset:preset:home"),
            Some("preset:home")
        );
        assert_eq!(preset_id_from_menu_id("preset:"), Some(""));
        assert_eq!(preset_id_from_menu_id("home"), None);
        assert_eq!(preset_id_from_menu_id("presets:home"), None);
    }
}
