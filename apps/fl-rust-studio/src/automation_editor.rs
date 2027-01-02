use super::*;
use fl_rust_audio::automation::{CurveMode, Lane, Point, Target};

impl Studio {
    pub(super) fn automation_window(&mut self, ctx: &egui::Context) {
        if !self.automation_open {
            return;
        }
        let mut open = self.automation_open;
        let mut lanes = self.automation.clone();
        let mut changed = false;
        egui::Window::new("Automation Editor")
            .open(&mut open)
            .default_size([760.0, 620.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let bus = self.mixer_selected.min(32);
                    ui.label(format!(
                        "Mixer target: {}",
                        if bus == 32 { "Master".to_owned() } else { format!("Insert {}", bus + 1) }
                    ));
                    ui.separator();
                    ui.label(format!("{} automation lanes", lanes.len()));
                });

                let bus = self.mixer_selected.min(32);
                ui.horizontal_wrapped(|ui| {
                    let mut targets = vec![
                        ("Add gain".to_owned(), Target::Gain),
                        ("Add pan".to_owned(), Target::Pan),
                    ];
                    for slot in 0..10 {
                        if self.effects[bus][slot].kind != fl_rust_audio::effects::Kind::Empty {
                            targets.push((format!("FX {} wet", slot + 1), Target::FxWet(slot)));
                            targets.push((format!("FX {} amount", slot + 1), Target::FxAmount(slot)));
                        }
                    }
                    for (name, target) in targets {
                        let exists = lanes.iter().any(|lane| lane.bus == bus && lane.target == target);
                        if ui.add_enabled(!exists, egui::Button::new(name)).clicked() {
                            let value = match target {
                                Target::Gain => self.mixer[bus].gain,
                                Target::Pan => self.mixer[bus].pan,
                                Target::FxWet(slot) => self.effects[bus][slot].wet,
                                Target::FxAmount(slot) => self.effects[bus][slot].amount,
                                _ => 0.0,
                            };
                            lanes.push(Lane {
                                bus,
                                target,
                                points: vec![Point { beat: 0.0, value }, Point { beat: 4.0, value }],
                                curve: CurveMode::Linear,
                            });
                            changed = true;
                        }
                    }
                });

                let channel = self.selected.min(31);
                if let Some(synth) = self.synths[channel] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("Synth channel {}", channel + 1));
                        for (name, target, value) in [
                            ("Cutoff", Target::SynthCutoff, synth.cutoff),
                            ("Resonance", Target::SynthResonance, synth.resonance),
                            ("Osc mix", Target::SynthMix, synth.mix),
                            ("Noise", Target::SynthNoise, synth.noise),
                        ] {
                            let exists = lanes.iter().any(|lane| lane.bus == channel && lane.target == target);
                            if ui.add_enabled(!exists, egui::Button::new(name)).clicked() {
                                lanes.push(Lane {
                                    bus: channel,
                                    target,
                                    points: vec![Point { beat: 0.0, value }, Point { beat: 4.0, value }],
                                    curve: CurveMode::Linear,
                                });
                                changed = true;
                            }
                        }
                    });
                }

                ui.separator();
                let mut remove_lane = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if lanes.is_empty() {
                        ui.centered_and_justified(|ui| {
                            ui.weak("No automation lanes yet. Add a mixer, effect or synth target above.");
                        });
                    }
                    for (lane_index, lane) in lanes.iter_mut().enumerate() {
                        if lane.points.is_empty() {
                            continue;
                        }
                        ui.push_id(lane_index, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let label = match lane.target {
                                    Target::PluginParameter { destination, parameter_id, .. } =>
                                        format!("Plugin {:?} · parameter {}", destination, parameter_id),
                                    _ => format!("Bus {} · {:?}", lane.bus + 1, lane.target),
                                };
                                ui.label(egui::RichText::new(label).strong());
                                let mut curve = lane.curve;
                                egui::ComboBox::from_id_salt(("automation_curve", lane_index))
                                    .selected_text(format!("{} curve", curve.label()))
                                    .show_ui(ui, |ui| {
                                        for mode in [CurveMode::Linear, CurveMode::Hold, CurveMode::Smooth] {
                                            ui.selectable_value(&mut curve, mode, mode.label());
                                        }
                                    });
                                if curve != lane.curve {
                                    lane.curve = curve;
                                    changed = true;
                                }
                                if ui.button("Remove lane").clicked() {
                                    remove_lane = Some(lane_index);
                                }
                            });

                            let (low, high) = match lane.target {
                                Target::Gain => (0.0, 2.0),
                                Target::Pan => (-1.0, 1.0),
                                Target::SynthCutoff => (20.0, 20_000.0),
                                Target::SynthResonance => (0.5, 10.0),
                                Target::PluginParameter { min, max, .. } => (min, max),
                                _ => (0.0, 1.0),
                            };

                            let mut delete_point = None;
                            for point_index in 0..lane.points.len() {
                                let minimum = if point_index == 0 { 0.0 } else { lane.points[point_index - 1].beat + 0.001 };
                                let maximum = lane.points.get(point_index + 1).map_or(4096.0, |point| point.beat - 0.001);
                                ui.push_id(point_index, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(format!("P{}", point_index + 1));
                                        if minimum <= maximum {
                                            changed |= ui.add(
                                                egui::DragValue::new(&mut lane.points[point_index].beat)
                                                    .range(minimum..=maximum)
                                                    .speed(0.1)
                                                    .prefix("Beat "),
                                            ).changed();
                                        }
                                        changed |= ui.add(
                                            egui::DragValue::new(&mut lane.points[point_index].value)
                                                .range(low..=high)
                                                .speed((high - low) / 1000.0)
                                                .prefix("Value "),
                                        ).changed();
                                        if ui.add_enabled(lane.points.len() > 1, egui::Button::new("×")).clicked() {
                                            delete_point = Some(point_index);
                                        }
                                    });
                                });
                            }
                            if let Some(point_index) = delete_point {
                                lane.points.remove(point_index);
                                changed = true;
                            }

                            if lane.points.len() < 4096
                                && lane.points.last().is_some_and(|point| point.beat < 4095.0)
                                && ui.button("+ Add point").clicked()
                            {
                                let point = *lane.points.last().unwrap();
                                lane.points.push(Point { beat: point.beat + 1.0, value: point.value });
                                changed = true;
                            }

                            if lane.points.is_empty() {
                                return;
                            }

                            let (rect, response) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 116.0),
                                egui::Sense::click_and_drag(),
                            );
                            let painter = ui.painter();
                            let background = egui::Color32::from_rgb(18, 24, 32);
                            painter.rect_filled(rect, 4.0, background);
                            let end = lane.points.last().map_or(4.0, |point| point.beat.max(4.0));
                            let position = |point: Point| {
                                egui::pos2(
                                    rect.left() + rect.width() * (point.beat / end) as f32,
                                    rect.bottom() - rect.height() * ((point.value - low) / (high - low)),
                                )
                            };
                            for division in 1..4 {
                                let y = rect.top() + rect.height() * division as f32 / 4.0;
                                painter.line_segment(
                                    [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                                    egui::Stroke::new(0.5, egui::Color32::from_gray(49)),
                                );
                            }
                            for bar in 1..=(end / 4.0).ceil() as usize {
                                let x = rect.left() + rect.width() * (bar as f32 * 4.0 / end).min(1.0);
                                painter.line_segment(
                                    [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                                    egui::Stroke::new(0.5, egui::Color32::from_gray(45)),
                                );
                            }
                            for pair in lane.points.windows(2) {
                                let a = position(pair[0]);
                                let b = position(pair[1]);
                                match lane.curve {
                                    CurveMode::Linear => {
                                        painter.line_segment(
                                            [a, b],
                                            egui::Stroke::new(2.0, egui::Color32::LIGHT_GREEN),
                                        );
                                    },
                                    CurveMode::Hold => {
                                        painter.line_segment(
                                            [a, egui::pos2(b.x, a.y)],
                                            egui::Stroke::new(2.0, egui::Color32::LIGHT_GREEN),
                                        );
                                        painter.line_segment(
                                            [egui::pos2(b.x, a.y), b],
                                            egui::Stroke::new(2.0, egui::Color32::LIGHT_GREEN),
                                        );
                                    }
                                    CurveMode::Smooth => {
                                        let mut previous = a;
                                        for sample in 1..=24 {
                                            let t = sample as f32 / 24.0;
                                            let eased = t * t * (3.0 - 2.0 * t);
                                            let current = egui::pos2(
                                                a.x + (b.x - a.x) * t,
                                                a.y + (b.y - a.y) * eased,
                                            );
                                            painter.line_segment(
                                                [previous, current],
                                                egui::Stroke::new(2.0, egui::Color32::LIGHT_GREEN),
                                            );
                                            previous = current;
                                        }
                                    }
                                }
                            }
                            for point in &lane.points {
                                let at = position(*point);
                                painter.circle_filled(at, 5.0, egui::Color32::from_rgb(235, 146, 70));
                                painter.circle_stroke(at, 5.0, egui::Stroke::new(1.0, egui::Color32::WHITE));
                            }

                            let nearest = |pointer: egui::Pos2| {
                                lane.points.iter().enumerate()
                                    .filter_map(|(index, point)| {
                                        let distance = position(*point).distance(pointer);
                                        (distance <= 12.0).then_some((index, distance))
                                    })
                                    .min_by(|a, b| a.1.total_cmp(&b.1))
                                    .map(|(index, _)| index)
                            };
                            let drag_id = response.id.with("automation_point");
                            if response.drag_started() {
                                let origin = ui.input(|input| input.pointer.press_origin()).unwrap_or(rect.center());
                                let hit = nearest(origin);
                                ui.data_mut(|data| {
                                    data.remove::<usize>(drag_id);
                                    if let Some(index) = hit {
                                        data.insert_temp(drag_id, index);
                                    }
                                });
                            }
                            if response.dragged() {
                                if let (Some(index), Some(pointer)) = (
                                    ui.data(|data| data.get_temp::<usize>(drag_id)),
                                    response.interact_pointer_pos(),
                                ) {
                                    let beat = ((pointer.x - rect.left()) / rect.width() * end as f32)
                                        .clamp(0.0, 4096.0) as f64;
                                    let value = low + (high - low) * (rect.bottom() - pointer.y) / rect.height();
                                    if lane.move_point(index, beat, value) {
                                        changed = true;
                                    }
                                }
                            }
                            if response.drag_stopped() {
                                ui.data_mut(|data| data.remove::<usize>(drag_id));
                            }
                            if response.secondary_clicked() {
                                if let Some(pointer) = response.interact_pointer_pos() {
                                    if let Some(index) = nearest(pointer) {
                                        if lane.points.len() > 1 {
                                            lane.points.remove(index);
                                            changed = true;
                                        }
                                    }
                                }
                            }
                            if response.double_clicked() && lane.points.len() < 4096 {
                                if let Some(pointer) = response.interact_pointer_pos() {
                                    let beat = ((pointer.x - rect.left()) / rect.width() * end as f32)
                                        .clamp(0.0, 4096.0) as f64;
                                    let value = (low + (high - low) * (rect.bottom() - pointer.y) / rect.height())
                                        .clamp(low, high);
                                    let index = lane.points.partition_point(|point| point.beat < beat);
                                    let duplicate = lane.points.get(index).is_some_and(|point| (point.beat - beat).abs() < 0.001)
                                        || index.checked_sub(1).and_then(|i| lane.points.get(i)).is_some_and(|point| (point.beat - beat).abs() < 0.001);
                                    if !duplicate && index > 0 && index < lane.points.len() {
                                        lane.points.insert(index, Point { beat, value });
                                        changed = true;
                                    }
                                }
                            }
                            ui.label("Drag a point · double-click to add · right-click a point to remove.");
                            ui.separator();
                        });
                    }
                });

                if let Some(index) = remove_lane {
                    lanes.remove(index);
                    changed = true;
                }
                ui.label("Automation plays in SONG mode. Curve mode changes the actual playback interpolation.");
            });
        self.automation_open = open;
        if changed && lanes.iter().all(Lane::valid) && self.send(Command::Automation(lanes.clone())) {
            self.automation = lanes;
        }
    }
}
