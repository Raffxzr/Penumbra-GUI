// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use adw::prelude::*;
use gtk4::{gdk, glib};
use penumbra::BootMode;
use penumbra::activity::Activity;
use relm4::prelude::*;

use crate::config::{AntumbraConfig, GuiConfig};
use crate::logger;
use crate::models::{
    BootSlotOption,
    BootloaderAction,
    DaLogLevelOption,
    DevInfoView,
    DeviceConnectionState,
    DeviceKeysReport,
    FileValidationState,
    LogEntry,
    LogFilter,
    PartitionRow,
    PortBackendOption,
    RpmbRegionOption,
    ScatterDocument,
    SessionConfig,
    StorageSectionOption,
    TransferProgress,
    WindowButtonStyle,
    WindowControlsConfig,
    WorkspaceRoute,
};
use crate::ui::confirm_dialog::{DestructivePrompt, DestructiveTarget, present_destructive_dialog};
use crate::ui::devinfo_header::DevInfoHeaderWidgets;
use crate::ui::log_drawer::LogDrawerWidgets;
use crate::ui::partition_search::PartitionSearchWidgets;
use crate::ui::partition_table::PartitionTableWidgets;
use crate::ui::partition_toolbar::PartitionToolbarWidgets;
use crate::ui::port_logging::PortLoggingWidgets;
use crate::ui::preferences_dialog::present_preferences_dialog;
use crate::ui::secondary_views::{SecondaryViews, route_stack_name};
use crate::ui::session_files::{SessionFileSlot, SessionFilesWidgets};
use crate::ui::sidebar_nav::SidebarNavWidgets;
use crate::ui::sidebar_status::SidebarStatusWidgets;
use crate::ui::transfer_card::ActiveTransferCardWidgets;
use crate::ui::waiting_view::WaitingViewWidgets;
use crate::validators::{
    auth as auth_validator,
    da as da_validator,
    preloader as pl_validator,
    scatter as scatter_validator,
};
use crate::worker::connection::{WorkerHandle, spawn_worker};
use crate::worker::protocol::{
    ConnectRequest,
    PartitionWritePlan,
    ScatterFlashItem,
    WorkerInput,
    WorkerOutput,
};

pub const WINDOW_WIDTH: i32 = 1100;
pub const WINDOW_HEIGHT: i32 = 720;
pub const SIDEBAR_WIDTH: i32 = 260;

#[derive(Debug)]
pub enum AppMsg {
    SelectRoute(WorkspaceRoute),
    ToggleLogs(bool),
    OpenPreferences,
    UpdateWindowControls(WindowControlsConfig),
    SavePreferences {
        config: AntumbraConfig,
        vid: Option<u16>,
        pid: Option<u16>,
        da_log_level: DaLogLevelOption,
    },
    SetPortBackend(PortBackendOption),
    SetUsbLog(bool),
    SelectSessionFile {
        slot: SessionFileSlot,
        path: PathBuf,
    },
    ClearSessionFile(SessionFileSlot),
    StartConnect,
    CancelOperation,
    DisconnectDevice,
    RebootDevice(BootMode),
    ShutdownDevice,
    RefreshPartitions,
    FocusPartitionSearch,
    SetSearchQuery(String),
    TogglePartitionSelected {
        name: String,
        selected: bool,
    },
    SelectAllFiltered(bool),
    RequestReadSelected,
    RequestWriteSelected,
    RequestEraseSelected,
    RequestReadPartitions(Vec<String>),
    RequestWritePartitions(Vec<String>),
    RequestErasePartitions(Vec<String>),
    RequestDumpAll,
    RequestWriteAll,
    DispatchReadPartitions {
        names: Vec<String>,
        output_dir: PathBuf,
    },
    DispatchDumpAll {
        output_dir: PathBuf,
    },
    ConfirmWritePartitions {
        items: Vec<PartitionWritePlan>,
    },
    DispatchWritePartitions {
        items: Vec<PartitionWritePlan>,
    },
    DispatchErasePartitions {
        names: Vec<String>,
    },
    ConfirmWriteAll {
        input_dir: PathBuf,
    },
    DispatchWriteAll {
        input_dir: PathBuf,
    },
    LoadScatterFile(PathBuf),
    ClearScatterFile,
    ToggleScatterEntry {
        index: usize,
        selected: bool,
    },
    SetAllScatterSelected(bool),
    RequestFlashScatter,
    DispatchFlashScatter(Vec<ScatterFlashItem>),
    RequestReadRpmb {
        region: RpmbRegionOption,
        start_sector: u32,
        num_sectors: Option<u32>,
    },
    DispatchReadRpmb {
        region: RpmbRegionOption,
        start_sector: u32,
        num_sectors: Option<u32>,
        output_file: PathBuf,
    },
    RequestWriteRpmb {
        region: RpmbRegionOption,
        start_sector: u32,
        num_sectors: Option<u32>,
    },
    ConfirmWriteRpmb {
        region: RpmbRegionOption,
        start_sector: u32,
        num_sectors: Option<u32>,
        input_file: PathBuf,
    },
    DispatchWriteRpmb {
        region: RpmbRegionOption,
        start_sector: u32,
        num_sectors: Option<u32>,
        input_file: PathBuf,
    },
    RequestEraseRpmb {
        region: RpmbRegionOption,
        start_sector: u32,
        num_sectors: Option<u32>,
    },
    DispatchEraseRpmb {
        region: RpmbRegionOption,
        start_sector: u32,
        num_sectors: Option<u32>,
    },
    RequestBootloaderAction(BootloaderAction),
    DispatchBootloaderAction(BootloaderAction),
    RefreshStorageInfo,
    CopyText {
        label: &'static str,
        value: String,
    },
    CopyAllDeviceInfo,
    RequestReadOffset {
        section: StorageSectionOption,
        address: u64,
        length: u64,
    },
    DispatchReadOffset {
        section: StorageSectionOption,
        address: u64,
        length: u64,
        output_file: PathBuf,
    },
    RequestWriteOffset {
        section: StorageSectionOption,
        address: u64,
        length: u64,
    },
    ConfirmWriteOffset {
        section: StorageSectionOption,
        address: u64,
        length: u64,
        input_file: PathBuf,
    },
    DispatchWriteOffset {
        section: StorageSectionOption,
        address: u64,
        length: u64,
        input_file: PathBuf,
    },
    RequestEraseOffset {
        section: StorageSectionOption,
        address: u64,
        length: u64,
    },
    DispatchEraseOffset {
        section: StorageSectionOption,
        address: u64,
        length: u64,
    },
    RequestPeekMemoryHex {
        address: u64,
        length: u64,
    },
    RequestPeekMemoryFile {
        address: u64,
        length: u64,
    },
    DispatchPeekMemoryFile {
        address: u64,
        length: u64,
        output_file: PathBuf,
    },
    RequestPokeMemory {
        address: u64,
    },
    ConfirmPokeMemory {
        address: u64,
        input_file: PathBuf,
    },
    DispatchPokeMemory {
        address: u64,
        input_file: PathBuf,
    },
    RequestPeek32 {
        address: u64,
    },
    RequestPoke32 {
        address: u64,
        value: u32,
    },
    DispatchPoke32 {
        address: u64,
        value: u32,
    },
    RequestGetActiveSlot,
    RequestSetActiveSlot(BootSlotOption),
    DispatchSetActiveSlot(BootSlotOption),
    RequestDumpPgpt,
    RequestSavePgpt,
    ExportPgptToPath(PathBuf),
    RequestFormatPartition {
        partition: String,
    },
    DispatchFormatPartition {
        partition: String,
    },
    RequestReadDeviceKeys,
    RequestReadEfuses,
    DispatchReadEfuses {
        output_file: PathBuf,
    },
    RequestWriteEfuses,
    ConfirmWriteEfuses {
        input_file: PathBuf,
    },
    DispatchWriteEfuses {
        input_file: PathBuf,
    },
    RequestXFlashRsc {
        partition: String,
    },
    ConfirmXFlashRsc {
        partition: String,
        input_file: PathBuf,
    },
    DispatchXFlashRsc {
        partition: String,
        input_file: PathBuf,
    },
    RequestCrashToBrom {
        exploit: bool,
    },
    DispatchCrashToBrom {
        exploit: bool,
    },
    RequestBootPreloader {
        jump_address: Option<u32>,
        raw: bool,
    },
    ConfirmBootPreloader {
        file: PathBuf,
        jump_address: Option<u32>,
        raw: bool,
    },
    DispatchBootPreloader {
        file: PathBuf,
        jump_address: Option<u32>,
        raw: bool,
    },
    RequestPatchDaFile,
    SelectPatchDaOutput {
        input_path: PathBuf,
    },
    DispatchPatchDaFile {
        input_path: PathBuf,
        output_path: PathBuf,
    },
    SetLogFilter(LogFilter),
    ClearLogs,
    CopyLogs,
    SaveLogs,
    ExportLogsToPath(PathBuf),
    WorkerEvent(WorkerOutput),
    LogReceived(LogEntry),
}

pub struct PenumbraApp {
    pub route: WorkspaceRoute,
    pub connection_state: DeviceConnectionState,
    pub session: SessionConfig,
    pub config: AntumbraConfig,
    pub gui_config: GuiConfig,
    pub devinfo: Option<DevInfoView>,
    pub port_name: Option<String>,
    pub partitions: Vec<PartitionRow>,
    pub search_query: String,
    pub scatter_doc: Option<ScatterDocument>,
    pub scatter_error: Option<String>,
    pub bootloader_status: Option<String>,
    pub memory_output: Option<String>,
    pub active_slot: Option<BootSlotOption>,
    pub slot_message: Option<String>,
    pub pgpt_dump: Option<String>,
    pub keys_report: Option<DeviceKeysReport>,
    pub tool_output: Option<String>,
    pub active_activity: Activity,
    pub active_transfer: Option<TransferProgress>,
    pub busy: bool,
    pub status_banner: String,
    pub logs_open: bool,
    pub log_filter: LogFilter,
    pub log_entries: Vec<LogEntry>,
    pub worker: WorkerHandle,
    pub toast_overlay: adw::ToastOverlay,
    pub sidebar_header: adw::HeaderBar,
    pub content_header: adw::HeaderBar,
    pub content_stack: gtk4::Stack,
    pub content_title: adw::WindowTitle,
    pub prefs_button: gtk4::Button,
    pub logs_toggle: gtk4::ToggleButton,
    pub split_view: adw::NavigationSplitView,
    pub sidebar_status: SidebarStatusWidgets,
    pub sidebar_nav: SidebarNavWidgets,
    pub waiting_view: WaitingViewWidgets,
    pub session_files: SessionFilesWidgets,
    pub port_logging: PortLoggingWidgets,
    pub secondary_views: SecondaryViews,
    pub partitions_page: gtk4::Box,
    pub devinfo_header: DevInfoHeaderWidgets,
    pub partition_toolbar: PartitionToolbarWidgets,
    pub partition_search: PartitionSearchWidgets,
    pub partition_table: PartitionTableWidgets,
    pub transfer_card: ActiveTransferCardWidgets,
    pub log_drawer: LogDrawerWidgets,
}

impl PenumbraApp {
    pub fn show_toast(&self, message: &str) {
        let toast = adw::Toast::new(message);
        toast.set_timeout(4);
        self.toast_overlay.add_toast(toast);
    }

    pub fn apply_window_controls(&self, window: &adw::ApplicationWindow) {
        let controls = self.gui_config.window_controls;
        match controls.button_style {
            WindowButtonStyle::MacOS => window.add_css_class("window-controls-macos"),
            WindowButtonStyle::System => window.remove_css_class("window-controls-macos"),
        }

        let layouts = controls.header_layouts();
        self.sidebar_header
            .set_show_start_title_buttons(layouts.show_sidebar_start);
        self.sidebar_header
            .set_show_end_title_buttons(layouts.show_sidebar_end);
        self.sidebar_header
            .set_decoration_layout(layouts.sidebar.as_deref());

        self.content_header
            .set_show_start_title_buttons(layouts.show_content_start);
        self.content_header
            .set_show_end_title_buttons(layouts.show_content_end);
        self.content_header
            .set_decoration_layout(layouts.content.as_deref());
    }

    pub fn selected_partition_names(&self) -> Vec<String> {
        self.partitions
            .iter()
            .filter(|row| row.selected)
            .map(|row| row.name.clone())
            .collect()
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
        let gui_config = GuiConfig::load();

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

        let prefs_btn = gtk4::Button::builder()
            .icon_name("preferences-system-symbolic")
            .tooltip_text("Auth & Preferences (Ctrl+,)")
            .build();
        prefs_btn.update_property(&[gtk4::accessible::Property::Label("Auth and Preferences")]);
        {
            let sender = sender.clone();
            prefs_btn.connect_clicked(move |_| sender.input(AppMsg::OpenPreferences));
        }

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
        content_header.pack_end(&prefs_btn);
        content_header.pack_end(&logs_toggle);

        let content_stack = gtk4::Stack::builder()
            .transition_type(gtk4::StackTransitionType::Crossfade)
            .transition_duration(120)
            .hexpand(true)
            .vexpand(true)
            .build();

        let waiting_view = WaitingViewWidgets::new(&sender);
        let session_files = SessionFilesWidgets::new(&root, &sender);
        let port_logging = PortLoggingWidgets::new(&sender);
        waiting_view.groups_box.append(&session_files.group);
        waiting_view.groups_box.append(&port_logging.group);
        content_stack.add_named(&waiting_view.root, Some(route_stack_name(WorkspaceRoute::Connection)));

        let partitions_page = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(12)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(20)
            .margin_end(20)
            .hexpand(true)
            .vexpand(true)
            .build();
        let devinfo_header = DevInfoHeaderWidgets::new();
        let partition_toolbar = PartitionToolbarWidgets::new(&sender);
        let partition_search = PartitionSearchWidgets::new(&sender);
        let transfer_card = ActiveTransferCardWidgets::new(&sender);
        transfer_card.container.set_margin_top(12);
        transfer_card.container.set_margin_start(20);
        transfer_card.container.set_margin_end(20);
        let partition_table = PartitionTableWidgets::new(&sender);
        partitions_page.append(&devinfo_header.container);
        partitions_page.append(&partition_toolbar.container);
        partitions_page.append(&partition_search.container);
        partitions_page.append(&partition_table.container);
        content_stack.add_named(
            &partitions_page,
            Some(route_stack_name(WorkspaceRoute::Partitions)),
        );

        let secondary_views = SecondaryViews::new(&root, &sender);
        secondary_views.register_in_stack(&content_stack);

        let log_drawer = LogDrawerWidgets::new(&sender);

        let content_root = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .hexpand(true)
            .vexpand(true)
            .build();
        content_root.append(&transfer_card.container);
        content_root.append(&content_stack);
        content_root.append(&log_drawer.container);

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

        let key_ctrl = gtk4::EventControllerKey::new();
        {
            let sender = sender.clone();
            let logs_toggle_ref = logs_toggle.clone();
            key_ctrl.connect_key_pressed(move |_, key, _, modifier| {
                if modifier.contains(gdk::ModifierType::CONTROL_MASK) {
                    match key {
                        gdk::Key::comma => {
                            sender.input(AppMsg::OpenPreferences);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::l | gdk::Key::L => {
                            sender.input(AppMsg::ToggleLogs(!logs_toggle_ref.is_active()));
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::f | gdk::Key::F => {
                            sender.input(AppMsg::FocusPartitionSearch);
                            return glib::Propagation::Stop;
                        }
                        _ => {}
                    }
                }
                glib::Propagation::Proceed
            });
        }
        root.add_controller(key_ctrl);

        let model = Self {
            route: WorkspaceRoute::Connection,
            connection_state: DeviceConnectionState::Disconnected,
            session: SessionConfig::default(),
            config,
            gui_config,
            devinfo: None,
            port_name: None,
            partitions: Vec::new(),
            search_query: String::new(),
            scatter_doc: None,
            scatter_error: None,
            bootloader_status: None,
            memory_output: None,
            active_slot: None,
            slot_message: None,
            pgpt_dump: None,
            keys_report: None,
            tool_output: None,
            active_activity: Activity::Idle,
            active_transfer: None,
            busy: false,
            status_banner: "Select a valid Download Agent binary to begin.".to_string(),
            logs_open: false,
            log_filter: LogFilter::All,
            log_entries: initial_logs,
            worker,
            toast_overlay,
            sidebar_header,
            content_header,
            content_stack,
            content_title,
            prefs_button: prefs_btn,
            logs_toggle,
            split_view,
            sidebar_status,
            sidebar_nav,
            waiting_view,
            session_files,
            port_logging,
            secondary_views,
            partitions_page,
            devinfo_header,
            partition_toolbar,
            partition_search,
            partition_table,
            transfer_card,
            log_drawer,
        };

        model.apply_window_controls(&root);

        log::info!("Penumbra-GUI initialized.");

        let widgets = AppWidgets { window: root };
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>, root: &Self::Root) {
        match msg {
            AppMsg::SelectRoute(route) => {
                if self.busy || (route.requires_device() && !self.connection_state.is_connected()) {
                    return;
                }
                self.route = route;
                self.content_title.set_title(route.title());
                self.content_stack.set_visible_child_name(route_stack_name(route));
            }
            AppMsg::ToggleLogs(open) => {
                self.logs_open = open;
                if self.logs_toggle.is_active() != open {
                    self.logs_toggle.set_active(open);
                }
            }
            AppMsg::OpenPreferences => {
                if self.busy || matches!(self.connection_state, DeviceConnectionState::Connecting) {
                    return;
                }
                present_preferences_dialog(
                    root,
                    &self.config,
                    self.gui_config.window_controls,
                    &self.session,
                    &sender,
                );
            }
            AppMsg::UpdateWindowControls(window_controls) => {
                if self.gui_config.window_controls == window_controls {
                    return;
                }
                self.gui_config.window_controls = window_controls;
                self.apply_window_controls(root);
                if let Err(err) = self.gui_config.save() {
                    log::error!("Failed to save GUI config: {err}");
                    self.show_toast(&format!("Failed to save window controls: {err}"));
                }
            }
            AppMsg::SavePreferences {
                config,
                vid,
                pid,
                da_log_level,
            } => {
                self.config = config;
                self.session.vid = vid;
                self.session.pid = pid;
                self.session.da_log_level = da_log_level;
                match self.config.save() {
                    Ok(()) => {
                        log::info!("Saved Auth & Preferences configuration.");
                        self.show_toast("Preferences saved.");
                    }
                    Err(err) => {
                        log::error!("Failed to save config: {err}");
                        self.show_toast(&format!("Failed to save config: {err}"));
                    }
                }
            }
            AppMsg::SetPortBackend(backend) => {
                self.session.port_backend = backend;
            }
            AppMsg::SetUsbLog(enabled) => {
                self.session.usb_log = enabled;
            }
            AppMsg::SelectSessionFile { slot, path } => match slot {
                SessionFileSlot::Da => {
                    let result = da_validator::validate_da_file(&path);
                    let valid = matches!(result.state, FileValidationState::Valid { .. });
                    if let FileValidationState::Invalid { ref reason } = result.state {
                        log::warn!("DA validation failed ({}): {reason}", path.display());
                        self.show_toast(&format!("Invalid DA file: {reason}"));
                    } else {
                        log::info!("Loaded valid DA binary: {}", path.display());
                        self.status_banner =
                            "Download Agent validated. Click Enter DA Mode to connect.".to_string();
                    }
                    self.session.da_path = Some(path);
                    self.session.da_bytes = valid.then_some(result.bytes);
                    self.session.da_state = result.state;
                }
                SessionFileSlot::Preloader => {
                    let result = pl_validator::validate_preloader_file(&path);
                    let valid = matches!(result.state, FileValidationState::Valid { .. });
                    if let FileValidationState::Invalid { ref reason } = result.state {
                        log::warn!("Preloader validation failed ({}): {reason}", path.display());
                        self.show_toast(&format!("Invalid Preloader file: {reason}"));
                    } else {
                        log::info!("Loaded valid Preloader binary: {}", path.display());
                    }
                    self.session.preloader_path = Some(path);
                    self.session.preloader_bytes = valid.then_some(result.bytes);
                    self.session.preloader_state = result.state;
                }
                SessionFileSlot::Auth => {
                    let result = auth_validator::validate_auth_file(&path);
                    let valid = matches!(result.state, FileValidationState::Valid { .. });
                    if let FileValidationState::Invalid { ref reason } = result.state {
                        log::warn!("Auth validation failed ({}): {reason}", path.display());
                        self.show_toast(&format!("Invalid Auth file: {reason}"));
                    } else {
                        log::info!("Loaded valid Auth file: {}", path.display());
                    }
                    self.session.auth_path = Some(path);
                    self.session.auth_bytes = valid.then_some(result.bytes);
                    self.session.auth_state = result.state;
                }
            },
            AppMsg::ClearSessionFile(slot) => match slot {
                SessionFileSlot::Da => {
                    self.session.da_path = None;
                    self.session.da_bytes = None;
                    self.session.da_state = FileValidationState::Unset;
                    self.status_banner =
                        "Select a valid Download Agent binary to begin.".to_string();
                }
                SessionFileSlot::Preloader => {
                    self.session.preloader_path = None;
                    self.session.preloader_bytes = None;
                    self.session.preloader_state = FileValidationState::Unset;
                }
                SessionFileSlot::Auth => {
                    self.session.auth_path = None;
                    self.session.auth_bytes = None;
                    self.session.auth_state = FileValidationState::Unset;
                }
            },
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
            AppMsg::FocusPartitionSearch => {
                if !self.busy
                    && self.route == WorkspaceRoute::Partitions
                    && self.connection_state.is_connected()
                {
                    self.partition_search.focus_search();
                }
            }
            AppMsg::SetSearchQuery(query) => {
                if !self.busy {
                    self.search_query = query;
                }
            }
            AppMsg::TogglePartitionSelected { name, selected } => {
                if self.busy {
                    return;
                }
                if let Some(row) = self.partitions.iter_mut().find(|r| r.name == name) {
                    row.selected = selected;
                }
            }
            AppMsg::SelectAllFiltered(selected) => {
                if self.busy {
                    return;
                }
                let needle = self.search_query.trim().to_ascii_lowercase();
                for row in &mut self.partitions {
                    if needle.is_empty() || row.name.to_ascii_lowercase().contains(&needle) {
                        row.selected = selected;
                    }
                }
            }
            AppMsg::RequestReadSelected => {
                let names = self.selected_partition_names();
                if !names.is_empty() {
                    sender.input(AppMsg::RequestReadPartitions(names));
                }
            }
            AppMsg::RequestWriteSelected => {
                let names = self.selected_partition_names();
                if !names.is_empty() {
                    sender.input(AppMsg::RequestWritePartitions(names));
                }
            }
            AppMsg::RequestEraseSelected => {
                let names = self.selected_partition_names();
                if !names.is_empty() {
                    sender.input(AppMsg::RequestErasePartitions(names));
                }
            }
            AppMsg::RequestReadPartitions(names) => {
                if self.busy || !self.connection_state.is_connected() || names.is_empty() {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title("Select Output Directory for Partition Dump")
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.select_folder(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(folder) = res
                        && let Some(output_dir) = folder.path()
                    {
                        sender.input(AppMsg::DispatchReadPartitions { names, output_dir });
                    }
                });
            }
            AppMsg::DispatchReadPartitions { names, output_dir } => {
                self.worker.send(WorkerInput::ReadPartitions {
                    partition_names: names,
                    output_dir,
                });
            }
            AppMsg::RequestDumpAll => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title("Select Output Directory for Full Dump (excluding userdata)")
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.select_folder(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(folder) = res
                        && let Some(output_dir) = folder.path()
                    {
                        sender.input(AppMsg::DispatchDumpAll { output_dir });
                    }
                });
            }
            AppMsg::DispatchDumpAll { output_dir } => {
                self.worker
                    .send(WorkerInput::DumpAllPartitions { output_dir });
            }
            AppMsg::RequestErasePartitions(names) => {
                if self.busy || !self.connection_state.is_connected() || names.is_empty() {
                    return;
                }
                let targets: Vec<DestructiveTarget> = names
                    .iter()
                    .filter_map(|name| {
                        self.partitions
                            .iter()
                            .find(|r| r.name.eq_ignore_ascii_case(name))
                            .map(|row| DestructiveTarget {
                                name: row.name.clone(),
                                address: row.address,
                                size: row.size,
                                section: row.section.clone(),
                                source_note: None,
                            })
                    })
                    .collect();

                if targets.is_empty() {
                    return;
                }

                let heading = if targets.len() == 1 {
                    format!("Erase Partition '{}'?", targets[0].name)
                } else {
                    format!("Erase {} Selected Partitions?", targets.len())
                };

                let prompt = DestructivePrompt {
                    heading,
                    body: "Erasing flash partitions permanently destroys existing data on the device and cannot be undone.".to_string(),
                    confirm_label: "Erase Partitions".to_string(),
                    backend_note: "Executes dev.erase_partition() and reloads the GPT table afterwards.".to_string(),
                    targets,
                };

                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchErasePartitions { names });
                });
            }
            AppMsg::DispatchErasePartitions { names } => {
                self.worker
                    .send(WorkerInput::ErasePartitions { partition_names: names });
            }
            AppMsg::RequestWritePartitions(names) => {
                if self.busy || !self.connection_state.is_connected() || names.is_empty() {
                    return;
                }

                if names.len() == 1 {
                    let part_name = names[0].clone();
                    let dialog = gtk4::FileDialog::builder()
                        .title(format!("Select Image File for '{part_name}'"))
                        .modal(true)
                        .build();
                    let sender = sender.clone();
                    dialog.open(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                        if let Ok(file) = res
                            && let Some(image_path) = file.path()
                        {
                            sender.input(AppMsg::ConfirmWritePartitions {
                                items: vec![PartitionWritePlan {
                                    partition_name: part_name,
                                    image_path,
                                }],
                            });
                        }
                    });
                } else {
                    let dialog = gtk4::FileDialog::builder()
                        .title("Select Directory Containing <partition>.bin Images")
                        .modal(true)
                        .build();
                    let sender = sender.clone();
                    dialog.select_folder(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                        if let Ok(folder) = res
                            && let Some(dir) = folder.path()
                        {
                            let items: Vec<PartitionWritePlan> = names
                                .iter()
                                .filter_map(|name| {
                                    let bin_path = dir.join(format!("{name}.bin"));
                                    if bin_path.exists() {
                                        return Some(PartitionWritePlan {
                                            partition_name: name.clone(),
                                            image_path: bin_path,
                                        });
                                    }
                                    let img_path = dir.join(format!("{name}.img"));
                                    if img_path.exists() {
                                        return Some(PartitionWritePlan {
                                            partition_name: name.clone(),
                                            image_path: img_path,
                                        });
                                    }
                                    None
                                })
                                .collect();
                            sender.input(AppMsg::ConfirmWritePartitions { items });
                        }
                    });
                }
            }
            AppMsg::ConfirmWritePartitions { items } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                if items.is_empty() {
                    self.show_toast("No matching <partition>.bin or .img files found for the selected partitions.");
                    return;
                }

                let targets: Vec<DestructiveTarget> = items
                    .iter()
                    .filter_map(|plan| {
                        self.partitions
                            .iter()
                            .find(|r| r.name.eq_ignore_ascii_case(&plan.partition_name))
                            .map(|row| DestructiveTarget {
                                name: row.name.clone(),
                                address: row.address,
                                size: row.size,
                                section: row.section.clone(),
                                source_note: plan
                                    .image_path
                                    .file_name()
                                    .map(|f| f.to_string_lossy().into_owned()),
                            })
                    })
                    .collect();

                if targets.is_empty() {
                    return;
                }

                let heading = if targets.len() == 1 {
                    format!("Write Image to '{}'?", targets[0].name)
                } else {
                    format!("Write {} Selected Partitions?", targets.len())
                };

                let prompt = DestructivePrompt {
                    heading,
                    body: "Flashing overwrites the target partitions on device storage. Verify each source image before continuing.".to_string(),
                    confirm_label: "Write Partitions".to_string(),
                    backend_note: "Executes dev.write_partition() and reloads the GPT table afterwards.".to_string(),
                    targets,
                };

                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchWritePartitions { items });
                });
            }
            AppMsg::DispatchWritePartitions { items } => {
                self.worker.send(WorkerInput::WritePartitions { items });
            }
            AppMsg::RequestWriteAll => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title("Select Input Directory for Write All (<partition>.bin)")
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.select_folder(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(folder) = res
                        && let Some(input_dir) = folder.path()
                    {
                        sender.input(AppMsg::ConfirmWriteAll { input_dir });
                    }
                });
            }
            AppMsg::ConfirmWriteAll { input_dir } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let targets: Vec<DestructiveTarget> = self
                    .partitions
                    .iter()
                    .filter(|row| row.size > 0)
                    .filter_map(|row| {
                        let candidate = input_dir.join(format!("{}.bin", row.name));
                        if candidate.exists() {
                            Some(DestructiveTarget {
                                name: row.name.clone(),
                                address: row.address,
                                size: row.size,
                                section: row.section.clone(),
                                source_note: Some(format!("{}.bin", row.name)),
                            })
                        } else {
                            None
                        }
                    })
                    .collect();

                if targets.is_empty() {
                    self.show_toast(&format!(
                        "No matching <partition>.bin files found in {}",
                        input_dir.display()
                    ));
                    return;
                }

                let prompt = DestructivePrompt {
                    heading: format!("Write All {} Matching Partitions?", targets.len()),
                    body: format!(
                        "Every matching <partition>.bin file in {} will be flashed to the device.",
                        input_dir.display()
                    ),
                    confirm_label: "Write All Partitions".to_string(),
                    backend_note: "Executes dev.write_partition() sequentially and reloads GPT afterwards.".to_string(),
                    targets,
                };

                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchWriteAll { input_dir });
                });
            }
            AppMsg::DispatchWriteAll { input_dir } => {
                self.worker
                    .send(WorkerInput::WriteAllPartitions { input_dir });
            }
            AppMsg::LoadScatterFile(path) => {
                if self.busy {
                    return;
                }
                match scatter_validator::parse_scatter_file(&path) {
                    Ok(doc) => {
                        log::info!(
                            "Loaded {} scatter file {} ({} entries, {} flashable)",
                            doc.format_label,
                            path.display(),
                            doc.total_count(),
                            doc.flashable_count()
                        );
                        self.scatter_doc = Some(doc);
                        self.scatter_error = None;
                    }
                    Err(err) => {
                        log::warn!("Scatter parse failed ({}): {err}", path.display());
                        self.scatter_doc = None;
                        self.scatter_error = Some(err.clone());
                        self.show_toast(&err);
                    }
                }
            }
            AppMsg::ClearScatterFile => {
                if !self.busy {
                    self.scatter_doc = None;
                    self.scatter_error = None;
                }
            }
            AppMsg::ToggleScatterEntry { index, selected } => {
                if self.busy {
                    return;
                }
                if let Some(ref mut doc) = self.scatter_doc
                    && let Some(entry) = doc.entries.get_mut(index)
                    && entry.is_flashable()
                {
                    entry.selected = selected;
                }
            }
            AppMsg::SetAllScatterSelected(selected) => {
                if self.busy {
                    return;
                }
                if let Some(ref mut doc) = self.scatter_doc {
                    for entry in &mut doc.entries {
                        entry.selected = selected && entry.is_flashable();
                    }
                }
            }
            AppMsg::RequestFlashScatter => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let Some(ref doc) = self.scatter_doc else {
                    self.show_toast("Load a scatter file first.");
                    return;
                };

                let mut items = Vec::new();
                let mut targets = Vec::new();
                for entry in &doc.entries {
                    if !entry.selected || !entry.is_flashable() {
                        continue;
                    }
                    if let Some(ref image_path) = entry.resolved_path {
                        let size = entry.effective_size();
                        items.push(ScatterFlashItem {
                            partition_name: entry.partition_name.clone(),
                            image_path: image_path.clone(),
                            address: entry.address,
                            size,
                        });
                        targets.push(DestructiveTarget {
                            name: entry.partition_name.clone(),
                            address: entry.address,
                            size,
                            section: entry.section.clone(),
                            source_note: entry.file_name.clone(),
                        });
                    }
                }

                if items.is_empty() {
                    self.show_toast("Select at least one flashable scatter partition.");
                    return;
                }

                let prompt = DestructivePrompt {
                    heading: format!("Flash {} Scatter Partition(s)?", targets.len()),
                    body: "Flashing scatter images overwrites device partitions permanently. Confirm the scatter definition and image files match this exact chipset."
                        .to_string(),
                    confirm_label: "Flash Selected".to_string(),
                    backend_note: "Executes dev.write_partition() for each checked scatter entry and reloads GPT afterwards."
                        .to_string(),
                    targets,
                };

                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchFlashScatter(items));
                });
            }
            AppMsg::DispatchFlashScatter(items) => {
                self.worker.send(WorkerInput::FlashScatterItems { items });
            }
            AppMsg::RequestReadRpmb {
                region,
                start_sector,
                num_sectors,
            } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let default_name = self
                    .devinfo
                    .as_ref()
                    .filter(|d| !d.soc_id_hex.is_empty() && !d.soc_id_hex.chars().all(|c| c == '0'))
                    .map(|d| format!("rpmb_{}.bin", d.soc_id_hex.to_ascii_lowercase()))
                    .unwrap_or_else(|| format!("rpmb_{}.bin", region.short_label().to_ascii_lowercase()));

                let dialog = gtk4::FileDialog::builder()
                    .title("Save RPMB Dump")
                    .initial_name(&default_name)
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.save(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(output_file) = file.path()
                    {
                        sender.input(AppMsg::DispatchReadRpmb {
                            region,
                            start_sector,
                            num_sectors,
                            output_file,
                        });
                    }
                });
            }
            AppMsg::DispatchReadRpmb {
                region,
                start_sector,
                num_sectors,
                output_file,
            } => {
                self.worker.send(WorkerInput::ReadRpmb {
                    region,
                    start_sector,
                    num_sectors,
                    output_file,
                });
            }
            AppMsg::RequestWriteRpmb {
                region,
                start_sector,
                num_sectors,
            } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title("Select RPMB Binary Image to Write")
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.open(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(input_file) = file.path()
                    {
                        sender.input(AppMsg::ConfirmWriteRpmb {
                            region,
                            start_sector,
                            num_sectors,
                            input_file,
                        });
                    }
                });
            }
            AppMsg::ConfirmWriteRpmb {
                region,
                start_sector,
                num_sectors,
                input_file,
            } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let file_name = input_file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| input_file.display().to_string());
                let range_note = match num_sectors {
                    Some(count) => format!("start sector {start_sector}, {count} sectors"),
                    None => format!("start sector {start_sector}, all remaining sectors"),
                };
                let estimated_size = num_sectors
                    .map(|c| c as u64 * penumbra::RPMB_FRAME_DATA_SZ as u64)
                    .or_else(|| {
                        self.devinfo
                            .as_ref()
                            .and_then(|d| d.storage.as_ref())
                            .map(|s| s.rpmb_size)
                    })
                    .unwrap_or(0);

                let prompt = DestructivePrompt {
                    heading: format!("Write RPMB Region {}?", region.short_label()),
                    body: "Overwriting RPMB alters authenticated security storage and increments hardware write counters. Ensure you have a verified backup before continuing."
                        .to_string(),
                    confirm_label: "Write RPMB".to_string(),
                    backend_note: "Executes dev.write_rpmb() using DA extensions.".to_string(),
                    targets: vec![DestructiveTarget {
                        name: format!("RPMB {}", region.short_label()),
                        address: start_sector as u64 * penumbra::RPMB_FRAME_DATA_SZ as u64,
                        size: estimated_size,
                        section: range_note,
                        source_note: Some(file_name),
                    }],
                };

                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchWriteRpmb {
                        region,
                        start_sector,
                        num_sectors,
                        input_file,
                    });
                });
            }
            AppMsg::DispatchWriteRpmb {
                region,
                start_sector,
                num_sectors,
                input_file,
            } => {
                self.worker.send(WorkerInput::WriteRpmb {
                    region,
                    start_sector,
                    num_sectors,
                    input_file,
                });
            }
            AppMsg::RequestEraseRpmb {
                region,
                start_sector,
                num_sectors,
            } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let range_note = match num_sectors {
                    Some(count) => format!("start sector {start_sector}, {count} sectors"),
                    None => format!("start sector {start_sector}, all remaining sectors"),
                };
                let estimated_size = num_sectors
                    .map(|c| c as u64 * penumbra::RPMB_FRAME_DATA_SZ as u64)
                    .or_else(|| {
                        self.devinfo
                            .as_ref()
                            .and_then(|d| d.storage.as_ref())
                            .map(|s| s.rpmb_size)
                    })
                    .unwrap_or(0);

                let prompt = DestructivePrompt {
                    heading: format!("Erase RPMB Region {}?", region.short_label()),
                    body: "Erasing RPMB permanently clears protected keystore, rollback, and lock data stored in this region. Always read and save a backup first."
                        .to_string(),
                    confirm_label: "Erase RPMB".to_string(),
                    backend_note: "Executes dev.erase_rpmb() using DA extensions.".to_string(),
                    targets: vec![DestructiveTarget {
                        name: format!("RPMB {}", region.short_label()),
                        address: start_sector as u64 * penumbra::RPMB_FRAME_DATA_SZ as u64,
                        size: estimated_size,
                        section: range_note,
                        source_note: None,
                    }],
                };

                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchEraseRpmb {
                        region,
                        start_sector,
                        num_sectors,
                    });
                });
            }
            AppMsg::DispatchEraseRpmb {
                region,
                start_sector,
                num_sectors,
            } => {
                self.worker.send(WorkerInput::EraseRpmb {
                    region,
                    start_sector,
                    num_sectors,
                });
            }
            AppMsg::RequestBootloaderAction(action) => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let (heading, body, confirm_label, state_note) = match action {
                    BootloaderAction::Unlock => (
                        "Unlock Bootloader (seccfg)?".to_string(),
                        "Unlocking disables verified boot protection and may erase user data on the next boot. Only continue if you have backed up all important data and understand the security risks."
                            .to_string(),
                        "Unlock Bootloader".to_string(),
                        "LockState::Unlock",
                    ),
                    BootloaderAction::Lock => (
                        "Lock Bootloader (seccfg)?".to_string(),
                        "Re-locking the bootloader re-enables verified boot checks. Locking while custom or modified firmware is installed can prevent the device from booting."
                            .to_string(),
                        "Lock Bootloader".to_string(),
                        "LockState::Lock",
                    ),
                };

                let prompt = DestructivePrompt {
                    heading,
                    body,
                    confirm_label,
                    backend_note: "Executes dev.set_seccfg_lock_state() using DA extensions."
                        .to_string(),
                    targets: vec![DestructiveTarget {
                        name: "seccfg".to_string(),
                        address: 0,
                        size: 0,
                        section: "DA Extensions".to_string(),
                        source_note: Some(state_note.to_string()),
                    }],
                };

                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchBootloaderAction(action));
                });
            }
            AppMsg::DispatchBootloaderAction(action) => {
                self.busy = true;
                self.bootloader_status = Some(format!("{} in progress...", action.label()));
                self.worker.send(WorkerInput::SetBootloaderLock { action });
            }
            AppMsg::RefreshStorageInfo => {
                if !self.busy && self.connection_state.is_connected() {
                    self.worker.send(WorkerInput::RefreshStorageInfo);
                }
            }
            AppMsg::CopyText { label, value } => {
                if let Some(display) = gdk::Display::default() {
                    display.clipboard().set_text(&value);
                    self.show_toast(&format!("Copied {label} to clipboard."));
                }
            }
            AppMsg::CopyAllDeviceInfo => {
                let Some(ref info) = self.devinfo else {
                    return;
                };
                let report = info.format_full_report(
                    self.connection_state,
                    self.port_name.as_deref(),
                    self.partitions.len(),
                );
                if let Some(display) = gdk::Display::default() {
                    display.clipboard().set_text(&report);
                    self.show_toast("Copied device info report to clipboard.");
                }
            }
            AppMsg::RequestReadOffset {
                section,
                address,
                length,
            } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let default_name = format!("offset_0x{address:X}_0x{length:X}.bin");
                let dialog = gtk4::FileDialog::builder()
                    .title("Save Raw Offset Dump")
                    .initial_name(&default_name)
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.save(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(output_file) = file.path()
                    {
                        sender.input(AppMsg::DispatchReadOffset {
                            section,
                            address,
                            length,
                            output_file,
                        });
                    }
                });
            }
            AppMsg::DispatchReadOffset {
                section,
                address,
                length,
                output_file,
            } => {
                self.worker.send(WorkerInput::ReadOffset {
                    section,
                    address,
                    length,
                    output_file,
                });
            }
            AppMsg::RequestPeekMemoryHex { address, length } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                self.busy = true;
                self.worker.send(WorkerInput::PeekMemory {
                    address,
                    length,
                    output_file: None,
                });
            }
            AppMsg::RequestPeekMemoryFile { address, length } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let default_name = format!("mem_0x{address:08X}_0x{length:X}.bin");
                let dialog = gtk4::FileDialog::builder()
                    .title("Save Memory Peek Dump")
                    .initial_name(&default_name)
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.save(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(output_file) = file.path()
                    {
                        sender.input(AppMsg::DispatchPeekMemoryFile {
                            address,
                            length,
                            output_file,
                        });
                    }
                });
            }
            AppMsg::DispatchPeekMemoryFile {
                address,
                length,
                output_file,
            } => {
                self.worker.send(WorkerInput::PeekMemory {
                    address,
                    length,
                    output_file: Some(output_file),
                });
            }
            AppMsg::RequestPeek32 { address } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                self.busy = true;
                self.worker.send(WorkerInput::PeekRegister32 { address });
            }
            AppMsg::RequestGetActiveSlot => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                self.busy = true;
                self.worker.send(WorkerInput::GetActiveSlot);
            }
            AppMsg::RequestDumpPgpt => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                self.busy = true;
                self.worker.send(WorkerInput::DumpPgpt);
            }
            AppMsg::RequestSavePgpt => {
                if self.pgpt_dump.is_none() || self.busy {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title("Save PGPT Table Dump")
                    .initial_name("pgpt.txt")
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.save(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(path) = file.path()
                    {
                        sender.input(AppMsg::ExportPgptToPath(path));
                    }
                });
            }
            AppMsg::ExportPgptToPath(path) => {
                if let Some(ref dump) = self.pgpt_dump {
                    match std::fs::write(&path, dump) {
                        Ok(()) => self.show_toast(&format!("Saved PGPT dump to {}", path.display())),
                        Err(err) => self.show_toast(&format!("Failed to save PGPT dump: {err}")),
                    }
                }
            }
            AppMsg::RequestReadDeviceKeys => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                self.busy = true;
                self.worker.send(WorkerInput::ReadDeviceKeys);
            }
            AppMsg::RequestReadEfuses => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title("Save eFuse Dump")
                    .initial_name("efuses.bin")
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.save(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(output_file) = file.path()
                    {
                        sender.input(AppMsg::DispatchReadEfuses { output_file });
                    }
                });
            }
            AppMsg::DispatchReadEfuses { output_file } => {
                self.busy = true;
                self.worker.send(WorkerInput::ReadEfuses { output_file });
            }
            AppMsg::RequestPatchDaFile => {
                if self.busy {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title("Select Input Download Agent Binary to Patch")
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.open(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(input_path) = file.path()
                    {
                        sender.input(AppMsg::SelectPatchDaOutput { input_path });
                    }
                });
            }
            AppMsg::SelectPatchDaOutput { input_path } => {
                let default_name = input_path
                    .file_stem()
                    .map(|stem| format!("{}_patched.bin", stem.to_string_lossy()))
                    .unwrap_or_else(|| "DA_patched.bin".to_string());
                let dialog = gtk4::FileDialog::builder()
                    .title("Save Patched Download Agent Binary")
                    .initial_name(&default_name)
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.save(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(output_path) = file.path()
                    {
                        sender.input(AppMsg::DispatchPatchDaFile {
                            input_path,
                            output_path,
                        });
                    }
                });
            }
            AppMsg::DispatchPatchDaFile {
                input_path,
                output_path,
            } => {
                self.busy = true;
                self.worker.send(WorkerInput::PatchDaFile {
                    input_path,
                    output_path,
                });
            }
            AppMsg::RequestWriteOffset {
                section,
                address,
                length,
            } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title(format!("Select Binary File for Write Offset 0x{address:X}"))
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.open(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(input_file) = file.path()
                    {
                        sender.input(AppMsg::ConfirmWriteOffset {
                            section,
                            address,
                            length,
                            input_file,
                        });
                    }
                });
            }
            AppMsg::ConfirmWriteOffset {
                section,
                address,
                length,
                input_file,
            } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let file_name = input_file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| input_file.display().to_string());
                let prompt = DestructivePrompt {
                    heading: format!("Write Raw Flash Offset 0x{address:X}?"),
                    body: "Writing directly to a raw flash offset bypasses partition boundaries and can corrupt GPT or bootloaders if the offset or length is wrong."
                        .to_string(),
                    confirm_label: "Write Offset".to_string(),
                    backend_note: "Executes dev.write_offset() and reloads GPT afterwards."
                        .to_string(),
                    targets: vec![DestructiveTarget {
                        name: format!("{} @ 0x{address:X}", section.short_label()),
                        address,
                        size: length,
                        section: section.short_label().to_string(),
                        source_note: Some(file_name),
                    }],
                };
                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchWriteOffset {
                        section,
                        address,
                        length,
                        input_file,
                    });
                });
            }
            AppMsg::DispatchWriteOffset {
                section,
                address,
                length,
                input_file,
            } => {
                self.worker.send(WorkerInput::WriteOffset {
                    section,
                    address,
                    length,
                    input_file,
                });
            }
            AppMsg::RequestEraseOffset {
                section,
                address,
                length,
            } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let prompt = DestructivePrompt {
                    heading: format!("Erase Raw Flash Offset 0x{address:X}?"),
                    body: "Erasing a raw flash range permanently destroys all data across the specified bytes without partition boundary checks."
                        .to_string(),
                    confirm_label: "Erase Offset".to_string(),
                    backend_note: "Executes dev.erase_offset() and reloads GPT afterwards."
                        .to_string(),
                    targets: vec![DestructiveTarget {
                        name: format!("{} @ 0x{address:X}", section.short_label()),
                        address,
                        size: length,
                        section: section.short_label().to_string(),
                        source_note: None,
                    }],
                };
                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchEraseOffset {
                        section,
                        address,
                        length,
                    });
                });
            }
            AppMsg::DispatchEraseOffset {
                section,
                address,
                length,
            } => {
                self.worker.send(WorkerInput::EraseOffset {
                    section,
                    address,
                    length,
                });
            }
            AppMsg::RequestPokeMemory { address } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title(format!("Select Binary Payload to Poke at 0x{address:08X}"))
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.open(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(input_file) = file.path()
                    {
                        sender.input(AppMsg::ConfirmPokeMemory {
                            address,
                            input_file,
                        });
                    }
                });
            }
            AppMsg::ConfirmPokeMemory {
                address,
                input_file,
            } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let size = std::fs::metadata(&input_file).map(|m| m.len()).unwrap_or(0);
                let file_name = input_file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| input_file.display().to_string());
                let prompt = DestructivePrompt {
                    heading: format!("Poke Memory at 0x{address:08X}?"),
                    body: "Writing arbitrary bytes to live SoC memory can crash the Download Agent or alter hardware state immediately."
                        .to_string(),
                    confirm_label: "Poke Memory".to_string(),
                    backend_note: "Executes dev.poke() using DA extensions.".to_string(),
                    targets: vec![DestructiveTarget {
                        name: format!("MEM 0x{address:08X}"),
                        address,
                        size,
                        section: "RAM / MMIO".to_string(),
                        source_note: Some(file_name),
                    }],
                };
                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchPokeMemory {
                        address,
                        input_file,
                    });
                });
            }
            AppMsg::DispatchPokeMemory {
                address,
                input_file,
            } => {
                self.worker.send(WorkerInput::PokeMemory {
                    address,
                    input_file,
                });
            }
            AppMsg::RequestPoke32 { address, value } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let prompt = DestructivePrompt {
                    heading: format!("Write Register 0x{address:08X}?"),
                    body: "Writing to a 32-bit hardware register changes SoC peripheral or security state immediately and may hang the session."
                        .to_string(),
                    confirm_label: "Write Register".to_string(),
                    backend_note: "Executes dev.write_register() using DA extensions.".to_string(),
                    targets: vec![DestructiveTarget {
                        name: format!("REG 0x{address:08X}"),
                        address: 0,
                        size: 0,
                        section: "32-bit Register".to_string(),
                        source_note: Some(format!("value = 0x{value:08X} ({value})")),
                    }],
                };
                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchPoke32 { address, value });
                });
            }
            AppMsg::DispatchPoke32 { address, value } => {
                self.busy = true;
                self.worker
                    .send(WorkerInput::PokeRegister32 { address, value });
            }
            AppMsg::RequestSetActiveSlot(slot) => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let prompt = DestructivePrompt {
                    heading: format!("Switch Active Boot Slot to {}?", slot.label()),
                    body: "Modifying BootControl in misc/para changes which OS slot boots on the next restart. Switching to an unpopulated or broken slot can cause a bootloop."
                        .to_string(),
                    confirm_label: format!("Switch to {}", slot.label()),
                    backend_note: "Updates BootControl metadata and writes to misc/para."
                        .to_string(),
                    targets: vec![DestructiveTarget {
                        name: "BootControl (misc / para)".to_string(),
                        address: 0,
                        size: 0,
                        section: "A/B Slot".to_string(),
                        source_note: Some(format!("target = {}", slot.label())),
                    }],
                };
                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchSetActiveSlot(slot));
                });
            }
            AppMsg::DispatchSetActiveSlot(slot) => {
                self.busy = true;
                self.worker.send(WorkerInput::SetActiveSlot(slot));
            }
            AppMsg::RequestFormatPartition { partition } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let matched = self
                    .partitions
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(&partition));
                let target = match matched {
                    Some(row) => DestructiveTarget {
                        name: row.name.clone(),
                        address: row.address,
                        size: row.size,
                        section: row.section.clone(),
                        source_note: Some("FULL FORMAT".to_string()),
                    },
                    None => DestructiveTarget {
                        name: partition.clone(),
                        address: 0,
                        size: 0,
                        section: "Active-slot lookup".to_string(),
                        source_note: Some("FULL FORMAT".to_string()),
                    },
                };

                let prompt = DestructivePrompt {
                    heading: format!("Permanently Format Partition '{}'?", partition),
                    body: "WARNING: Formatting permanently erases EVERY byte on this partition and cannot be undone. All user files, encryption keys, or system images stored in this partition will be lost."
                        .to_string(),
                    confirm_label: "Format Permanently".to_string(),
                    backend_note: "Resolves active A/B partition via dev.get_partition_active() and runs dev.erase_partition()."
                        .to_string(),
                    targets: vec![target],
                };
                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchFormatPartition { partition });
                });
            }
            AppMsg::DispatchFormatPartition { partition } => {
                self.worker.send(WorkerInput::FormatPartition { partition });
            }
            AppMsg::RequestWriteEfuses => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title("Select eFuse Input Binary (PERMANENT HARDWARE WRITE)")
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.open(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(input_file) = file.path()
                    {
                        sender.input(AppMsg::ConfirmWriteEfuses { input_file });
                    }
                });
            }
            AppMsg::ConfirmWriteEfuses { input_file } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let size = std::fs::metadata(&input_file).map(|m| m.len()).unwrap_or(0);
                let file_name = input_file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| input_file.display().to_string());
                let prompt = DestructivePrompt {
                    heading: "PERMANENT HARDWARE ACTION: Write eFuses?".to_string(),
                    body: "EXTREME WARNING: Blowing SoC eFuses is physically permanent and irreversible. Writing wrong data or writing back a read_efuses dump can permanently brick the device with no recovery path."
                        .to_string(),
                    confirm_label: "Blow eFuses Permanently".to_string(),
                    backend_note: "Executes dev.write_efuses() directly on hardware OTP fuses."
                        .to_string(),
                    targets: vec![DestructiveTarget {
                        name: "Hardware OTP eFuses".to_string(),
                        address: 0,
                        size,
                        section: "IRREVERSIBLE".to_string(),
                        source_note: Some(file_name),
                    }],
                };
                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchWriteEfuses { input_file });
                });
            }
            AppMsg::DispatchWriteEfuses { input_file } => {
                self.busy = true;
                self.worker.send(WorkerInput::WriteEfuses { input_file });
            }
            AppMsg::RequestXFlashRsc { partition } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title(format!("Select RSC Image for '{partition}'"))
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.open(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(input_file) = file.path()
                    {
                        sender.input(AppMsg::ConfirmXFlashRsc {
                            partition,
                            input_file,
                        });
                    }
                });
            }
            AppMsg::ConfirmXFlashRsc {
                partition,
                input_file,
            } => {
                if self.busy || !self.connection_state.is_connected() {
                    return;
                }
                let size = std::fs::metadata(&input_file).map(|m| m.len()).unwrap_or(0);
                let file_name = input_file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| input_file.display().to_string());
                let prompt = DestructivePrompt {
                    heading: format!("Flash XFlash RSC to '{partition}'?"),
                    body: "Flashing an RSC image overwrites the target partition using XFlash V5 protocol commands. Ensure the image matches your device."
                        .to_string(),
                    confirm_label: "Flash RSC".to_string(),
                    backend_note: "Executes xflash::set_rsc_info() via active V5 DA protocol."
                        .to_string(),
                    targets: vec![DestructiveTarget {
                        name: partition.clone(),
                        address: 0,
                        size,
                        section: "XFlash V5 RSC".to_string(),
                        source_note: Some(file_name),
                    }],
                };
                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchXFlashRsc {
                        partition,
                        input_file,
                    });
                });
            }
            AppMsg::DispatchXFlashRsc {
                partition,
                input_file,
            } => {
                self.worker.send(WorkerInput::XFlashRsc {
                    partition,
                    input_file,
                });
            }
            AppMsg::RequestCrashToBrom { exploit } => {
                if self.busy || self.connection_state.is_connected() {
                    return;
                }
                let mode_note = if exploit {
                    "Preloader crash -> BROM handshake -> BROM exploit"
                } else {
                    "Preloader crash -> BROM handshake"
                };
                let prompt = DestructivePrompt {
                    heading: "Crash Device from Preloader into BROM?".to_string(),
                    body: "This sends a crash payload to the Preloader port and waits for the device to re-enumerate in BootROM mode (0x0E8D:0x0003)."
                        .to_string(),
                    confirm_label: "Crash to BROM".to_string(),
                    backend_note: "Executes PlProtocol::send_da() crash trigger and port.reenumerate()."
                        .to_string(),
                    targets: vec![DestructiveTarget {
                        name: "USB Preloader Port".to_string(),
                        address: 0,
                        size: 0,
                        section: self.session.port_backend.short_label().to_string(),
                        source_note: Some(mode_note.to_string()),
                    }],
                };
                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchCrashToBrom { exploit });
                });
            }
            AppMsg::DispatchCrashToBrom { exploit } => {
                self.busy = true;
                self.worker.send(WorkerInput::CrashToBrom {
                    backend: self.session.port_backend,
                    vid: self.session.vid,
                    pid: self.session.pid,
                    exploit,
                });
            }
            AppMsg::RequestBootPreloader { jump_address, raw } => {
                if self.busy || self.connection_state.is_connected() {
                    return;
                }
                let dialog = gtk4::FileDialog::builder()
                    .title("Select Preloader or Raw Binary for BROM Boot")
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.open(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(path) = file.path()
                    {
                        sender.input(AppMsg::ConfirmBootPreloader {
                            file: path,
                            jump_address,
                            raw,
                        });
                    }
                });
            }
            AppMsg::ConfirmBootPreloader {
                file,
                jump_address,
                raw,
            } => {
                if self.busy || self.connection_state.is_connected() {
                    return;
                }
                let size = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
                let file_name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| file.display().to_string());
                let addr_note = jump_address
                    .map(|a| format!("jump = 0x{a:08X}"))
                    .unwrap_or_else(|| "jump = GFH header default".to_string());
                let prompt = DestructivePrompt {
                    heading: "Boot Preloader Payload in BROM?".to_string(),
                    body: "This runs the BROM exploit, uploads the selected payload to SRAM, and jumps directly to execution in BootROM."
                        .to_string(),
                    confirm_label: "Boot Payload".to_string(),
                    backend_note: "Executes PlProtocol::exploit(), send_da(), and jump_da()."
                        .to_string(),
                    targets: vec![DestructiveTarget {
                        name: file_name,
                        address: jump_address.unwrap_or(0) as u64,
                        size,
                        section: if raw { "Raw BROM" } else { "GFH Preloader" }.to_string(),
                        source_note: Some(addr_note),
                    }],
                };
                let sender = sender.clone();
                present_destructive_dialog(root, prompt, move || {
                    sender.input(AppMsg::DispatchBootPreloader {
                        file,
                        jump_address,
                        raw,
                    });
                });
            }
            AppMsg::DispatchBootPreloader {
                file,
                jump_address,
                raw,
            } => {
                self.busy = true;
                self.worker.send(WorkerInput::BootPreloader {
                    backend: self.session.port_backend,
                    vid: self.session.vid,
                    pid: self.session.pid,
                    file,
                    jump_address,
                    raw,
                });
            }
            AppMsg::CancelOperation => {
                if let Some(ref mut transfer) = self.active_transfer {
                    transfer.cancelling = true;
                }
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
                    self.content_stack
                        .set_visible_child_name(route_stack_name(self.route));
                }
                WorkerOutput::DeviceInfoUpdated(devinfo) => {
                    self.devinfo = Some(devinfo);
                    self.show_toast("Storage and device info refreshed.");
                }
                WorkerOutput::PartitionsUpdated(rows) => {
                    self.partitions = rows;
                }
                WorkerOutput::BootloaderLockUpdated { message, .. } => {
                    self.busy = false;
                    self.bootloader_status = Some(message.clone());
                    self.status_banner = message.clone();
                    self.show_toast(&message);
                }
                WorkerOutput::MemoryOutput { summary, dump } => {
                    self.busy = false;
                    self.memory_output = Some(dump);
                    self.show_toast(&summary);
                }
                WorkerOutput::ActiveSlotResult { slot, message } => {
                    self.busy = false;
                    self.active_slot = slot;
                    self.slot_message = Some(message.clone());
                    self.show_toast(&message);
                }
                WorkerOutput::PgptDumpResult { partitions, dump } => {
                    self.busy = false;
                    self.partitions = partitions;
                    self.pgpt_dump = Some(dump);
                    self.show_toast("Refreshed PGPT table.");
                }
                WorkerOutput::DeviceKeysResult { report } => {
                    self.busy = false;
                    self.keys_report = Some(report);
                    self.show_toast("Extracted device keys.");
                }
                WorkerOutput::ToolOutput { summary, detail } => {
                    self.busy = false;
                    self.tool_output = Some(detail);
                    self.show_toast(&summary);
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
                    self.bootloader_status = None;
                    self.memory_output = None;
                    self.active_slot = None;
                    self.slot_message = None;
                    self.pgpt_dump = None;
                    self.keys_report = None;
                    self.connection_state = DeviceConnectionState::Disconnected;
                    self.devinfo = None;
                    self.port_name = None;
                    self.partitions.clear();
                    self.route = WorkspaceRoute::Connection;
                    self.content_title.set_title(self.route.title());
                    self.content_stack
                        .set_visible_child_name(route_stack_name(self.route));
                }
            },
            AppMsg::LogReceived(entry) => {
                if self.log_entries.len() >= 2000 {
                    self.log_entries.remove(0);
                }
                self.log_entries.push(entry);
            }
            AppMsg::SetLogFilter(filter) => {
                self.log_filter = filter;
            }
            AppMsg::ClearLogs => {
                self.log_entries.clear();
                logger::clear_log_buffer();
            }
            AppMsg::CopyLogs => {
                let text: String = self
                    .log_entries
                    .iter()
                    .filter(|e| e.severity.matches_filter(self.log_filter))
                    .map(LogEntry::format_line)
                    .collect::<Vec<_>>()
                    .join("\n");
                if let Some(display) = gdk::Display::default() {
                    display.clipboard().set_text(&text);
                    self.show_toast("Copied visible logs to clipboard.");
                }
            }
            AppMsg::SaveLogs => {
                let dialog = gtk4::FileDialog::builder()
                    .title("Save Penumbra Log")
                    .initial_name("penumbra-gui.log")
                    .modal(true)
                    .build();
                let sender = sender.clone();
                dialog.save(Some(root), gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(path) = file.path()
                    {
                        sender.input(AppMsg::ExportLogsToPath(path));
                    }
                });
            }
            AppMsg::ExportLogsToPath(path) => {
                let filtered: Vec<LogEntry> = self
                    .log_entries
                    .iter()
                    .filter(|e| e.severity.matches_filter(self.log_filter))
                    .cloned()
                    .collect();
                match logger::export_entries_to_file(&path, &filtered) {
                    Ok(()) => {
                        self.show_toast(&format!("Saved log to {}", path.display()));
                    }
                    Err(err) => {
                        self.show_toast(&format!("Failed to save log: {err}"));
                    }
                }
            }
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
        let session_locked =
            self.busy || matches!(self.connection_state, DeviceConnectionState::Connecting);
        self.prefs_button.set_sensitive(!session_locked);
        if let Some(ref transfer) = self.active_transfer {
            self.content_title.set_subtitle(&format!(
                "{} ({}%)",
                transfer.operation_title,
                transfer.percent()
            ));
        } else if let Some(ref info) = self.devinfo {
            self.content_title.set_subtitle(&info.chipset_name);
        } else {
            self.content_title.set_subtitle("");
        }
        self.session_files.update(&self.session, session_locked);
        self.port_logging.update(&self.session, session_locked);
        self.devinfo_header.update(self.devinfo.as_ref());
        let selected_count = self.partitions.iter().filter(|row| row.selected).count();
        let needle = self.search_query.trim().to_ascii_lowercase();
        let visible_count = if needle.is_empty() {
            self.partitions.len()
        } else {
            self.partitions
                .iter()
                .filter(|row| row.name.to_ascii_lowercase().contains(&needle))
                .count()
        };
        self.partition_toolbar.update(
            selected_count,
            self.partitions.len(),
            self.connection_state.is_connected(),
            self.busy,
        );
        self.partition_search.update(
            &self.search_query,
            visible_count,
            self.partitions.len(),
            self.connection_state.is_connected(),
            self.busy,
        );
        let active_partition_name = self
            .active_transfer
            .as_ref()
            .and_then(|t| t.queue.get(t.current_index))
            .map(|q| q.name.as_str());
        self.transfer_card.update(self.active_transfer.as_ref());
        self.partition_table.update(
            &self.partitions,
            &self.search_query,
            self.connection_state.is_connected(),
            self.busy,
            active_partition_name,
        );
        self.log_drawer.update(
            self.logs_open,
            &self.log_entries,
            self.log_filter,
            self.session.da_log_level,
            self.session.usb_log,
        );
        self.secondary_views.scatter.update(
            self.scatter_doc.as_ref(),
            self.scatter_error.as_deref(),
            self.connection_state.is_connected(),
            self.busy,
        );
        self.secondary_views.rpmb.update(
            self.devinfo.as_ref(),
            self.connection_state.is_connected(),
            self.busy,
        );
        self.secondary_views.bootloader.update(
            self.devinfo.as_ref(),
            self.bootloader_status.as_deref(),
            self.connection_state.is_connected(),
            self.busy,
        );
        self.secondary_views.device_info.update(
            self.devinfo.as_ref(),
            self.connection_state,
            self.port_name.as_deref(),
            self.partitions.len(),
            self.busy,
        );
        self.secondary_views.advanced.update(
            self.devinfo.as_ref(),
            self.memory_output.as_deref(),
            self.active_slot,
            self.slot_message.as_deref(),
            self.pgpt_dump.as_deref(),
            self.keys_report.as_ref(),
            self.tool_output.as_deref(),
            self.connection_state.is_connected(),
            self.busy,
        );
    }
}
