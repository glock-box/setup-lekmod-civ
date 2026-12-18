use crate::custom::{self, CustomModpackRequest, CustomTarget};
use crate::installer::{default_data_dir, install, load_state, uninstall, InstallRequest, InstallState};
use crate::manifest::Manifest;
use crate::steam::{detect_civ5_path, validate_civ5_path};
use crate::ui_check::{detect_eui_folder, UiMode};
use eframe::egui;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

enum WorkerMsg {
    Log(String),
    Done(Result<String, String>),
}

pub struct InstallerApp {
    manifest: Manifest,
    manifest_source: String,
    data_dir: PathBuf,
    state: InstallState,

    civ5_path: String,
    selected_lekmod: String, // "" means don't change LEKMOD
    selected_maps: BTreeMap<String, bool>,
    remove_lekmap: bool,
    ui_mode: UiMode,

    local_lekmod_zip: String,
    local_lekmap_zip: String,

    custom_enabled: bool,
    custom_online: bool,
    custom_local: String,
    custom_url: String,
    custom_target: CustomTarget,

    busy: bool,
    status: String,
    status_is_err: bool,
    logs: Vec<String>,
    rx: Option<Receiver<WorkerMsg>>,
}

impl InstallerApp {
    pub fn new(manifest: Manifest, manifest_source: String, data_dir: PathBuf) -> Self {
        let state = load_state(&data_dir);
        let detected = if !state.civ5_path.is_empty()
            && validate_civ5_path(std::path::Path::new(&state.civ5_path)).is_ok()
        {
            state.civ5_path.clone()
        } else {
            detect_civ5_path()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        };

        let selected_lekmod = manifest
            .default_lekmod_id()
            .unwrap_or("")
            .to_string();

        let default_maps = manifest.default_lekmap_ids();
        let mut selected_maps = BTreeMap::new();
        for entry in &manifest.lekmap {
            let on = default_maps
                .iter()
                .any(|d| d.eq_ignore_ascii_case(&entry.id));
            selected_maps.insert(entry.id.clone(), on);
        }

        Self {
            manifest,
            manifest_source,
            data_dir,
            state,
            civ5_path: detected,
            selected_lekmod,
            selected_maps,
            remove_lekmap: false,
            ui_mode: UiMode::Auto,
            local_lekmod_zip: String::new(),
            local_lekmap_zip: String::new(),
            custom_enabled: false,
            custom_online: false,
            custom_local: String::new(),
            custom_url: String::new(),
            custom_target: CustomTarget::Dlc,
            busy: false,
            status: "Ready.".into(),
            status_is_err: false,
            logs: Vec::new(),
            rx: None,
        }
    }

    fn start_install(&mut self) {
        let civ5 = PathBuf::from(self.civ5_path.trim());
        if let Err(e) = validate_civ5_path(&civ5) {
            self.status = e;
            self.status_is_err = true;
            return;
        }

        let lekmod_id = if self.selected_lekmod.is_empty() {
            None
        } else {
            Some(self.selected_lekmod.clone())
        };

        let lekmap_ids: Vec<String> = if self.remove_lekmap {
            Vec::new()
        } else {
            self.manifest
                .lekmap
                .iter()
                .filter(|e| *self.selected_maps.get(&e.id).unwrap_or(&false))
                .map(|e| e.id.clone())
                .collect()
        };

        let local_lekmod_zip = if self.local_lekmod_zip.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(self.local_lekmod_zip.trim()))
        };

        let mut local_lekmap_zips = HashMap::new();
        if !self.local_lekmap_zip.trim().is_empty() && lekmap_ids.len() == 1 {
            local_lekmap_zips.insert(
                lekmap_ids[0].clone(),
                PathBuf::from(self.local_lekmap_zip.trim()),
            );
        }

        let custom_modpack = if self.custom_enabled {
            let source = if self.custom_online {
                self.custom_url.trim().to_string()
            } else {
                self.custom_local.trim().to_string()
            };
            if let Err(e) = custom::classify_source(&source) {
                self.status = e;
                self.status_is_err = true;
                return;
            }
            Some(CustomModpackRequest {
                source,
                target: self.custom_target,
            })
        } else {
            None
        };

        let req = InstallRequest {
            civ5_path: civ5,
            lekmod_id,
            lekmap_ids,
            remove_lekmap: self.remove_lekmap,
            ui_mode: self.ui_mode,
            skip_ui_check: false,
            local_lekmod_zip,
            local_lekmap_zips,
            data_dir: self.data_dir.clone(),
            custom_modpack: custom_modpack.clone(),
        };

        let manifest = self.manifest.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = "Installing...".into();
        self.status_is_err = false;
        self.logs.clear();
        if let Some(ref c) = custom_modpack {
            self.logs
                .push(format!("WARNING: custom modpack from {}. {}", c.source, custom::TRUST_WARNING));
        }

        std::thread::spawn(move || {
            let mut log_fn = |line: &str| {
                let _ = tx.send(WorkerMsg::Log(line.to_string()));
            };
            let res = install(&manifest, &req, &mut log_fn)
                .map(|()| "Install complete. Launch Civ V and check Multiplayer for LEKMOD.".to_string());
            let _ = tx.send(WorkerMsg::Done(res));
        });
    }

    fn start_uninstall(&mut self) {
        let civ5_override = if self.civ5_path.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(self.civ5_path.trim()))
        };
        let data_dir = self.data_dir.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = "Uninstalling & restoring backups...".into();
        self.status_is_err = false;
        self.logs.clear();

        std::thread::spawn(move || {
            let mut log_fn = |line: &str| {
                let _ = tx.send(WorkerMsg::Log(line.to_string()));
            };
            let res = uninstall(civ5_override.as_deref(), &data_dir, &mut log_fn)
                .map(|()| "Uninstall complete. Backed-up files restored.".to_string());
            let _ = tx.send(WorkerMsg::Done(res));
        });
    }
}

impl eframe::App for InstallerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(ref rx) = self.rx {
            let mut finished = false;
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    WorkerMsg::Log(line) => self.logs.push(line),
                    WorkerMsg::Done(res) => {
                        self.busy = false;
                        finished = true;
                        self.state = load_state(&self.data_dir);
                        match res {
                            Ok(msg) => {
                                self.status = msg;
                                self.status_is_err = false;
                            }
                            Err(err) => {
                                self.status = format!("Error: {err}");
                                self.status_is_err = true;
                            }
                        }
                    }
                }
            }
            if finished {
                self.rx = None;
            } else {
                ctx.request_repaint();
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
          egui::ScrollArea::vertical().id_salt("main_scroll").show(ui, |ui| {
            ui.heading("LEKMOD & Lekmap Installer for Civilization V");
            ui.label(
                egui::RichText::new(format!(
                    "Manifest: {}  |  Data: {}",
                    self.manifest_source,
                    self.data_dir.display()
                ))
                .small()
                .weak(),
            );

            if let Some(ref active) = self.state.active_lekmod {
                let maps: Vec<String> = self.state.installed_lekmaps.keys().cloned().collect();
                let maps_txt = if maps.is_empty() {
                    "none".to_string()
                } else {
                    maps.join(", ")
                };
                ui.label(
                    egui::RichText::new(format!(
                        "Currently managed: LEKMOD {} ({})  |  Lekmap: {}  |  Backups: {}",
                        active.id,
                        active.folder,
                        maps_txt,
                        self.state.backups.len()
                    ))
                    .small()
                    .color(egui::Color32::from_rgb(100, 190, 120)),
                );
            }

            ui.separator();

            // 1. Civ V Path
            ui.label(egui::RichText::new("1. Civilization V Folder").strong());
            ui.horizontal(|ui| {
                ui.add_enabled(
                    !self.busy,
                    egui::TextEdit::singleline(&mut self.civ5_path)
                        .desired_width(ui.available_width() - 155.0),
                );
                if ui.add_enabled(!self.busy, egui::Button::new("Detect")).clicked() {
                    if let Some(p) = detect_civ5_path() {
                        self.civ5_path = p.to_string_lossy().to_string();
                        self.status = "Detected Civilization V via Steam.".into();
                        self.status_is_err = false;
                    } else {
                        self.status = "Could not auto-detect Civ V; use Browse.".into();
                        self.status_is_err = true;
                    }
                }
                if ui.add_enabled(!self.busy, egui::Button::new("Browse...")).clicked() {
                    if let Some(folder) = rfd::FileDialog::new()
                        .set_title("Select Sid Meier's Civilization V folder")
                        .pick_folder()
                    {
                        self.civ5_path = folder.to_string_lossy().to_string();
                    }
                }
            });

            let path_check = validate_civ5_path(std::path::Path::new(self.civ5_path.trim()));
            match &path_check {
                Ok(()) => {
                    let eui = detect_eui_folder(std::path::Path::new(self.civ5_path.trim()));
                    let ui_note = match eui {
                        Some(f) => format!("Valid Civ V install (detected EUI: Assets\\DLC\\{f})"),
                        None => "Valid Civ V install (detected Standard UI)".to_string(),
                    };
                    ui.label(
                        egui::RichText::new(ui_note)
                            .small()
                            .color(egui::Color32::from_rgb(100, 190, 120)),
                    );
                }
                Err(msg) => {
                    ui.label(
                        egui::RichText::new(msg)
                            .small()
                            .color(egui::Color32::from_rgb(220, 100, 90)),
                    );
                }
            }

            ui.add_space(6.0);

            // 2. LEKMOD Version
            ui.label(egui::RichText::new("2. LEKMOD Version (one active at a time)").strong());
            ui.add_enabled_ui(!self.busy, |ui| {
                let selected_label = if self.selected_lekmod.is_empty() {
                    "Don't install / change LEKMOD".to_string()
                } else {
                    self.manifest
                        .find_lekmod(&self.selected_lekmod)
                        .map(|e| {
                            if e.release_date.is_empty() {
                                e.name.clone()
                            } else {
                                format!("{} ({})", e.name, e.release_date)
                            }
                        })
                        .unwrap_or_else(|| self.selected_lekmod.clone())
                };
                egui::ComboBox::from_id_salt("lekmod_version_combo")
                    .selected_text(selected_label)
                    .width(340.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.selected_lekmod,
                            String::new(),
                            "Don't install / change LEKMOD",
                        );
                        for entry in &self.manifest.lekmod {
                            let label = if entry.release_date.is_empty() {
                                entry.name.clone()
                            } else {
                                format!("{} ({})", entry.name, entry.release_date)
                            };
                            ui.selectable_value(&mut self.selected_lekmod, entry.id.clone(), label);
                        }
                    });
            });

            ui.add_space(6.0);

            // 3. Map Packs
            ui.label(egui::RichText::new("3. Map Packs (optional, Lekmap on by default)").strong());
            ui.add_enabled_ui(!self.busy, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for entry in &self.manifest.lekmap {
                        let checked = self.selected_maps.entry(entry.id.clone()).or_insert(false);
                        ui.add_enabled(
                            !self.remove_lekmap,
                            egui::Checkbox::new(checked, &entry.name),
                        );
                    }
                });
                ui.checkbox(
                    &mut self.remove_lekmap,
                    "Remove Lekmap packs installed by this installer",
                );
            });

            ui.add_space(6.0);

            // 4. UI Mode
            ui.label(egui::RichText::new("4. UI Setup (ui_check.bat)").strong());
            ui.add_enabled_ui(!self.busy, |ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.ui_mode, UiMode::Auto, UiMode::Auto.label());
                    ui.radio_value(&mut self.ui_mode, UiMode::Standard, UiMode::Standard.label());
                    ui.radio_value(&mut self.ui_mode, UiMode::Eui, UiMode::Eui.label());
                });
            });

            ui.add_space(4.0);

            // Advanced local zips
            ui.collapsing("Advanced: use already-downloaded local ZIP files", |ui| {
                ui.add_enabled_ui(!self.busy, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Local LEKMOD zip:");
                        ui.text_edit_singleline(&mut self.local_lekmod_zip);
                        if ui.button("Pick...").clicked() {
                            if let Some(f) = rfd::FileDialog::new()
                                .add_filter("ZIP", &["zip"])
                                .pick_file()
                            {
                                self.local_lekmod_zip = f.to_string_lossy().to_string();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Local Lekmap zip:");
                        ui.text_edit_singleline(&mut self.local_lekmap_zip);
                        if ui.button("Pick...").clicked() {
                            if let Some(f) = rfd::FileDialog::new()
                                .add_filter("ZIP", &["zip"])
                                .pick_file()
                            {
                                self.local_lekmap_zip = f.to_string_lossy().to_string();
                            }
                        }
                    });
                });
            });

            ui.add_space(6.0);

            // 5. Optional custom modpack
            ui.add_enabled_ui(!self.busy, |ui| {
                ui.checkbox(
                    &mut self.custom_enabled,
                    egui::RichText::new("Custom modpack (optional)").strong(),
                );
                if self.custom_enabled {
                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgb(120, 70, 0))
                        .inner_margin(egui::Margin::same(8))
                        .corner_radius(egui::CornerRadius::same(4))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(format!("WARNING: {}", custom::TRUST_WARNING))
                                    .strong()
                                    .size(16.0)
                                    .color(egui::Color32::from_rgb(255, 230, 120)),
                            );
                            ui.label(
                                egui::RichText::new(
                                    "Custom modpacks are not checked or verified by this installer.",
                                )
                                .color(egui::Color32::WHITE),
                            );
                        });

                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.custom_online, false, "Local folder or ZIP");
                        ui.radio_value(&mut self.custom_online, true, "Online URL");
                    });
                    if !self.custom_online {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.custom_local)
                                    .hint_text("Folder or .zip path")
                                    .desired_width(ui.available_width() - 230.0),
                            );
                            if ui.button("Browse Folder...").clicked() {
                                if let Some(f) = rfd::FileDialog::new()
                                    .set_title("Select custom modpack folder")
                                    .pick_folder()
                                {
                                    self.custom_local = f.to_string_lossy().to_string();
                                }
                            }
                            if ui.button("Browse ZIP...").clicked() {
                                if let Some(f) = rfd::FileDialog::new()
                                    .set_title("Select custom modpack ZIP")
                                    .add_filter("ZIP", &["zip"])
                                    .pick_file()
                                {
                                    self.custom_local = f.to_string_lossy().to_string();
                                }
                            }
                        });
                    } else {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.custom_url)
                                .hint_text("https://example.com/my-modpack.zip")
                                .desired_width(f32::INFINITY),
                        );
                    }
                    ui.horizontal(|ui| {
                        ui.label("Install into:");
                        ui.radio_value(
                            &mut self.custom_target,
                            CustomTarget::Dlc,
                            CustomTarget::Dlc.label(),
                        );
                        ui.radio_value(
                            &mut self.custom_target,
                            CustomTarget::Maps,
                            CustomTarget::Maps.label(),
                        );
                    });
                    let src = if self.custom_online {
                        self.custom_url.trim()
                    } else {
                        self.custom_local.trim()
                    };
                    if !src.is_empty() {
                        if let Err(e) = custom::classify_source(src) {
                            ui.label(
                                egui::RichText::new(e)
                                    .small()
                                    .color(egui::Color32::from_rgb(220, 100, 90)),
                            );
                        }
                    }
                }
            });

            ui.separator();

            // Action Buttons
            ui.horizontal(|ui| {
                let can_install = !self.busy && path_check.is_ok();
                if ui
                    .add_enabled(
                        can_install,
                        egui::Button::new(egui::RichText::new("Install / Switch").strong())
                            .min_size(egui::vec2(140.0, 32.0)),
                    )
                    .clicked()
                {
                    self.start_install();
                }

                let has_state = self.state.active_lekmod.is_some()
                    || !self.state.installed_lekmaps.is_empty()
                    || !self.state.backups.is_empty()
                || !self.state.custom_modpacks.is_empty();
                if ui
                    .add_enabled(
                        !self.busy && has_state,
                        egui::Button::new("Uninstall & Restore Backups")
                            .min_size(egui::vec2(190.0, 32.0)),
                    )
                    .clicked()
                {
                    self.start_uninstall();
                }

                if self.busy {
                    ui.spinner();
                }
            });

            ui.add_space(4.0);
            let status_color = if self.status_is_err {
                egui::Color32::from_rgb(220, 100, 90)
            } else {
                egui::Color32::from_rgb(130, 195, 255)
            };
            ui.label(egui::RichText::new(&self.status).color(status_color));

            ui.separator();
            ui.label(egui::RichText::new("Log").small().strong());
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for line in &self.logs {
                        ui.label(egui::RichText::new(line).monospace().small());
                    }
                });
          });
        });
    }
}

/// Pick a wgpu adapter: hardware first (discrete, integrated, virtual, other), then a
/// software/CPU adapter (Microsoft WARP on Windows). Only adapters that can present to
/// the window surface are considered.
fn select_adapter(
    adapters: &[eframe::wgpu::Adapter],
    surface: Option<&eframe::wgpu::Surface<'_>>,
) -> Result<eframe::wgpu::Adapter, String> {
    use eframe::wgpu::DeviceType;
    let supported = |a: &&eframe::wgpu::Adapter| match surface {
        Some(s) => a.is_surface_supported(s),
        None => true,
    };
    let rank = |a: &eframe::wgpu::Adapter| match a.get_info().device_type {
        DeviceType::DiscreteGpu => 0,
        DeviceType::IntegratedGpu => 1,
        DeviceType::VirtualGpu => 2,
        DeviceType::Other => 3,
        DeviceType::Cpu => 4,
    };
    let chosen = adapters
        .iter()
        .filter(supported)
        .min_by_key(|a| rank(a))
        .cloned();
    match chosen {
        Some(a) => Ok(a),
        None => {
            let seen: Vec<String> = adapters
                .iter()
                .map(|a| {
                    let i = a.get_info();
                    format!("{} ({:?}, {:?})", i.name, i.backend, i.device_type)
                })
                .collect();
            Err(format!(
                "no wgpu adapter can present to the window; adapters seen: [{}]",
                seen.join(", ")
            ))
        }
    }
}

pub fn run_gui(manifest: Manifest, manifest_source: String, data_dir: Option<PathBuf>) -> Result<(), String> {
    let data = data_dir.unwrap_or_else(default_data_dir);
    // wgpu renderer (Direct3D 12 on Windows). Hardware adapters are preferred; if none is
    // usable with the window surface (e.g. Windows VMs / CI runners whose only adapter is the
    // Microsoft Basic Render Driver / WARP, reported as DeviceType::Cpu), fall back to the
    // software adapter via native_adapter_selector.
    let mut create_new = eframe::egui_wgpu::WgpuSetupCreateNew::default();
    create_new.instance_descriptor.backends =
        eframe::wgpu::Backends::PRIMARY | eframe::wgpu::Backends::GL;
    create_new.power_preference = eframe::wgpu::PowerPreference::LowPower;
    create_new.native_adapter_selector = Some(std::sync::Arc::new(select_adapter));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([680.0, 720.0])
            .with_min_inner_size([540.0, 480.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(create_new),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "LEKMOD Installer for Civilization V",
        options,
        Box::new(move |_cc| Ok(Box::new(InstallerApp::new(manifest, manifest_source, data)))),
    )
    .map_err(|e| format!("GUI failed to start: {e}"))
}
