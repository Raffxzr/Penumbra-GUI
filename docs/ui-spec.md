# Penumbra-GUI UI Specification & Relm4 Handoff

Specification for the native Linux desktop GUI of **Penumbra-GUI** (GTK4 + Libadwaita, implemented in Rust with **Relm4**), built directly on the upstream `penumbra-mtk` (`core`) library and `antumbra` (`app`) workflows under the GNU AGPL-3.0-or-later license.

## 1. Design Direction & Tokens

- **Design Read (antislop DURING):** Native Linux hardware flashing tool for MediaTek BROM/Preloader/DA devices, rendered in authentic GNOME HIG / Libadwaita Dark (`ENERGY 1 / RHYTHM 2 / MOTION 1`).
- **Window Dimensions:** `1100 x 720` px logical desktop default (`AdwApplicationWindow`, outer corner radius `12px`). Wireframe PNGs are exported at `2x` scale (`2200 x 1440` px) for HiDPI review.
- **Spacing Scale (GNOME HIG):** `4px` micro, `8px` tight control gap, `12px` toolbar/card spacing, `16px` inner card padding, `24px` page clamp margins.
- **Typography:**
  - UI Chrome & Copy: `Adwaita Sans` (`11`, `12`, `13`, `14`, `16`, `22` px).
  - Hardware Identifiers, Offsets, Paths & Logs: `Adwaita Mono` (`11`, `12` px).
- **Logo Assets:** Sourced from `assets/logo/logo-primary.svg` (`20x20` px mark in sidebar headerbar; `64x64` px mark in `AdwStatusPage`).

### Verified Adwaita Dark Color Tokens (WCAG AA >= 4.5:1)

| Token / Role | Hex | Usage | Contrast Check |
|---|---|---|---|
| `@window_bg_color` | `#222226` | Main content pane background | Base surface |
| `@sidebar_bg_color` | `#2E2E32` | `AdwNavigationSplitView` sidebar & headerbar | Base secondary |
| `@card_bg_color` | `#303034` | `AdwPreferencesGroup` boxed lists & summary strip | Base card |
| `@dialog_bg_color` | `#36363A` | `AdwAlertDialog` modal surface | Elevated modal |
| Terminal Log Surface | `#18181B` | Live log drawer output (`GtkTextView`) | Distinct lower plane |
| Row / Card Border | `#3E3E44` | 1px subtle separators and inset outlines | Non-text divider |
| `@window_fg_color` | `#FFFFFF` | Primary labels, headings, button text | `15.85:1` on `#222226` |
| Secondary Label | `#B8B8C0` | Row subtitles, column headers, hints | `6.67:1` on `#303034` |
| Mono Log Text | `#D4D4DC` | Default live log lines and hex metadata | `12.02:1` on `#18181B` |
| Brand Suggested CTA | `#7C3AED` | Primary CTA (`Enter DA Mode`, `Read Selected`), active progress fill | `5.70:1` (`#FFFFFF` text) |
| Brand Text Accent | `#A78BFA` | Inline links (`Refresh GPT`), active progress label | `4.83:1` on `#303034` |
| Connected / Success | `#57E389` | Valid DA binary, `Connected (DA)` pill (`#203329` bg) | `8.14:1` on `#203329` |
| Waiting / Warning | `#F8E45C` | `Waiting for Device` pill (`#363120` bg) | `10.05:1` on `#363120` |
| Destructive Action | `#C01C28` | `destructive-action` buttons (`Erase Selected`, `Erase Partitions`) | `6.11:1` (`#FFFFFF` text) |
| Destructive Secondary | `#FF8A75` | Row `Erase` text (`#42272B` bg), `Write All` warning label | `5.72:1` on `#303034` |

### Purpose Notes (antislop R-31)

- **Dark theme default:** Hardware flashing tools are frequently used beside serial consoles and terminal sessions; Adwaita Dark keeps high-contrast hex tables and mono logs legible over long sessions.
- **Single deliberate accent:** Penumbra purple (`#7C3AED` / `#A78BFA`) is drawn from `assets/logo/logo-primary.svg` and reserved for the primary CTA, checked partition selection, and active transfer focus border.
- **Radius hierarchy:** `12px` for window and boxed list groups, `14px` for `AdwAlertDialog`, `6px` for standard buttons/inputs/sidebar rows, and `99px` strictly for the functional connection state pill and `AdwSwitch`.
- **Flat elevation:** Shadows are omitted on workspace cards and reserved exclusively for `AdwAlertDialog` over a `#00000090` backdrop scrim.

---

## 2. Wireframe Files

All source and exported artifacts live in `docs/wireframes/`:

- Source file: `docs/wireframes/penumbra-gui-wireframes.figcraft`
- Frame 1 (Waiting / Disconnected): `docs/wireframes/01-waiting-disconnected.png`
- Frame 2 (Connected & Main Workspace): `docs/wireframes/02-connected-workspace.png`
- Frame 3 (Active Operation & Live Log): `docs/wireframes/03-active-operation-log.png`
- Frame 4 (Destructive Confirmation Dialog): `docs/wireframes/04-confirmation-dialog.png`

---

## 3. Navigation Architecture (11 TUI Actions + Advanced CLI)

The sidebar (`GtkListBox` with `.navigation-sidebar` inside `AdwNavigationSplitView`) groups the **11 core TUI actions** from `app/src/pages/device/actions.rs` under **OPERATIONS**, while placing hardware inspection and the extra technical CLI subcommands under **INSPECT & TOOLS**:

| Sidebar Item | Section | Covered Backend Actions / Commands |
|---|---|---|
| `Connection` (pre-connect) | Top | Select DA / Preloader / Auth, Port Backend, USB DA Log, `Enter DA Mode` |
| `Partitions` | OPERATIONS | 5 TUI actions: `ReadPartition`, `WritePartition`, `ErasePartition`, `DumpAllPartitions`, `WriteAllPartitions` |
| `Scatter Flash` | OPERATIONS | 1 TUI action: `FlashScatter` (`.txt` / `.xml` scatter via `dev.flash_scatter`) |
| `RPMB` | OPERATIONS | 3 TUI actions: `ReadRpmb`, `WriteRpmb`, `EraseRpmb` (`RpmbRegion`, EMMC) |
| `Bootloader (seccfg)` | OPERATIONS | 2 TUI actions: `UnlockBootloader`, `LockBootloader` (`dev.set_seccfg_lock_state`) |
| `Device Info` | INSPECT & TOOLS | `DevInfoData` (`hw_code`, `chip`, `soc_id`, `meid`, `SBC/SLA/DAA`) + `storage-info` (`dev.get_storage()`) + `pgpt` |
| `Advanced (CLI)` | INSPECT & TOOLS | Grouped expandable sections for technical CLI subcommands (see Section 5) |

---

## 4. Frame-by-Frame Widget & Backend Mapping

### Frame 1: Waiting / Disconnected State (`01-waiting-disconnected.png`)

Displayed on launch and whenever `DeviceStatus::Disconnected` or `DeviceStatus::Connecting` is active. Device-dependent sidebar rows stay insensitive (`set_sensitive(false)`) until `DeviceEvent::Connected` arrives.

| UI Element | GTK4 / Libadwaita / Relm4 Widget | Backend Module / Call |
|---|---|---|
| Window Shell | `adw::ApplicationWindow` -> `adw::NavigationSplitView` (`sidebar-width-fraction` / fixed `260px`) | Root `AppModel` (`relm4::SimpleComponent` or `AsyncComponent`) |
| Sidebar HeaderBar | `adw::HeaderBar` (`show-end-title-buttons: false`) + `gtk::Image` (`logo-primary.svg`) + Preferences `gtk::Button` + `gtk::MenuButton` | Opens `PreferencesDialog` (`AntumbraConfig` from `app/src/config.rs`: Online Auth endpoint/username/password, VID/PID filter, DA log level) |
| Device Status Card | `gtk::Box` (`.card` inset) with status badge (`Waiting for Device` / `Connecting`) and port label | Reflects `DeviceStatus::{Disconnected, Connecting}` & `CliArgs::backend` (`penumbra::PortBackend`) |
| Navigation Sidebar | `gtk::ListBox` (`.navigation-sidebar`) with `Connection` active and device routes disabled | Route enum `WorkspaceRoute` |
| Content HeaderBar | `adw::HeaderBar` with centered `adw::WindowTitle("Connection")`, `gtk::ToggleButton("Logs")`, native CSD close button | Toggles bottom `gtk::Revealer` log drawer |
| Status Hero | `adw::StatusPage` (inside `adw::Clamp` max-width `580px`) with `logo-primary.svg` (`64px`), title, BROM/Preloader guidance, primary `.suggested-action` button (`Enter DA Mode`), secondary button (`Auth & Preferences`) | Validates `da_path.is_some()`, then spawns device worker via `worker::spawn(ConnectParams)` (`DeviceBuilder::new(port)`, `dev.init()`, `dev.enter_da_mode()`) |
| `Session Files` Group | `adw::PreferencesGroup` + 3x `adw::ActionRow` (`Download Agent (DA)`, `Preloader`, `Auth File`) with `gtk::Button("Browse...")` opening `gtk::FileDialog` | Validates selected binary immediately via `penumbra::hacc::{Da::try_read, Preloader::try_read, GfhFile::try_read + GfhType::ToolAuth}` (mirrors `app/src/pages/welcome.rs`) |
| `Port & Logging` Group | `adw::PreferencesGroup` + `adw::ComboRow` (`Auto`, `USB`, `Libusb`, `Serial`) + `adw::SwitchRow` (`USB DA Logging`) | Maps to `penumbra::PortBackend` (`--backend`) and `--usb-log` (`da.log`) |
| Collapsed Log Bar | `gtk::Box` bottom bar (`38px`) with latest log preview, active `DaLogLevel` label, and `Expand` trigger | Reads latest entry from `penumbra::log_buffer` / `app/src/logger.rs` |

---

### Frame 2: Connected & Main Workspace (`02-connected-workspace.png`)

Active once `DeviceEvent::Connected { devinfo, partitions }` and `DeviceStatus::Connected(ConnectionType::Da)` are received. Default landing route is **Partitions**, exposing all 5 partition TUI actions directly.

| UI Element | GTK4 / Libadwaita / Relm4 Widget | Backend Module / Call |
|---|---|---|
| Sidebar Connected Card | `gtk::Box` inset card: green `Connected (DA)` pill (`ConnectionType::{Brom, Preloader, Da}`), chipset marketing name (`SoC::marketing_seg_name`), HW code & storage summary | `DevInfoData::chip`, `DevInfoData::hw_code`, `dev.get_storage().total_size()` |
| Sidebar Navigation | `gtk::ListBox` (`.navigation-sidebar`) with `Partitions` active (`42` partition count badge) and all 6 sections enabled | `WorkspaceRoute::{Partitions, Scatter, Rpmb, Bootloader, DeviceInfo, Advanced}` |
| Sidebar Power Footer | `gtk::Box` with `gtk::MenuButton("Reboot")` (`Normal`, `HomeScreen`, `Fastboot`, `Meta`, `Test`) and `gtk::Button("Shutdown")` | `dev.reboot(BootMode::*)` (`app/src/cli/commands/device/reboot.rs`) and `dev.shutdown()` (`shutdown.rs`) |
| Partition Search | `gtk::SearchEntry` in `ContentHeaderBar` (`Filter partitions...`) | Filters `relm4::factory::FactoryVecDeque<PartitionRow>` by `Partition::name` |
| Device Summary Strip | `gtk::Box` (`.card`, horizontal `spaceBetween`) displaying `CHIPSET / HW CODE`, `SOC ID`, `MEID`, and `SECURITY CONFIG` (`SBC`, `SLA`, `DAA`) | `DevInfoData::{hw_code, soc_id, meid, sbc_enabled(), sla_enabled(), daa_enabled()}` (`core/src/devinfo.rs`) |
| Selected Actions Toolbar | Left group: `Read Selected (N)` (`.suggested-action`), `Write Selected`, `Erase Selected` (`.destructive-action`). Right group: `Dump All`, `Write All` | Maps 1:1 to `ReadPartition`, `WritePartition`, `ErasePartition`, `DumpAllPartitions` (skips `userdata` by default), `WriteAllPartitions` (`app/src/pages/device/actions.rs`). `Write`, `Erase`, and `Write All` open `AdwAlertDialog` first |
| GPT Partition Table | `gtk::ScrolledWindow` + `gtk::ListBox` (or `gtk::ColumnView` / Relm4 `FactoryVecDeque`) inside `.card` boxed container: Checkbox, `Partition::name`, `Start Offset` (hex), `Size` (`human_bytes`), `Section` (`USER` / `BOOT1`), inline `Read` / `Write` / `Erase` buttons | Populated from `dev.partitions()` (`pgpt.rs`). Inline actions target that single partition without altering multi-selection |
| Table Footer | `gtk::Box` (`40px`): selection count + byte total + `Dump All` hint, right `Refresh GPT` flat link button | Calls `dev.devinfo().set_partitions(vec![])` + `dev.partitions()` (mirrors `DeviceEvent::PartitionsChanged`) |

---

### Frame 3: Active Operation & Live Log (`03-active-operation-log.png`)

Shown whenever `DeviceEvent::ProgressStart` or `DeviceEvent::ActivityChanged` puts the worker into a busy state (`Activity::{UploadingDa, Flashing, Reading, Erasing}`). All navigation switching, power controls, and partition actions are disabled while `busy == true` to prevent conflicting USB/DA commands.

| UI Element | GTK4 / Libadwaita / Relm4 Widget | Backend Module / Call |
|---|---|---|
| Sidebar Busy State | Status pill updates to `Busy: Flashing (DA)`; active `Partitions` row displays live percentage (`68%`); other sidebar rows and `Reboot`/`Shutdown` set `sensitive = false` | `DeviceEvent::ActivityChanged(Activity)` + `DevicePage::busy` lock semantics |
| Active Transfer Card | `gtk::Box` (`.card`, subtle `#7C3AED` active focus stroke) with operation title (`Activity::Display`), source/destination path, `Item X of Y` badge, and `Cancel` button | Title from `Activity::Flashing { partition }`; `Cancel` sends `DeviceCommand::Cancel` to worker |
| Progress Bar & Metrics | `gtk::ProgressBar` (`set_fraction(written / total)`) + mono metrics row (`written / total (%)`, MB/s throughput, elapsed, ETA) | Driven by `DeviceEvent::ProgressStart`, `DeviceEvent::ProgressUpdate { written, total, message }`, `DeviceEvent::ProgressFinish` |
| Queue Summary Box | `gtk::Box` inset listing active and queued partitions with offsets and per-item state (`Flashing... 68%`, `Queued`) | Maintained in GUI state from the selected partition batch passed to `WritePartition` / `ReadPartition` / `ErasePartition` |
| Locked Partition Preview | Dimmed (`opacity: 0.55`, `sensitive: false`) partition list preview below the transfer card marking active vs queued rows | Prevents accidental clicks while keeping spatial context |
| Expanded Live Log Drawer | `gtk::Revealer` (slide-up, `260px` default height, resizable via `gtk::Paned`) with `#18181B` surface and `Logs` headerbar toggle active | Captures `log` crate output (`app/src/logger.rs`) and optional USB DA stream (`--usb-log` / `da.log`) |
| Log Drawer Toolbar | `gtk::Box`: `All / Info / Warn / Error` linked toggle buttons (`.linked`), `da.log: ON` status tag when `--usb-log` is enabled, `Copy` (clipboard), `Save...` (`gtk::FileDialog`), `Clear`, `Collapse` | Filters in-memory ring buffer; `Save...` writes log file similar to `antumbra.log` |
| Log Output View | `gtk::ScrolledWindow` + `gtk::TextView` (`editable: false`, `monospace: true`, `Adwaita Mono 11px`) with auto-scroll to bottom and level color tags | Displays timestamped `[INFO]`, `[DEBUG]`, `[WARN]`, `[ERROR]` lines with text level prefixes (never color-only) |

---

### Frame 4: Destructive Action Confirmation (`04-confirmation-dialog.png`)

Modal safety gate rendered using `adw::AlertDialog` before executing any destructive or flash-modifying operation (`ErasePartition`, `WritePartition`, `WriteAllPartitions`, `FlashScatter`, `WriteRpmb`, `EraseRpmb`, `LockBootloader`, `UnlockBootloader`, `write-offset`, `erase-offset`, `format`, `efuse write`).

| UI Element | GTK4 / Libadwaita / Relm4 Widget | Backend Module / Call |
|---|---|---|
| Modal Backdrop & Dialog | `adw::AlertDialog::new(Some(heading), Some(body))` presented on `adw::ApplicationWindow` (traps focus, closes on `Esc`, restores focus to trigger button) | Built-in Libadwaita modal dialog lifecycle |
| Warning Icon & Heading | Custom extra child / dialog header with circular warning badge and clear count heading (`Erase 2 Selected Partitions?`) | Dynamic title per action (e.g., `Write 2 Partitions?`, `Unlock Bootloader (seccfg)?`, `Erase RPMB Region 0?`) |
| Extra Child Summary Box | `adw::AlertDialog::set_extra_child(Some(&summary_box))` listing target partition names, hex offsets, sizes, storage sections, and backend call note | Read directly from selected `Vec<Partition>` before dispatching `DeviceCommand::RunAction` |
| Response Buttons | `add_response("cancel", "Cancel")` (default response, focused by default) + `add_response("confirm", "Erase Partitions")` with `adw::ResponseAppearance::Destructive` | Confirm dispatches `DeviceCommand::RunAction(...)` -> `dev.erase_partition(&name, cb)` and triggers GPT reload (`action.changes_layout() == true`) |

---

## 5. Additional Views Mapped to Remaining Features

To keep the primary workspace clean while giving full coverage of audited `penumbra` capabilities, the remaining sidebar routes map directly to Libadwaita `AdwPreferencesPage` / `AdwPreferencesGroup` patterns:

### A. Primary TUI Action Routes (under `OPERATIONS`)

1. **Scatter Flash (`FlashScatter` / `antumbra scatter`)**
   - `AdwPreferencesGroup` ("Scatter File"): `AdwActionRow` with `Browse...` (`*.txt`, `*.xml`), parsed partition preview table (file path, exists/missing check via `ScatterFiles`), and `.destructive-action` CTA `Flash Scatter Firmware` (gated by `AdwAlertDialog`).
2. **RPMB (`ReadRpmb`, `WriteRpmb`, `EraseRpmb` / `antumbra rpmb`)**
   - `AdwPreferencesGroup` ("RPMB Storage"): displays `storage.get_rpmb_size()` (EMMC only), optional `region` (`R0`), `start_sector`, `num_sectors` (`AdwSpinRow` / `AdwEntryRow`), plus `Read RPMB` (`.suggested-action`, saves `rpmb_<socid>.bin`), `Write RPMB`, and `Erase RPMB` (`.destructive-action` with `AdwAlertDialog`).
3. **Bootloader (`UnlockBootloader`, `LockBootloader` / `antumbra seccfg`)**
   - `AdwPreferencesGroup` ("Bootloader Lock State"): explicit warning banner (`Requires DA extensions on vulnerable or unfused devices`), two clear action rows: `Unlock Bootloader` (`LockState::Unlock`) and `Lock Bootloader` (`LockState::Lock`), both gated by `AdwAlertDialog`.

### B. `Device Info` & `Advanced (CLI)` Routes (under `INSPECT & TOOLS`)

1. **Device Info (`DevInfoData` + `storage-info` + `pgpt`)**
   - `AdwPreferencesGroup` ("SoC & Security"): full copyable `HW Code`, `HW Subcode`, `HW/SW Ver`, `Chip Name`, full 64-char `SOC ID`, full 32-char `MEID`, `SBC`, `SLA`, `DAA`.
   - `AdwPreferencesGroup` ("Storage Info", calls `dev.get_storage()`): `StorageKind` (eMMC/UFS), `total_size`, `block_size`, `PL1`, `PL2`, `USER`, `RPMB` sizes.
2. **Advanced (CLI)** (organized into collapsible `AdwExpanderRow` groups inside `AdwPreferencesPage` so novice users never hit raw hex tools by accident):
   - **Raw Offset Flash:** `read-offset` (`ro`), `write-offset` (`wo`), `erase-offset` (`eo`) with hex `AdwEntryRow` (`address`, `length`) + file chooser.
   - **Memory & Registers (DA Extensions):** `peek` (address, length, output file), `poke` (address, input file), `peek32` (`rr`/`rw`, 4-byte aligned register read), `poke32` (`wr`/`ww`, register write).
   - **A/B Boot Slots:** `get-active-slot` (`getslot` via `dev.get_bootctrl()`) and `set-active-slot` (`setslot`, Slot `A` / `B`).
   - **Low-Level Stage & Recovery:** `crash` (`--exploit`, Preloader mode only), `boot-pl` (`plstage`, preloader file, optional hex jump address, `--raw`), `xflash` (`set_rsc_info` / `RscFlashArgs`), `download` (`dl`, stock firmware on locked bootloader) / `upload` (`up`) / `format` (`ft`).
   - **Keys & eFuse:** `keys` (read device keys/pubk/hrid), `efuse read`, and `efuse write` (requires explicit two-step typed confirmation in `AdwAlertDialog`, matching CLI `--confirm --iamawareoftherisks`).
   - **Offline Utility:** `patch-da` (`patchda`, input DA -> output patched DA, available even while disconnected).

---

## 6. Relm4 Implementation Architecture Notes

- **Crate Layout Suggestion:** Add a new workspace member `gui/` (binary `penumbra-gui`, depending on `penumbra-mtk` from `../core`, `relm4 = "0.9"` / `"0.10"`, `gtk4`, `libadwaita`) while keeping `app/` (`antumbra` CLI/TUI) untouched.
- **Thread Bridge:** Keep `penumbra::Device` on a dedicated `std::thread` worker (reusing the channel pattern in `app/src/pages/device/worker.rs`) wrapped in a Relm4 `Worker` / `WorkerController`, forwarding `DeviceEvent` variants into `AppMsg` without blocking the GTK4 main loop.
- **Keyboard & Accessibility (GNOME HIG / R-32 / R-39):**
  - `Ctrl+F` focuses `GtkSearchEntry` on `Partitions`; `Ctrl+L` toggles the Live Log drawer; `Ctrl+,` opens Preferences; `Esc` dismisses `AdwAlertDialog` and returns focus to the triggering button.
  - Every icon-only headerbar button (`Preferences`, `Primary Menu`) must set `tooltip-text` and `gtk::AccessibleProperty::Label`.
  - Every status indicator combines color with explicit text (`Waiting for Device`, `Connected (DA)`, `Busy: Flashing (DA)`, `[INFO]`, `[DEBUG]`, `[ERROR]`).
