//! L'icona nella barra: finché c'è, chiudere la finestra lascia Rondine
//! attiva in background. Linux: StatusNotifierItem via D-Bus (`ksni`).
//! Windows: area di notifica (`tray-icon`), su un suo thread con il ciclo di
//! messaggi Win32. Altrove nessuna icona: chiudere la finestra esce.

use crate::net::{self, WindowCmd};

/// il disegno dell'icona, per chi non ha `rondine` fra le icone del tema
#[cfg(any(target_os = "linux", windows))]
const ICON_PNG: &[u8] = include_bytes!("icons/tray.png");

/// L'icona decodificata: RGBA, larghezza, altezza.
#[cfg(any(target_os = "linux", windows))]
fn icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

#[cfg(target_os = "linux")]
pub use linux::{available, start};
#[cfg(windows)]
pub use windows::{available, start};

#[cfg(not(any(target_os = "linux", windows)))]
pub fn start() {}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn available() -> bool {
    false
}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::atomic::{AtomicBool, Ordering};

    use ksni::menu::{MenuItem, StandardItem};
    use ksni::TrayMethods;

    use super::{net, WindowCmd};

    /// la barra ha preso l'icona: si può chiudere la finestra senza perdere l'app
    static AVAILABLE: AtomicBool = AtomicBool::new(false);

    /// Senza una barra (all'accesso può non essere ancora partita) si riprova
    /// ogni tanto, così l'icona compare appena arriva.
    const RETRY: std::time::Duration = std::time::Duration::from_secs(5);

    struct Tray;

    impl ksni::Tray for Tray {
        fn id(&self) -> String {
            crate::app_id().into()
        }
        fn title(&self) -> String {
            "Rondine".into()
        }
        fn icon_name(&self) -> String {
            "rondine".into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            let Some((mut data, width, height)) = super::icon_rgba() else {
                return Vec::new();
            };
            // StatusNotifierItem vuole ARGB in ordine di rete
            data.chunks_exact_mut(4).for_each(|px| px.rotate_right(1));
            vec![ksni::Icon { width: width as i32, height: height as i32, data }]
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            net::window_cmd(WindowCmd::Toggle);
        }
        fn menu(&self) -> Vec<MenuItem<Self>> {
            vec![
                StandardItem {
                    label: rondine::tr("Apri Rondine").into(),
                    activate: Box::new(|_: &mut Self| net::window_cmd(WindowCmd::Show)),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: rondine::tr("Esci").into(),
                    activate: Box::new(|_: &mut Self| net::window_cmd(WindowCmd::Quit)),
                    ..Default::default()
                }
                .into(),
            ]
        }
        fn watcher_online(&self) {
            AVAILABLE.store(true, Ordering::Relaxed);
        }
        fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
            // la barra è sparita (riavvio della shell): ksni si ripresenta da
            // solo quando torna; intanto la finestra chiusa non resta invisibile
            AVAILABLE.store(false, Ordering::Relaxed);
            true
        }
    }

    pub fn start() {
        net::spawn(async {
            loop {
                match Tray.spawn().await {
                    Ok(handle) => {
                        AVAILABLE.store(true, Ordering::Relaxed);
                        // l'handle vive quanto l'app: l'icona se ne va con il processo
                        std::mem::forget(handle);
                        return;
                    }
                    Err(_) => tokio::time::sleep(RETRY).await,
                }
            }
        });
    }

    pub fn available() -> bool {
        AVAILABLE.load(Ordering::Relaxed)
    }
}

#[cfg(windows)]
mod windows {
    use std::sync::atomic::{AtomicBool, Ordering};

    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, TranslateMessage, MSG};

    use super::{net, WindowCmd};

    static AVAILABLE: AtomicBool = AtomicBool::new(false);

    pub fn start() {
        std::thread::spawn(|| {
            let Some(icon) = super::icon_rgba().and_then(|(rgba, w, h)| Icon::from_rgba(rgba, w, h).ok()) else {
                return;
            };
            let open = MenuItem::new(rondine::tr("Apri Rondine"), true, None);
            let quit = MenuItem::new(rondine::tr("Esci"), true, None);
            let menu = Menu::new();
            if menu.append(&open).is_err() || menu.append(&quit).is_err() {
                return;
            }
            let (open_id, quit_id) = (open.id().clone(), quit.id().clone());
            MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
                if e.id == open_id {
                    net::window_cmd(WindowCmd::Show);
                } else if e.id == quit_id {
                    net::window_cmd(WindowCmd::Quit);
                }
            }));
            TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    net::window_cmd(WindowCmd::Toggle);
                }
            }));
            // l'icona vive quanto questo thread: legata finché gira il ciclo
            let Ok(_tray) = TrayIconBuilder::new()
                .with_tooltip("Rondine")
                .with_icon(icon)
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()
            else {
                return;
            };
            AVAILABLE.store(true, Ordering::Relaxed);
            // SAFETY: `msg` è una struct di soli dati, azzerata e scritta da GetMessageW
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
    }

    pub fn available() -> bool {
        AVAILABLE.load(Ordering::Relaxed)
    }
}
