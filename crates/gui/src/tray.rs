use crate::icons::load_tray_icon_rgba;
use skills_manager_core::Language;
use std::sync::{Once, OnceLock};
use tokio::sync::broadcast;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const MENU_ID_SHOW: &str = "skills_manager.show";
const MENU_ID_CHECK: &str = "skills_manager.check_updates";
const MENU_ID_QUIT: &str = "skills_manager.quit";

/// 系统托盘触发的用户操作
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    CheckUpdates,
    Quit,
}

fn tray_bus() -> &'static broadcast::Sender<TrayAction> {
    static BUS: OnceLock<broadcast::Sender<TrayAction>> = OnceLock::new();
    BUS.get_or_init(|| {
        let (tx, _rx) = broadcast::channel(32);
        tx
    })
}

/// 订阅来自系统托盘的点击与菜单事件（零轮询异步唤醒）
pub fn subscribe_tray_actions() -> broadcast::Receiver<TrayAction> {
    ensure_handlers_registered();
    tray_bus().subscribe()
}

fn ensure_handlers_registered() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
            let show = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            );
            if show {
                let _ = tray_bus().send(TrayAction::ShowWindow);
            }
        }));

        MenuEvent::set_event_handler(Some(|event: MenuEvent| {
            let action = match event.id.as_ref() {
                MENU_ID_SHOW => Some(TrayAction::ShowWindow),
                MENU_ID_CHECK => Some(TrayAction::CheckUpdates),
                MENU_ID_QUIT => Some(TrayAction::Quit),
                _ => None,
            };
            if let Some(act) = action {
                let _ = tray_bus().send(act);
            }
        }));
    });
}

fn build_tray_menu(lang: Language) -> Result<Menu, String> {
    let (lbl_show, lbl_check, lbl_quit) = match lang {
        Language::ZhCn => ("显示主窗口", "检查更新", "彻底退出"),
        Language::EnUs => ("Show Window", "Check Updates", "Quit"),
    };
    let menu = Menu::new();
    let item_show = MenuItem::with_id(MenuId::new(MENU_ID_SHOW), lbl_show, true, None);
    let item_check = MenuItem::with_id(MenuId::new(MENU_ID_CHECK), lbl_check, true, None);
    let sep = PredefinedMenuItem::separator();
    let item_quit = MenuItem::with_id(MenuId::new(MENU_ID_QUIT), lbl_quit, true, None);
    menu.append_items(&[&item_show, &item_check, &sep, &item_quit])
        .map_err(|e| format!("初始化托盘菜单失败: {e}"))?;
    Ok(menu)
}

fn build_tray_icon(lang: Language) -> Result<TrayIcon, String> {
    ensure_handlers_registered();
    let (rgba, width, height) =
        load_tray_icon_rgba().ok_or_else(|| "无法解码托盘图标资源".to_string())?;
    let icon = Icon::from_rgba(rgba, width, height).map_err(|e| format!("加载托盘图标失败: {e}"))?;
    let menu = build_tray_menu(lang)?;
    let tooltip = match lang {
        Language::ZhCn => "Skills Manager — 点击恢复主窗口",
        Language::EnUs => "Skills Manager — Click to show window",
    };

    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(tooltip)
        .with_icon(icon)
        .with_menu_on_left_click(false)
        .build()
        .map_err(|e| format!("创建系统托盘图标失败: {e}"))
}

/// 跨平台系统托盘生命周期控制器（随主应用对象销毁而自动清理托盘图标）
pub struct TrayController {
    tray: Option<TrayIcon>,
    lang: Language,
}

impl TrayController {
    pub fn new(lang: Language, active: bool) -> Self {
        ensure_handlers_registered();
        let tray = if active {
            build_tray_icon(lang).ok()
        } else {
            None
        };
        Self { tray, lang }
    }

    pub fn ensure_active(&mut self) -> Result<(), String> {
        if self.tray.is_none() {
            self.tray = Some(build_tray_icon(self.lang)?);
        }
        Ok(())
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<(), String> {
        if enabled {
            self.ensure_active()
        } else {
            self.tray = None;
            Ok(())
        }
    }

    pub fn update_language(&mut self, lang: Language) {
        self.lang = lang;
        if let Some(tray) = &self.tray {
            if let Ok(menu) = build_tray_menu(lang) {
                tray.set_menu(Some(Box::new(menu)));
            }
            let tooltip = match lang {
                Language::ZhCn => "Skills Manager — 点击恢复主窗口",
                Language::EnUs => "Skills Manager — Click to show window",
            };
            let _ = tray.set_tooltip(Some(tooltip));
        }
    }
}
