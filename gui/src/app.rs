// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use adw::prelude::*;
use gtk4::glib;
use penumbra::BootMode;
use penumbra::activity::Activity;
use relm4::prelude::*;

use crate::config::AntumbraConfig;
use crate::logger;
use crate::models::{
    DaLogLevelOption,
    DevInfoView,
    DeviceConnectionState,
    LogEntry,
    LogFilter,
    PartitionRow,
    PortBackendOption,
    SessionConfig,
    TransferProgress,
    WorkspaceRoute,
};
use crate::ui::sidebar_nav::SidebarNavWidgets;
use crate::ui::sidebar_status::SidebarStatusWidgets;
use crate::ui::waiting_view::WaitingViewWidgets;
use crate::worker::connection::{WorkerHandle, spawn_worker};
use crate::worker::protocol::{ConnectRequest, WorkerInput, WorkerOutput};

pub const WINDOW_WIDTH: i32 = 1100;
pub const WINDOW_HEIGHT: i32 = 720;
pub const SIDEBAR_WIDTH: i32 = 260;

#[derive(Debug)]
pub enum AppMsg {
    SelectRoute(WorkspaceRoute),
    ToggleLogs(bool),
    OpenPreferences,
    SavePreferences {
        config: AntumbraConfig,
        vid: Option<u16>,
        pid: Option<u16>,
        da_log_level: DaLogLevelOption,
    },
    SetPortBackend(PortBackendOption),
    SetUsbLog(bool),
    StartConnect,
    CancelOperation,
    DisconnectDevice,
    RebootDevice(BootMode),
    ShutdownDevice,
    RefreshPartitions,
    SetSearchQuery(String),
    TogglePartitionSelected {
        name: String,
        selected: bool,
    },
    SelectAllFiltered(bool),
    RequestReadPartitions(Vec<String>),
    RequestWritePartitions(Vec<String>),
    RequestErasePartitions(Vec<String>),
    RequestDumpAll,
    RequestWriteAll,
    SetLogFilter(LogFilter),
    ClearLogs,
    CopyLogs,
    SaveLogs,
    WorkerEvent(WorkerOutput),
    LogReceived(LogEntry),
}

pub struct PenumbraApp {
    pub route: WorkspaceRoute,
    pub connection_state: DeviceConnectionState,
    pub session: SessionConfig,
    pub config: AntumbraConfig,
    pub devinfo: Option<DevInfoView>,
    pub port_name: Option<String>,
    pub partitions: Vec<PartitionRow>,
    pub search_query: String,
    pub active_activity: Activity,
    pub active_transfer: Option<TransferProgress>,
    pub busy: bool,
    pub status_banner: String,
    pub logs_open: bool,
    pub log_filter: LogFilter,
    pub log_entries: Vec<LogEntry>,
    pub worker: WorkerHandle,
    pub toast_overlay: adw::ToastOverlay,
    pub content_stack: gtk4::Stack,
    pub content_title: adw::WindowTitle,
    pub logs_toggle: gtk4::ToggleButton,
    pub split_view: adw::NavigationSplitView,
    pub sidebar_status: SidebarStatusWidgets,
    pub sidebar_nav: SidebarNavWidgets,
    pub waiting_view: WaitingViewWidgets,
}

impl PenumbraApp {
    pub fn show_toast(&self, message: &str) {
        let toast = adw::Toast::new(message);
        toast.set_timeout(4);
        self.toast_overlay.add_toast(toast);
    }

    fn poll_channels(
        worker_rx: Receiver<WorkerOutput>,
        log_rx: Receiver<LogEntry>,
        sender: ComponentSender<Self>,
    ) {
        let worker_rx = Rc::new(RefCell::new(worker_rx));
        let log_rx = Rc::new(RefCell::new(log_rx));

        glib::timeout_add_local(Duration::from_millis(40), move || {
            if let Ok(rx) = worker_rx.try_borrow() {
                while let Ok(ev) = rx.try_recv() {
                    sender.input(AppMsg::WorkerEvent(ev));
                }
            }
            if let Ok(rx) = log_rx.try_borrow() {
                while let Ok(entry) = rx.try_recv() {
                    sender.input(AppMsg::LogReceived(entry));
                }
            }
            glib::ControlFlow::Continue
        });
    }
}

pub struct AppWidgets {
    pub window: adw::ApplicationWindow,
}

impl Component for PenumbraApp {
    type CommandOutput = ();
    type Init = ();
    type Input = AppMsg;
    type Output = ();
    type Root = adw::ApplicationWindow;
    type Widgets = AppWidgets;

    fn init_root() -> Self::Root {
        adw::ApplicationWindow::builder()
            .title("Penumbra")
            .default_width(WINDOW_WIDTH)
            .default_height(WINDOW_HEIGHT)
            .build()
    }

    fn init(
        _init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        crate::load_stylesheet();
        crate::register_app_icon();
        logger::init_logger();

        let (initial_logs, log_rx) = logger::subscribe_logs();
        let (worker, worker_rx) = spawn_worker();
        let config = AntumbraConfig::load();

        Self::poll_channels(worker_rx, log_rx, sender.clone());

        let toast_overlay = adw::ToastOverlay::new();

        // Sidebar pane (260px logical default)
        let sidebar_header = adw::HeaderBar::builder()
            .show_end_title_buttons(false)
            .build();

        let brand_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .build();
        if let Some(texture) = crate::logo_texture() {
            let icon = gtk4::Image::from_paintable(Some(&texture));
            icon.set_pixel_size(20);
            brand_box.append(&icon);
        }
        let brand_label = gtk4::Label::builder()
            .label("Penumbra")
            .css_classes(["heading"])
            .build();
        brand_box.append(&brand_label);
        sidebar_header.set_title_widget(Some(&brand_box));

        let prefs_btn = gtk4::Button::builder()
            .icon_name("preferences-system-symbolic")
            .tooltip_text("Auth & Preferences (Ctrl+,)")
            .build();
        prefs_btn.update_property(&[gtk4::accessible::Property::Label("Auth and Preferences")]);
        {
            let sender = sender.clone();
            prefs_btn.connect_clicked(move |_| sender.input(AppMsg::OpenPreferences));
        }
        sidebar_header.pack_end(&prefs_btn);

        let sidebar_body = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(12)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .vexpand(true)
            .build();

        let sidebar_status = SidebarStatusWidgets::new(&sender);
        let sidebar_nav = SidebarNavWidgets::new(&sender);
        sidebar_body.append(&sidebar_status.status_card);
        sidebar_body.append(&sidebar_nav.container);
        sidebar_body.append(&sidebar_status.power_footer);

        let sidebar_toolbar = adw::ToolbarView::new();
        sidebar_toolbar.add_css_class("navigation-sidebar-pane");
        sidebar_toolbar.add_top_bar(&sidebar_header);
        sidebar_toolbar.set_content(Some(&sidebar_body));

        let sidebar_page = adw::NavigationPage::builder()
            .title("Navigation")
            .child(&sidebar_toolbar)
            .build();

        // Main content pane (840px logical default)
        let content_title = adw::WindowTitle::new("Connection", "");
        let content_header = adw::HeaderBar::builder()
            .title_widget(&content_title)
            .build();

        let logs_toggle = gtk4::ToggleButton::builder()
            .label("Logs")
            .tooltip_text("Toggle Live Log Drawer (Ctrl+L)")
            .build();
        {
            let sender = sender.clone();
            logs_toggle.connect_toggled(move |btn| {
                sender.input(AppMsg::ToggleLogs(btn.is_active()));
            });
        }
        content_header.pack_end(&logs_toggle);

        let content_stack = gtk4::Stack::builder()
            .transition_type(gtk4::StackTransitionType::Crossfade)
            .transition_duration(120)
            .hexpand(true)
            .vexpand(true)
            .build();

        let waiting_view = WaitingViewWidgets::new(&sender);
        content_stack.add_named(&waiting_view.root, Some("connection"));

        let content_root = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .hexpand(true)
            .vexpand(true)
            .build();
        content_root.append(&content_stack);

        let content_toolbar = adw::ToolbarView::new();
        content_toolbar.add_top_bar(&content_header);
        content_toolbar.set_content(Some(&content_root));

        let content_page = adw::NavigationPage::builder()
            .title("Workspace")
            .child(&content_toolbar)
            .build();

        let split_view = adw::NavigationSplitView::builder()
            .min_sidebar_width(SIDEBAR_WIDTH as f64)
            .max_sidebar_width(SIDEBAR_WIDTH as f64)
            .sidebar_width_fraction(260.0 / 1100.0)
            .sidebar(&sidebar_page)
            .content(&content_page)
            .build();

        toast_overlay.set_child(Some(&split_view));
        root.set_content(Some(&toast_overlay));

        let model = Self {
            route: WorkspaceRoute::Connection,
            connection_state: DeviceConnectionState::Disconnected,
            session: SessionConfig::default(),
            config,
            devinfo: None,
            port_name: None,
            partitions: Vec::new(),
            search_query: String::new(),
            active_activity: Activity::Idle,
            active_transfer: None,
            busy: false,
            status_banner: "Select a valid Download Agent binary to begin.".to_string(),
            logs_open: false,
            log_filter: LogFilter::All,
            log_entries: initial_logs,
            worker,
            toast_overlay,
            content_stack,
            content_title,
            logs_toggle,
            split_view,
            sidebar_status,
            sidebar_nav,
            waiting_view,
        };

        log::info!("Penumbra-GUI initialized.");

        let widgets = AppWidgets { window: root };
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>, _root: &Self::Root) {
        match msg {
            AppMsg::SelectRoute(route) => {
                if self.busy || (route.requires_device() && !self.connection_state.is_connected()) {
                    return;
                }
                self.route = route;
                self.content_title.set_title(route.title());
            }
            AppMsg::ToggleLogs(open) => {
                self.logs_open = open;
                if self.logs_toggle.is_active() != open {
                    self.logs_toggle.set_active(open);
                }
            }
            AppMsg::SetPortBackend(backend) => {
                self.session.port_backend = backend;
            }
            AppMsg::SetUsbLog(enabled) => {
                self.session.usb_log = enabled;
            }
            AppMsg::StartConnect => {
                if self.busy || matches!(self.connection_state, DeviceConnectionState::Connecting) {
                    return;
                }
                let Some(da_bytes) = self.session.da_bytes.clone() else {
                    self.show_toast("Select a valid Download Agent (.bin) file first.");
                    return;
                };
                self.status_banner = "Waiting for MediaTek BROM/Preloader port...".to_string();
                self.worker.send(WorkerInput::Connect(ConnectRequest {
                    da_bytes,
                    preloader_bytes: self.session.preloader_bytes.clone(),
                    auth_bytes: self.session.auth_bytes.clone(),
                    backend: self.session.port_backend,
                    usb_log: self.session.usb_log,
                    da_log_level: self.session.da_log_level,
                    vid: self.session.vid,
                    pid: self.session.pid,
                }));
            }
            AppMsg::DisconnectDevice => {
                self.worker.send(WorkerInput::Disconnect);
            }
            AppMsg::RebootDevice(mode) => {
                if !self.busy && self.connection_state.is_connected() {
                    self.worker.send(WorkerInput::Reboot(mode));
                }
            }
            AppMsg::ShutdownDevice => {
                if !self.busy && self.connection_state.is_connected() {
                    self.worker.send(WorkerInput::Shutdown);
                }
            }
            AppMsg::RefreshPartitions => {
                if !self.busy && self.connection_state.is_connected() {
                    self.worker.send(WorkerInput::RefreshPartitions);
                }
            }
            AppMsg::CancelOperation => {
                self.worker.cancel();
            }
            AppMsg::WorkerEvent(event) => match event {
                WorkerOutput::ConnectionStateChanged(state) => {
                    self.connection_state = state;
                }
                WorkerOutput::StatusBanner(text) => {
                    self.status_banner = text;
                }
                WorkerOutput::Connected {
                    devinfo,
                    partitions,
                    port_name,
                } => {
                    self.devinfo = Some(devinfo);
                    self.partitions = partitions;
                    self.port_name = Some(port_name);
                    self.route = WorkspaceRoute::Partitions;
                    self.content_title.set_title(self.route.title());
                }
                WorkerOutput::PartitionsUpdated(rows) => {
                    self.partitions = rows;
                }
                WorkerOutput::ActivityChanged(activity) => {
                    self.active_activity = activity;
                }
                WorkerOutput::TransferStarted(progress) => {
                    self.busy = true;
                    self.active_transfer = Some(progress);
                }
                WorkerOutput::TransferUpdated(progress) => {
                    self.active_transfer = Some(progress);
                }
                WorkerOutput::TransferFinished { message, .. } => {
                    self.busy = false;
                    self.active_transfer = None;
                    self.status_banner = message.clone();
                    self.show_toast(&message);
                }
                WorkerOutput::Error(err) => {
                    self.busy = false;
                    self.show_toast(&err);
                }
                WorkerOutput::Disconnected => {
                    self.busy = false;
                    self.active_transfer = None;
                    self.connection_state = DeviceConnectionState::Disconnected;
                    self.devinfo = None;
                    self.port_name = None;
                    self.partitions.clear();
                    self.route = WorkspaceRoute::Connection;
                    self.content_title.set_title(self.route.title());
                }
            },
            AppMsg::LogReceived(entry) => {
                if self.log_entries.len() >= 2000 {
                    self.log_entries.remove(0);
                }
                self.log_entries.push(entry);
            }
            AppMsg::ClearLogs => {
                self.log_entries.clear();
                logger::clear_log_buffer();
            }
            _ => {}
        }

        self.sidebar_status.update(
            self.connection_state,
            self.busy,
            &self.active_activity,
            self.devinfo.as_ref(),
            self.session.port_backend,
            self.port_name.as_deref(),
        );
        self.sidebar_nav.update(
            self.route,
            self.connection_state,
            self.busy,
            self.partitions.len(),
            self.active_transfer.as_ref(),
        );
        self.waiting_view
            .update(self.connection_state, &self.session, &self.status_banner);
    }
}
