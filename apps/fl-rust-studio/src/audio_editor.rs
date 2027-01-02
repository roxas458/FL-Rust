use super::*;
use fl_rust_audio::editing::{self, Operation};
#[derive(Default)]
pub(super) struct AudioEditor {
    pub open: bool,
    pub(super) sample: Option<Sample>,
    pub(super) slice_points: Vec<usize>,
    selection: [usize; 2],
    peaks: Vec<f32>,
    undo: Vec<Vec<[f32;2]>>,
    redo: Vec<Vec<[f32;2]>>,
    clipboard: Vec<[f32;2]>,
    clipboard_rate: u32,
    spectrum: Vec<f32>,
    stretch_percent: f32,
    semitones: f32,
    warp_markers: Vec<(f32,f32)>,
    pending: Option<(usize, usize, std::sync::mpsc::Receiver<Option<Vec<[f32;2]>>>)>,
}
impl AudioEditor {
    fn checkpoint(&mut self) -> bool {
        let Some(s)=self.sample.as_ref() else{return false;};
        if s.frames.len()>4_000_000{return false;}
        while self.undo.len()>=8 || self.undo.iter().map(Vec::len).sum::<usize>()+s.frames.len()>8_000_000 {self.undo.remove(0);}
        self.undo.push(s.frames.clone());self.redo.clear();true
    }
    fn history(&mut self, redo:bool){
        let Some(s)=self.sample.as_mut() else{return;};
        let (from,to)=if redo{(&mut self.redo,&mut self.undo)}else{(&mut self.undo,&mut self.redo)};
        if let Some(frames)=from.pop(){to.push(std::mem::replace(&mut s.frames,frames));self.selection=[0,s.frames.len()];self.refresh();}
    }
    fn refresh(&mut self) {
        self.spectrum.clear();
        self.slice_points.clear();
        self.peaks = self.sample.as_ref().map(waveform).unwrap_or_default();
    }
}
impl Studio {
    pub(super) fn audio_editor_window(&mut self, ctx: &egui::Context) {
        let e=&mut self.audio_editor;
        if let Some((a,b,rx))=e.pending.take(){
            match rx.try_recv(){
                Ok(Some(frames))=>{
                    if e.sample.as_ref().is_some_and(|s| b<=s.frames.len() && s.frames.len()-(b-a)+frames.len()<=4_000_000) && e.checkpoint(){
                        let len=frames.len();
                        e.sample.as_mut().unwrap().frames.splice(a..b,frames);
                        e.selection=[a,a+len];e.refresh();
                        self.status="Audio transform complete".into();
                    }else{self.status="Audio transform exceeds memory limit".into();}
                }
                Ok(None)=>self.status="Unsupported transform".into(),
                Err(std::sync::mpsc::TryRecvError::Disconnected)=>self.status="Audio transform worker failed".into(),
                Err(std::sync::mpsc::TryRecvError::Empty)=>{
                    e.pending=Some((a,b,rx));
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
        let mut open = self.audio_editor.open;
        let mut detect_request: Option<(usize, usize, usize)> = None;
        let mut send_slices = false;
        if !open { return; }
        egui::Window::new("Audio Editor").open(&mut open).default_width(650.0).show(ctx, |ui| {
            if self.audio_editor.pending.is_some(){
                ui.spinner();ui.label("Processing audio in background...");
                return;
            }
            if ui.button("Open audio...").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Audio", &["wav","mp3","flac","ogg","m4a"]).pick_file() {
                    match Sample::load(path) {
                        Ok(sample) => {
                            self.audio_editor.selection = [0, sample.frames.len()];
                            self.audio_editor.sample = Some(sample);
                            self.audio_editor.warp_markers.clear();
                            self.audio_editor.undo.clear(); self.audio_editor.redo.clear();
                            self.audio_editor.refresh();
                        }
                        Err(e) => self.status = e.to_string(),
                    }
                }
            }
            let Some(sample) = self.audio_editor.sample.as_ref() else { return; };
            let n = sample.frames.len();
            ui.label(format!("{:.2} s | {} Hz", n as f64 / sample.rate as f64, sample.rate));
            let (r, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 160.0), egui::Sense::click_and_drag());
            let p = ui.painter();
            p.rect_filled(r, 2.0, egui::Color32::from_gray(25));
            let peaks = &self.audio_editor.peaks;
            for (i, v) in peaks.iter().enumerate() {
                let x = r.left() + r.width() * i as f32 / peaks.len().max(1) as f32;
                let h = v.abs().min(1.0) * r.height() * 0.5;
                p.line_segment([egui::pos2(x,r.center().y-h),egui::pos2(x,r.center().y+h)], egui::Stroke::new(1.0_f32,egui::Color32::LIGHT_GREEN));
            }
            if let Some(pos) = response.interact_pointer_pos() {
                let index = (((pos.x-r.left())/r.width().max(1.0)).clamp(0.0,1.0)*n as f32) as usize;
                if response.drag_started() || response.clicked() { self.audio_editor.selection = [index,index]; }
                if response.dragged() { self.audio_editor.selection[1] = index; }
            }
            let [a,b] = self.audio_editor.selection;
            let (a,b) = (a.min(b),a.max(b));
            let x = |i: usize| r.left()+r.width()*i as f32/n.max(1) as f32;
            p.rect_filled(egui::Rect::from_min_max(egui::pos2(x(a),r.top()),egui::pos2(x(b),r.bottom())),0.0,egui::Color32::from_rgba_unmultiplied(100,160,230,65));
            for marker in self.audio_editor.slice_points.iter().copied().skip(1).take(self.audio_editor.slice_points.len().saturating_sub(2)) {
                let marker_x = x(marker);
                p.line_segment(
                    [egui::pos2(marker_x, r.top()), egui::pos2(marker_x, r.bottom())],
                    egui::Stroke::new(1.5, egui::Color32::from_rgb(235, 146, 70)),
                );
            }
            if ui.button("Select all").clicked() { self.audio_editor.selection = [0,n]; }
            let mut op = None;
            let mut action=0;
            ui.horizontal(|ui|{
                if ui.add_enabled(!self.audio_editor.undo.is_empty(),egui::Button::new("Undo")).clicked(){action=1;}
                if ui.add_enabled(!self.audio_editor.redo.is_empty(),egui::Button::new("Redo")).clicked(){action=2;}
                if ui.add_enabled(a<b && b-a<=4_000_000,egui::Button::new("Copy")).clicked(){action=3;}
                if ui.add_enabled(a<b && b-a<n && n<=4_000_000,egui::Button::new("Cut")).clicked(){action=4;}
                if ui.add_enabled(!self.audio_editor.clipboard.is_empty() && self.audio_editor.clipboard_rate==sample.rate && n+self.audio_editor.clipboard.len()<=4_000_000,egui::Button::new("Paste")).clicked(){action=5;}
                if ui.button("Spectrum").clicked(){action=6;}
            });
            match action {
                1=>self.audio_editor.history(false),
                2=>self.audio_editor.history(true),
                3|4=>{
                    let s=self.audio_editor.sample.as_ref().unwrap();
                    self.audio_editor.clipboard=s.frames[a..b].to_vec();
                    self.audio_editor.clipboard_rate=s.rate;
                    if action==4 && self.audio_editor.checkpoint(){
                        let s=self.audio_editor.sample.as_mut().unwrap();s.frames.drain(a..b);
                        self.audio_editor.selection=[a,a];self.audio_editor.refresh();
                    }
                }
                5=>if self.audio_editor.checkpoint(){
                    let e=&mut self.audio_editor;
                    e.sample.as_mut().unwrap().frames.splice(a..b,e.clipboard.iter().copied());
                    e.selection=[a,a+e.clipboard.len()];e.refresh();
                },
                6=>{
                    let s=self.audio_editor.sample.as_ref().unwrap();
                    let end=if b>a{b}else{n};
                    self.audio_editor.spectrum=editing::spectrum(&s.frames[a.min(end)..end]);
                }
                _=>{}
            }
            if !self.audio_editor.spectrum.is_empty(){
                let (r,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),100.),egui::Sense::hover());
                let bins=&self.audio_editor.spectrum;
                for (i,v) in bins.iter().enumerate(){
                    let x=r.left()+r.width()*i as f32/bins.len() as f32;
                    let h=((20.0_f32*v.max(0.00001).log10()+100.)/100.).clamp(0.,1.)*r.height();
                    ui.painter().line_segment([egui::pos2(x,r.bottom()),egui::pos2(x,r.bottom()-h)],egui::Stroke::new(1.0_f32,egui::Color32::LIGHT_BLUE));
                }
                ui.label("Spectrum: DC to Nyquist, -100 to 0 dB");
            }
            if action!=0{return;}
            let e=&mut self.audio_editor;
            ui.separator();
            ui.collapsing("Transient slicer", |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Slider::new(&mut self.sample_slice_count, 2..=16).text("Target slices"));
                    if ui.button("Detect transients").clicked() {
                        detect_request = Some((a, b, self.sample_slice_count));
                    }
                    if ui.add_enabled(e.slice_points.len() >= 3, egui::Button::new("Send slices to Channel Rack…")).clicked() {
                        send_slices = true;
                    }
                    if ui.add_enabled(!e.slice_points.is_empty(), egui::Button::new("Clear markers")).clicked() {
                        e.slice_points.clear();
                    }
                });
                ui.small(format!("{} slice points · select a range first or use the entire sample", e.slice_points.len().saturating_sub(2)));
            });
            if e.stretch_percent==0. {e.stretch_percent=100.;}
            let mut transform=false;
            let mut warp_now=false;
            let mut add_marker=false;
            let mut clear_markers=false;
            ui.horizontal_wrapped(|ui|{
                ui.add(egui::DragValue::new(&mut e.stretch_percent).range(50.0..=200.0).suffix("% duration"));
                ui.add(egui::DragValue::new(&mut e.semitones).range(-12.0..=12.0).suffix(" semitones"));
                transform=ui.add_enabled(a<b,egui::Button::new("Apply stretch / pitch")).clicked();
            });
            ui.separator();
            ui.label("Audio Warp — move source transients to new positions while preserving pitch");
            ui.horizontal(|ui|{
                add_marker=ui.add_enabled(a<b&&e.warp_markers.len()<16,egui::Button::new("Add warp marker")).clicked();
                clear_markers=ui.add_enabled(!e.warp_markers.is_empty(),egui::Button::new("Reset markers")).clicked();
                warp_now=ui.add_enabled(a<b&&!e.warp_markers.is_empty(),egui::Button::new("Apply marker warp")).clicked();
                ui.label(format!("{}/16 markers",e.warp_markers.len()));
            });
            if add_marker{
                let mut best_index=0usize; let mut best_gap=0.0f32; let mut left=(0.0f32,0.0f32);
                for (i,right) in e.warp_markers.iter().copied().chain(std::iter::once((1.0,1.0))).enumerate(){
                    let gap=right.0-left.0;if gap>best_gap{best_gap=gap;best_index=i;}left=right;
                }
                let left=if best_index==0{(0.0,0.0)}else{e.warp_markers[best_index-1]};
                let right=e.warp_markers.get(best_index).copied().unwrap_or((1.0,1.0));
                e.warp_markers.insert(best_index,((left.0+right.0)*0.5,(left.1+right.1)*0.5));
            }
            if clear_markers{e.warp_markers.clear();}
            let mut remove_marker=None;
            for i in 0..e.warp_markers.len(){
                let prev=if i==0{(0.0,0.0)}else{e.warp_markers[i-1]};
                let next=e.warp_markers.get(i+1).copied().unwrap_or((1.0,1.0));
                let marker=&mut e.warp_markers[i]; let mut source=marker.0*100.0; let mut target=marker.1*100.0;
                ui.horizontal(|ui|{
                    ui.label(format!("Marker {}",i+1));
                    ui.add(egui::DragValue::new(&mut source).range((prev.0*100.0+0.1)..=(next.0*100.0-0.1)).speed(0.1).prefix("Source ").suffix("%"));
                    ui.add(egui::DragValue::new(&mut target).range((prev.1*100.0+0.1)..=(next.1*100.0-0.1)).speed(0.1).prefix("Target ").suffix("%"));
                    if ui.button("×").clicked(){remove_marker=Some(i);}
                });
                marker.0=(source/100.0).clamp(prev.0+0.001,next.0-0.001);
                marker.1=(target/100.0).clamp(prev.1+0.001,next.1-0.001);
            }
            if let Some(i)=remove_marker{e.warp_markers.remove(i);}
            if transform || warp_now {
                let sample=e.sample.as_ref().unwrap();
                if b-a>4_000_000 {self.status="Edit exceeds memory limit".into();return;}
                let input=sample.frames[a..b].to_vec(); let rate=sample.rate;
                let duration=e.stretch_percent as f64/100.; let pitch=e.semitones as f64;
                let markers=e.warp_markers.iter().map(|(s,d)|(*s as f64,*d as f64)).collect::<Vec<_>>();
                let (tx,rx)=std::sync::mpsc::sync_channel(1);
                match std::thread::Builder::new().name("audio-warp".into()).spawn(move || {
                    let result=if warp_now{fl_rust_audio::stretch::warp(&input,rate,&markers,pitch)}else{fl_rust_audio::stretch::transform(&input,rate,duration,pitch)};
                    let _=tx.send(result);
                }){
                    Ok(_)=>{e.pending=Some((a,b,rx));ctx.request_repaint_after(std::time::Duration::from_millis(50));}
                    Err(err)=>self.status=err.to_string(),
                }
                return;
            }

            ui.horizontal_wrapped(|ui| {
                for (name, action) in [("Reverse",Operation::Reverse),("Normalize",Operation::Normalize),("Remove DC",Operation::RemoveDc),("Fade in",Operation::FadeIn),("Fade out",Operation::FadeOut),("Silence",Operation::Silence),("Delete",Operation::Delete)] {
                    if ui.add_enabled(a<b,egui::Button::new(name)).clicked() { op = Some(action); }
                }
            });
            if let Some(op) = op {
                if !self.audio_editor.checkpoint(){self.status="Edit exceeds undo memory limit".into();return;}
                if let Some(s) = self.audio_editor.sample.as_mut() {
                    if editing::apply(s,a..b,op) {
                        self.audio_editor.selection = [a.min(s.frames.len()),b.min(s.frames.len())];
                        self.audio_editor.refresh();
                    }
                }
            }
            if ui.button("Export new WAV...").clicked() {
                if let Some(path) = rfd::FileDialog::new().set_file_name("edited.wav").add_filter("WAV",&["wav"]).save_file() {
                    match editing::export(self.audio_editor.sample.as_ref().unwrap(), &path) {
                        Ok(()) => self.status = format!("Exported {}",path.display()),
                        Err(e) => self.status = e.to_string(),
                    }
                }
            }
        });
        if let Some((selection_start, selection_end, count)) = detect_request {
            if let Some(sample) = self.audio_editor.sample.as_ref() {
                let (start, end) = if selection_end > selection_start {
                    (selection_start.min(sample.frames.len()), selection_end.min(sample.frames.len()))
                } else {
                    (0, sample.frames.len())
                };
                if start < end {
                    let points = sample_tools::detect_transient_slices(&sample.frames[start..end], count)
                        .into_iter()
                        .map(|point| point + start)
                        .collect::<Vec<_>>();
                    self.audio_editor.slice_points = points;
                    self.status = format!("Detected {} transient slices", self.audio_editor.slice_points.len().saturating_sub(1));
                }
            }
        }
        if send_slices {
            self.slice_audio_editor_into_rack();
        }
        self.audio_editor.open = open;
    }

    pub(super) fn slice_audio_editor_into_rack(&mut self) {
        let Some(sample) = self.audio_editor.sample.as_ref() else {
            self.status = "Open an audio file before slicing".into();
            return;
        };
        let points = self.audio_editor.slice_points.clone();
        let rate = sample.rate;
        let slices = points.windows(2)
            .filter_map(|pair| {
                let start = pair[0].min(sample.frames.len());
                let end = pair[1].min(sample.frames.len());
                (end > start).then(|| (start, end, sample.frames[start..end].to_vec()))
            })
            .collect::<Vec<_>>();
        if slices.is_empty() {
            self.status = "Detect transient markers before sending slices".into();
            return;
        }
        let free_channels = self.active.iter().enumerate()
            .filter_map(|(channel, active)| (!*active).then_some(channel))
            .take(slices.len())
            .collect::<Vec<_>>();
        if free_channels.len() < slices.len() {
            self.status = format!("Need {} free Channel Rack slots; {} available", slices.len(), free_channels.len());
            return;
        }
        let Some(parent) = rfd::FileDialog::new()
            .set_title("Choose a folder for persistent sampler slices")
            .pick_folder()
        else {
            return;
        };
        let mut directory = parent.join("FLRust_Slices");
        let mut suffix = 2usize;
        while directory.exists() {
            directory = parent.join(format!("FLRust_Slices_{suffix:02}"));
            suffix += 1;
        }
        if let Err(error) = std::fs::create_dir_all(&directory) {
            self.status = format!("Cannot create slice folder: {error}");
            return;
        }
        let target_bus = self.routing[self.selected.min(31)];
        let mut loaded = 0usize;
        for (index, ((start, end, frames), channel)) in slices.into_iter().zip(free_channels).enumerate() {
            let path = directory.join(format!("Slice_{:02}.wav", index + 1));
            if let Err(error) = sample_tools::write_stereo_float_wav(&path, &frames, rate) {
                self.status = format!("Could not write slice {}: {error}", index + 1);
                break;
            }
            if !self.send(Command::Active(channel, true)) {
                self.status = "Audio command queue is full; slice import stopped".into();
                break;
            }
            self.active[channel] = true;
            self.pattern[channel] = [false; 64];
            self.muted[channel] = false;
            self.solo[channel] = false;
            self.notes[channel].clear();
            self.synths[channel] = None;
            self.settings[channel] = SamplerSettings::default();
            self.pitch[channel] = 0.0;
            self.gain[channel] = 0.15;
            self.pan[channel] = 0.0;
            if self.send(Command::Route(channel, target_bus)) {
                self.routing[channel] = target_bus;
            }
            self.load_sample(channel, path);
            if self.sample_paths[channel].is_some() {
                self.selected = channel;
                loaded += 1;
            }
            let _ = (start, end);
        }
        self.rack_open = true;
        if loaded > 0 {
            self.status = format!("Loaded {loaded} persistent sampler slices from {}", directory.display());
        }
    }
}
