use super::*;

impl Studio {
    pub(super) fn browser_panel(&mut self, ctx: &egui::Context) {
        if !self.browser {
            return;
        }
        egui::SidePanel::left("browser")
            .default_width(296.0)
            .min_width(224.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Browser");
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("LIBRARY").small().weak());
                    if ui.small_button("×").on_hover_text("Close Browser").clicked() {
                        self.browser = false;
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    for (index, label) in ["ALL", "PROJECT", "PLUGINS", "SAMPLES", "STARRED"].iter().enumerate() {
                        ui.selectable_value(&mut self.browser_tab, index, *label);
                    }
                });
                ui.separator();

                if self.browser_tab == 0 || self.browser_tab == 1 {
                    ui.group(|ui| {
                        ui.label(egui::RichText::new("CURRENT PROJECT").strong().small());
                        ui.horizontal(|ui| {
                            ui.label(format!("{} patterns", self.bank.len()));
                            ui.label(format!("{} channels", self.active.iter().filter(|&&v| v).count()));
                        });
                        ui.label(format!("{} arrangement clips", self.clips.len()));
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Open Playlist").clicked() {
                                self.playlist = true;
                                self.workspace_tab = 0;
                            }
                            if ui.button("Open Channel Rack").clicked() {
                                self.rack_open = true;
                            }
                            if ui.button("Piano Roll").clicked() {
                                self.open_piano_roll();
                            }
                        });
                    });
                    if self.browser_tab == 1 {
                        ui.label(egui::RichText::new("PATTERNS").strong());
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            let mut selected = None;
                            for (index, name) in self.pattern_names.iter().enumerate() {
                                if ui.selectable_label(index == self.pattern_id, format!("{:02}  {}", index + 1, name)).clicked() {
                                    selected = Some(index);
                                }
                            }
                            if let Some(index) = selected {
                                self.choose_pattern(index);
                            }
                        });
                        return;
                    }
                }

                if self.browser_tab == 0 || self.browser_tab == 2 {
                    ui.group(|ui| {
                        ui.label(egui::RichText::new("INSTRUMENTS & PLUGINS").strong().small());
                        if ui.button("FL Rust Synth").clicked() {
                            self.synth_open = true;
                        }
                        if ui.button("CLAP Plugin Manager").clicked() {
                            self.session_open = true;
                        }
                    });
                    if self.browser_tab == 2 {
                        return;
                    }
                }

                if self.browser_tab == 4 {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("STARRED SAMPLES").strong());
                        ui.label(format!("{}", self.browser_favorites.len()));
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Search favorites…")
                            .desired_width(f32::INFINITY),
                    );
                    let query = self.search.to_lowercase();
                    let mut load = None;
                    let mut preview = None;
                    let mut remove = None;
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if self.browser_favorites.is_empty() {
                            ui.weak("No favorites yet. Add a sample with ☆ in the Samples tab.");
                        }
                        for path in self.browser_favorites.clone() {
                            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                            if !query.is_empty() && !name.to_lowercase().contains(&query) {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                let response = ui.add_sized(
                                    [ui.available_width().saturating_sub(74.0).max(70.0), 24.0],
                                    egui::Label::new(format!("♪ {name}")).sense(egui::Sense::click()),
                                );
                                if response.clicked() { preview = Some(path.clone()); }
                                if response.double_clicked() { load = Some(path.clone()); }
                                response.context_menu(|ui| {
                                    if ui.button("Preview").clicked() {
                                        preview = Some(path.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Load into selected channel").clicked() {
                                        load = Some(path.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Remove from favorites").clicked() {
                                        remove = Some(path.clone());
                                        ui.close_menu();
                                    }
                                });
                                if ui.small_button("Load").clicked() { load = Some(path.clone()); }
                                if ui.small_button("×").on_hover_text("Remove from favorites").clicked() {
                                    remove = Some(path.clone());
                                }
                            });
                            ui.small(path.display().to_string());
                        }
                    });
                    if let Some(path) = remove {
                        self.browser_favorites.retain(|favorite| favorite != &path);
                    }
                    if let Some(path) = preview { self.start_preview(path); }
                    if let Some(path) = load { self.load_sample(self.selected, path); }
                    ui.separator();
                    if ui.button("Stop preview").clicked() {
                        self.preview_report = None;
                        self.send(Command::StopBrowserPreview);
                    }
                    return;
                }

                if self.browser_tab == 0 || self.browser_tab == 3 {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Open folder…").clicked() {
                            self.pick_folder();
                            self.browser_cache.clear();
                        }
                        if ui.button("Refresh").clicked() {
                            self.browser_cache.clear();
                        }
                        if ui.button("Clear").clicked() {
                            self.search.clear();
                        }
                    });
                    if let Some(folder) = &self.folder {
                        ui.label(egui::RichText::new(folder.display().to_string()).small().weak());
                    } else {
                        ui.weak("Choose a sample folder to browse audio files.");
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Search audio files…")
                            .desired_width(f32::INFINITY),
                    );
                    ui.horizontal(|ui| {
                        ui.label(format!("Target: {}", self.names[self.selected]));
                        ui.label(format!("★ {}", self.browser_favorites.len()));
                        if ui.button("Stop preview").clicked() {
                            self.preview_report = None;
                            self.send(Command::StopBrowserPreview);
                        }
                    });
                    let mut load = None;
                    let mut preview = None;
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if let Some(root) = &self.folder {
                            browser_tree(
                                ui,
                                root,
                                &self.search.to_lowercase(),
                                0,
                                &mut load,
                                &mut preview,
                                &mut self.browser_cache,
                                &mut self.browser_favorites,
                            );
                        }
                    });
                    if let Some(path) = preview { self.start_preview(path); }
                    if let Some(path) = load { self.load_sample(self.selected, path); }
                }
            });
    }
}
