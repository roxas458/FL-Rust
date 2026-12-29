use super::*;
use fl_rust_audio::plugin_host::{Candidate,discover};
#[derive(Default)]
pub(super) struct PluginManager{
 open:bool,
 pub(super) assignments:Vec<fl_rust_audio::plugin_host::project::Assignment>,
 #[cfg(windows)]
 inspected_path:Option<std::path::PathBuf>,
 #[cfg(windows)]
 target_bus:u8,
 #[cfg(windows)]
 target_slot:u8,
 #[cfg(windows)]
 target_instrument:bool,
 #[cfg(windows)]
 inspected:Vec<fl_rust_audio::plugin_host::clap::PluginInfo>,
 #[cfg(windows)]
 inspect_status:String,
 candidates:Vec<Candidate>,
 pending:Option<std::sync::mpsc::Receiver<Vec<Candidate>>>,
}
impl Studio{
 pub(super) fn session_tools(&mut self,ctx:&egui::Context){
  egui::TopBottomPanel::top("session_tools").show(ctx,|ui|{ui.horizontal(|ui|{
   ui.toggle_value(&mut self.session_open,"Session View");
   ui.toggle_value(&mut self.plugin_manager.open,"Plugin Manager");
  });});
  if self.session_open{
   ctx.request_repaint_after(std::time::Duration::from_millis(50));
   let mut open=self.session_open;
   egui::Window::new("Session View").open(&mut open).show(ctx,|ui|{
    use fl_rust_audio::session::Launch;
    if ui.button("Enter Session mode").clicked(){if self.send(Command::SessionMode(true)){self.song=false;}}
    if ui.button("Return to Arrangement").clicked(){if self.send(Command::Song(true)){self.song=true;}}
    if ui.button("Stop all").clicked(){self.send(Command::Stop);}
    ui.label("Right click to assign. Click to launch at next bar in Session mode.");
    let mut launch=None;
    egui::Grid::new("session_matrix").show(ui,|ui|{
     ui.label("Scene");for t in 0..8{ui.label(format!("Track {}",t+1));}ui.end_row();
     for scene in 0..8{
      if ui.button(format!("Scene {}",scene+1)).clicked(){launch=Some(self.session_slots[scene].map(|p|Some(p.map_or(Launch::Stop,Launch::Pattern))));}
      for track in 0..8{
       let slot=&mut self.session_slots[scene][track];
       let name=slot.and_then(|i|self.pattern_names.get(i)).map(String::as_str).unwrap_or("Empty");
       let state=self.meter.session[track].load(Ordering::Relaxed);
       let active=slot.is_some_and(|p|p as u32+1==state&255);
       let queued=slot.is_some_and(|p|p as u32+1==(state>>8));
       let mut button=egui::Button::new(name);
       if queued{button=button.fill(egui::Color32::from_rgb(125,94,35));}
       else if active{button=button.fill(egui::Color32::from_rgb(35,110,75));}
       let response=ui.add_sized([100.,32.],button);
       if response.clicked(){let mut actions=[None;8];actions[track]=Some(slot.map_or(Launch::Stop,Launch::Pattern));launch=Some(actions);}
       response.context_menu(|ui|{
        if ui.button("Clear").clicked(){*slot=None;ui.close_menu();}
        for (i,name) in self.pattern_names.iter().enumerate(){if ui.button(name).clicked(){*slot=Some(i);ui.close_menu();}}
       });
      }ui.end_row();
     }
    });
    if let Some(a)=launch{if self.save_pattern(){self.send(Command::SessionLaunch(a,4.));}}
   });self.session_open=open;
  }
  let m=&mut self.plugin_manager;
  if let Some(rx)=&m.pending{match rx.try_recv(){
   Ok(v)=>{m.candidates=v;m.pending=None;},
   Err(std::sync::mpsc::TryRecvError::Disconnected)=>{m.pending=None;},
   Err(std::sync::mpsc::TryRecvError::Empty)=>{ctx.request_repaint_after(std::time::Duration::from_millis(100));}
  }}
  if m.open{egui::Window::new("Plugin Manager").open(&mut m.open).show(ctx,|ui|{
   if ui.add_enabled(m.pending.is_none(),egui::Button::new("Scan folder")).clicked(){
    if let Some(path)=rfd::FileDialog::new().pick_folder(){
     let(tx,rx)=std::sync::mpsc::channel();m.pending=Some(rx);
     std::thread::spawn(move||{let _=tx.send(discover(&[path]));});
    }
   }
   if m.pending.is_some(){ui.spinner();}
   ui.label(format!("{} discovered plugins",m.candidates.len()));
   #[cfg(windows)]
   let mut inspect=None;
   egui::ScrollArea::vertical().max_height(350.).show(ui,|ui|{for p in &m.candidates{
    ui.horizontal(|ui|{
     ui.label(format!("{:?}: {}",p.format,p.path.display()));
     #[cfg(windows)]
     if p.format==fl_rust_audio::plugin_host::Format::Clap&&ui.button("Inspect CLAP").clicked(){inspect=Some(p.path.clone());}
    });
   }});
   #[cfg(windows)]
   {
    if let Some(path)=inspect{
     if rfd::MessageDialog::new().set_title("Load native plugin?").set_description("Inspecting executes native plugin code inside FL Rust Studio. Only continue if you trust this file.").set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes{
      m.inspected.clear();m.inspected_path=None;
      match unsafe{fl_rust_audio::plugin_host::clap::Module::open(&path)}{
       Ok(module)=>{m.inspected_path=Some(path.clone());m.inspected=module.plugins();m.inspect_status=format!("{} entries in {}",m.inspected.len(),path.display());}
       Err(e)=>{m.inspect_status=e;}
      }
     }
    }
    ui.label(&m.inspect_status);
    use fl_rust_audio::plugin_host::project::{Assignment,Destination,validate};
    ui.checkbox(&mut m.target_instrument,"Instrument (otherwise mixer insert)");
    let max=if m.target_instrument{31}else{32};
    m.target_bus=m.target_bus.min(max);
    ui.add(egui::Slider::new(&mut m.target_bus,0..=max).text("Channel / bus (0-based)"));
    if !m.target_instrument{ui.add(egui::Slider::new(&mut m.target_slot,0..=9).text("Slot (0-based)"));}
    let mut add=None;
    egui::ScrollArea::vertical().id_salt("clap_descriptors").max_height(180.).show(ui,|ui|{for p in &m.inspected{
      ui.label(&p.name);ui.small(&p.id);
      if ui.button("Save assignment").clicked(){if let Some(path)=&m.inspected_path{
        add=Some(Assignment{destination:if m.target_instrument{Destination::Instrument(m.target_bus)}else{Destination::Insert{bus:m.target_bus,slot:m.target_slot}},path:path.clone(),plugin_id:p.id.clone(),bypass:true,state:vec![]});
      }}
    }});
    if let Some(a)=add{
      if m.assignments.iter().any(|old|old.destination==a.destination){m.inspect_status="Destination already assigned; remove it first".into();}
      else{m.assignments.push(a);if let Err(e)=validate(&m.assignments){m.assignments.pop();m.inspect_status=e.into();}}
    }
   }
   ui.separator();
   ui.label("Saved assignments (inactive; no native code loaded on project open)");
   let mut remove=None;
   for (i,a) in m.assignments.iter_mut().enumerate(){ui.horizontal(|ui|{
     ui.label(format!("{:?}: {}",a.destination,a.plugin_id));
     ui.checkbox(&mut a.bypass,"Bypass");
     if ui.button("Remove").clicked(){remove=Some(i);}
   });}
   if let Some(i)=remove{m.assignments.remove(i);}
   ui.small("Assignments are saved with the project. Live audio hosting is not yet connected.");
  });}
 }
}
