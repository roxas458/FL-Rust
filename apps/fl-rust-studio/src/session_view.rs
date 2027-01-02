use super::*;
use fl_rust_audio::plugin_host::{Candidate,discover};

fn launcher_from_arrangement(clips:&[Clip],pattern_count:usize)->[[Option<usize>;8];8]{
 let mut slots=[[None;8];8]; let mut offsets=[[usize::MAX;8];8];
 for clip in clips{
  if clip.track>=8||clip.pattern>=pattern_count||clip.start>=512{continue;}
  let scene=clip.start/64; let offset=clip.start%64;
  if offset<offsets[scene][clip.track]{offsets[scene][clip.track]=offset;slots[scene][clip.track]=Some(clip.pattern);}
 }
 slots
}
fn clips_from_launcher(slots:&[[Option<usize>;8];8],pattern_count:usize)->Vec<Clip>{
 let mut clips=Vec::new();
 for (scene,row) in slots.iter().enumerate(){for (track,pattern) in row.iter().enumerate(){
  if let Some(pattern)=(*pattern).filter(|p|*p<pattern_count){clips.push(Clip{pattern,start:scene*64,track,length:0,offset:0});}
 }}
 clips
}
fn record_launcher_actions(mut clips:Vec<Clip>,actions:[Option<fl_rust_audio::session::Launch>;8],start:usize,pattern_steps:&[usize])->Vec<Clip>{
 for (track,action) in actions.into_iter().enumerate(){let Some(action)=action else{continue;};
  clips.retain(|clip|{let length=pattern_steps.get(clip.pattern).copied().map_or(0, |steps| clip.effective_length(steps));!(clip.track==track&&clip.start<=start&&start<clip.start.saturating_add(length))});
  if let fl_rust_audio::session::Launch::Pattern(pattern)=action{if pattern<pattern_steps.len()&&clips.len()<128{clips.push(Clip{pattern,start,track,length:0,offset:0});}}
 }
 clips
}
#[cfg(windows)]
struct PluginOwner{
 destination:fl_rust_audio::plugin_host::project::Destination,
 path:std::path::PathBuf,
 plugin_id:String,
 instance:fl_rust_audio::plugin_host::clap::Instance,
}
#[cfg(windows)]
struct PluginParameterSet{
 destination:fl_rust_audio::plugin_host::project::Destination,
 plugin_id:String,
 parameters:Vec<fl_rust_audio::plugin_host::clap::Parameter>,
 values:Vec<f64>,
}
#[derive(Default)]
pub(super) struct PluginManager{
 open:bool,
 #[cfg(windows)]
 owners:Vec<PluginOwner>,
 pub(super) assignments:Vec<fl_rust_audio::plugin_host::project::Assignment>,
 #[cfg(windows)]
 parameter_sets:Vec<PluginParameterSet>,
 #[cfg(windows)]
 parameter_target:Option<fl_rust_audio::plugin_host::project::Destination>,
 #[cfg(windows)]
 parameter_editor_open:bool,
 #[cfg(windows)]
 capture_pending:bool,
 #[cfg(windows)]
 apply_pending:bool,
 #[cfg(windows)]
 pub(super) state_dirty:bool,
 #[cfg(windows)]
 pdc_dirty:bool,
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
    ui.checkbox(&mut self.session_recording,"Record Session launches into Arrangement");
    ui.horizontal_wrapped(|ui|{
     ui.label("Launch quantization");
     egui::ComboBox::from_id_salt("session_launch_quant")
      .selected_text(match self.session_quant {
       q if (q-0.25).abs()<0.001 => "1/16 note",
       q if (q-0.5).abs()<0.001 => "1/8 note",
       q if (q-1.0).abs()<0.001 => "1 beat",
       q if (q-2.0).abs()<0.001 => "1/2 bar",
       q if (q-4.0).abs()<0.001 => "1 bar",
       q if (q-8.0).abs()<0.001 => "2 bars",
       _ => "4 bars",
      })
      .show_ui(ui,|ui|{
       for (value,label) in [(0.25,"1/16 note"),(0.5,"1/8 note"),(1.0,"1 beat"),(2.0,"1/2 bar"),(4.0,"1 bar"),(8.0,"2 bars"),(16.0,"4 bars")] {
        ui.selectable_value(&mut self.session_quant,value,label);
       }
      });
     if ui.button("Sync Arrangement → Launcher").clicked(){self.session_slots=launcher_from_arrangement(&self.clips,self.bank.len());self.status="Session Launcher rebuilt from the first eight Arrangement tracks and scenes".into();}
     if ui.button("Merge Launcher → Arrangement").clicked(){
      let generated=clips_from_launcher(&self.session_slots,self.bank.len());let mut merged=self.clips.clone();
      for clip in generated{merged.retain(|old|!(old.track==clip.track&&old.start==clip.start));if merged.len()<128{merged.push(clip);}}
      self.commit_clips(merged);self.status="Launcher scenes merged into Arrangement at 4-bar intervals".into();
     }
    });
    ui.label("Scenes map to 64-step (4-bar) Arrangement blocks. Right-click a slot to assign a pattern.");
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
    if let Some(a)=launch{
     if self.save_pattern()&&self.send(Command::SessionLaunch(a,self.session_quant.clamp(0.25,64.0)))&&self.session_recording{
      let beat=f32::from_bits(self.meter.beat.load(Ordering::Relaxed)) as f64;
      let quant=self.session_quant.clamp(0.25,64.0);
      let launch_beat=((beat/quant)-0.00001).ceil().max(0.0)*quant;
      let start=(launch_beat*4.0).round().max(0.0) as usize;
      let start=start.min(4095);
      let steps=self.bank.iter().map(|p|p.steps).collect::<Vec<_>>();
      self.commit_clips(record_launcher_actions(self.clips.clone(),a,start,&steps));
      self.status=format!("Session launch recorded into Arrangement at step {start}");
     }
    }
   });self.session_open=open;
  }
  #[cfg(windows)]
  {
   self.poll_plugin_state_capture();
   self.poll_plugin_apply();
   if !self.plugin_manager.capture_pending&&!self.plugin_manager.apply_pending{
    self.plugin_manager.owners.retain(|p|p.instance.audio_leased());
   }
   for owner in &self.plugin_manager.owners{owner.instance.service_main_thread();}
  }
  #[cfg(windows)]
  let mut apply=false;
  #[cfg(windows)]
  let mut capture=false;
  #[cfg(windows)]
  let mut bypass_updates=Vec::new();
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
        add=Some(Assignment{destination:if m.target_instrument{Destination::Instrument(m.target_bus)}else{Destination::Insert{bus:m.target_bus,slot:m.target_slot}},path:path.clone(),plugin_id:p.id.clone(),bypass:true,state:vec![],parameter_values:vec![]});
      }}
    }});
    if let Some(a)=add{
      if m.assignments.iter().any(|old|old.destination==a.destination){m.inspect_status="Destination already assigned; remove it first".into();}
      else{m.assignments.push(a);if let Err(e)=validate(&m.assignments){m.assignments.pop();m.inspect_status=e.into();}}
    }
   }
   ui.separator();
   ui.label("Saved assignments (explicit activation required)");
   let mut remove=None;
   #[cfg(windows)]
   let mut parameter_target=None;
   for (i,a) in m.assignments.iter_mut().enumerate(){ui.horizontal(|ui|{
     ui.label(format!("{:?}: {}",a.destination,a.plugin_id));
     #[cfg(windows)]
     let previous=a.bypass;
     ui.checkbox(&mut a.bypass,"Bypass");
     #[cfg(windows)]
     if previous!=a.bypass{bypass_updates.push((a.destination,previous,a.bypass));}
     #[cfg(windows)]
     if ui.button("Parameters").clicked(){parameter_target=Some(a.destination);}
     if ui.button("Remove").clicked(){remove=Some(i);}
   });}
   if let Some(i)=remove{m.assignments.remove(i);}
   #[cfg(windows)]
   {
    if let Some(target)=parameter_target{m.parameter_target=Some(target);m.parameter_editor_open=true;}
    if ui.add_enabled(!m.capture_pending&&!m.apply_pending,egui::Button::new("Apply plugin graph")).clicked(){apply=true;}
    if ui.add_enabled(!m.owners.is_empty()&&!m.capture_pending&&!m.apply_pending,egui::Button::new("Capture current plugin states")).clicked(){capture=true;}
   }
   ui.small("Live Bypass and parameter changes are sent to the audio thread. Capture states briefly suspends the plugin graph, snapshots it on the main thread, then resumes it.");
  });}
  #[cfg(windows)]
  {
   for (destination,previous,bypass) in bypass_updates{
    let active=self.plugin_manager.owners.iter().any(|p|p.instance.audio_leased());
    if active&&!self.send(Command::PluginBypass(destination,bypass)){
     if let Some(a)=self.plugin_manager.assignments.iter_mut().find(|a|a.destination==destination){a.bypass=previous;}
    }else if active{
     self.plugin_manager.pdc_dirty=true;
    }
   }
   if capture{
    if self.send(Command::PluginGraph(Box::new(fl_rust_audio::plugin_host::graph::ClapInserts::new()))){
     self.plugin_manager.capture_pending=true;
     self.status="Suspending CLAP graph to capture plugin states…".into();
    }
   }
   if apply{self.apply_plugin_graph();}
   if self.plugin_manager.pdc_dirty&&!ctx.input(|i|i.pointer.any_down()){
    self.plugin_manager.pdc_dirty=false;
    self.refresh_plugin_pdc();
   }
   self.plugin_parameter_editor(ctx);
   self.apply_plugin_automation();
  }
 }
}

#[cfg(windows)]
impl Studio{
 fn apply_plugin_graph(&mut self){
  use fl_rust_audio::plugin_host::{graph::ClapInserts,project::validate};
  if self._stream.is_none(){self.status="Audio device unavailable".into();return;}
  if self.plugin_manager.capture_pending||self.plugin_manager.apply_pending{return;}
  if let Err(e)=validate(&self.plugin_manager.assignments){self.status=e.into();return;}
  if rfd::MessageDialog::new().set_title("Activate native plugins?").set_description("CLAP binaries execute native code inside FL Rust Studio. Continue only if every assigned plugin is trusted.").set_buttons(rfd::MessageButtons::YesNo).show()!=rfd::MessageDialogResult::Yes{return;}
  if self.plugin_manager.owners.iter().any(|p|p.instance.audio_leased()){
   if self.send(Command::PluginGraph(Box::new(ClapInserts::new()))){
    self.plugin_manager.apply_pending=true;
    self.plugin_manager.pdc_dirty=false;
    self.status="Stopping the previous CLAP graph before reloading plugin instances…".into();
   }
   return;
  }
  self.build_plugin_graph();
 }
 fn poll_plugin_apply(&mut self){
  if !self.plugin_manager.apply_pending||self.plugin_manager.owners.iter().any(|p|p.instance.audio_leased()){return;}
  self.plugin_manager.owners.clear();
  self.plugin_manager.apply_pending=false;
  self.build_plugin_graph();
 }
 fn build_plugin_graph(&mut self){
  use fl_rust_audio::plugin_host::{clap::Module,graph::ClapInserts,project::Destination};
  let rate=self.meter.rate.load(Ordering::Relaxed) as f64;
  let mut owners=Vec::new();
  let mut parameter_sets=Vec::new();
  let mut graph=Box::new(ClapInserts::new());
  let result=(||->Result<(),String>{
   let mut modules=std::collections::HashMap::new();
   for a in &self.plugin_manager.assignments{
    let path=a.path.canonicalize().map_err(|e|e.to_string())?;
    let module=if let Some(m)=modules.get(&path){std::rc::Rc::clone(m)}else{
     let m=std::rc::Rc::new(unsafe{Module::open(&path)}?);modules.insert(path,m.clone());m
    };
    let mut instance=module.instantiate(&a.plugin_id)?;
    if !a.state.is_empty(){instance.load_state(&a.state).map_err(str::to_owned)?;}
    let parameters:Vec<_>=instance.parameters().into_iter().take(512).collect();
    for (id,value) in &a.parameter_values{
     if parameters.iter().any(|p|p.id==*id){
      instance.set_parameter(*id,*value).map_err(|e|format!("{} parameter {id}: {e}",a.plugin_id))?;
     }
    }
    instance.activate(rate,128)?;
    let values=parameters.iter().map(|p|instance.parameter_value(p.id).unwrap_or(p.default).clamp(p.min,p.max)).collect();
    let handle=instance.audio_handle().map_err(str::to_owned)?;
    let attached=match a.destination{
     Destination::Instrument(ch)=>graph.attach_instrument(ch as usize,handle),
     Destination::Insert{bus,slot}=>graph.attach_slot(bus as usize,slot as usize,handle),
    };
    if !attached{return Err(format!("Incompatible plugin destination: {}",a.plugin_id));}
    if !graph.set_initial_bypass(a.destination,a.bypass){return Err(format!("Cannot configure bypass: {}",a.plugin_id));}
    parameter_sets.push(PluginParameterSet{destination:a.destination,plugin_id:a.plugin_id.clone(),parameters,values});
    owners.push(PluginOwner{destination:a.destination,path:a.path.clone(),plugin_id:a.plugin_id.clone(),instance});
   }
   self.configure_plugin_pdc(&mut graph)?;
   Ok(())
  })();
  if let Err(e)=result{drop(graph);self.status=e;return;}
  if self.send(Command::PluginGraph(graph)){
   self.plugin_manager.owners=owners;
   self.plugin_manager.parameter_sets=parameter_sets;
   self.plugin_manager.parameter_target=self.plugin_manager.parameter_sets.first().map(|p|p.destination);
   self.plugin_manager.state_dirty=false;
   self.status="CLAP graph queued: parameter editor, live bypass and latency compensation enabled".into();
  }
 }
}
impl Studio{
 pub(super) fn plugin_routing_changed(&mut self){
  #[cfg(windows)]
  if !self.plugin_manager.owners.is_empty(){self.plugin_manager.pdc_dirty=true;}
 }
}
#[cfg(windows)]
impl Studio{
 fn configure_plugin_pdc(&self,graph:&mut fl_rust_audio::plugin_host::graph::ClapInserts)->Result<(),String>{
  let mut edges=[0u32;32];
  for from in 0..32{for to in 0..32{if self.sends[from][to]>0.0{edges[from]|=1u32<<to;}}}
  let order=fl_rust_audio::latency::topological_order(edges).ok_or("Mixer send graph contains a cycle")?;
  if !graph.prepare_pdc(order,edges,self.direct,self.routing){return Err("Cannot prepare plugin latency compensation (PDC) within memory/latency limits".into());}
  Ok(())
 }
 #[cfg(windows)]
 fn refresh_plugin_pdc(&mut self){
  if self.plugin_manager.owners.is_empty()||self._stream.is_none(){return;}
  let mut instrument_latency=[None;32];
  let mut insert_latency=[0u32;33];
  for i in 0..self.plugin_manager.owners.len(){
   let owner=&self.plugin_manager.owners[i];
   let Some(assignment)=self.plugin_manager.assignments.iter().find(|a|a.destination==owner.destination)else{continue;};
   if assignment.bypass||self.plugin_manager.owners[i+1..].iter().any(|later|later.destination==owner.destination){continue;}
   let latency=owner.instance.latency_samples().unwrap_or(0);
   match owner.destination{
    fl_rust_audio::plugin_host::project::Destination::Instrument(ch)=>instrument_latency[ch as usize]=Some(latency),
    fl_rust_audio::plugin_host::project::Destination::Insert{bus,..}=>{
     let Some(total)=insert_latency[bus as usize].checked_add(latency)else{self.status="CLAP latency overflow; previous PDC retained".into();return;};
     insert_latency[bus as usize]=total;
    }
   }
  }
  let mut edges=[0u32;32];
  for from in 0..32{for to in 0..32{if self.sends[from][to]>0.0{edges[from]|=1u32<<to;}}}
  let Some(order)=fl_rust_audio::latency::topological_order(edges)else{self.status="Mixer graph cycle; previous PDC retained".into();return;};
  let Some(plan)=fl_rust_audio::plugin_host::graph::PluginPdc::prepare(instrument_latency,insert_latency,order,edges,self.direct,self.routing)else{
   self.status="Cannot update plugin PDC within memory/latency limits; previous plan retained".into();return;
  };
  if self.send(Command::PluginPdc(Box::new(plan))){self.status="Plugin latency compensation updated".into();}
 }
 fn poll_plugin_state_capture(&mut self){
  if !self.plugin_manager.capture_pending||self.plugin_manager.owners.iter().any(|p|p.instance.audio_leased()){return;}
  let indices={
   let m=&self.plugin_manager;
   m.assignments.iter().map(|a|m.owners.iter().rposition(|o|o.destination==a.destination&&o.path==a.path&&o.plugin_id==a.plugin_id).ok_or_else(||format!("Missing live instance for {}",a.plugin_id))).collect::<Result<Vec<_>,_>>()
  };
  let indices=match indices{Ok(v)=>v,Err(e)=>{self.plugin_manager.capture_pending=false;self.status=e;return;}};
  let mut saved=0usize;let mut failures=Vec::new();
  {
   let m=&mut self.plugin_manager;
   let (assignments,owners)=(&mut m.assignments,&m.owners);
   for (assignment,index) in assignments.iter_mut().zip(indices.iter().copied()){
    match owners[index].instance.save_state(){
     Ok(state)=>{assignment.state=state;saved+=1;}
     Err(error)=>failures.push(format!("{}: {error}",assignment.plugin_id)),
    }
   }
  }
  let graph_result=(||->Result<Box<fl_rust_audio::plugin_host::graph::ClapInserts>,String>{
   let mut graph=Box::new(fl_rust_audio::plugin_host::graph::ClapInserts::new());
   {
    let m=&mut self.plugin_manager;
    for (assignment,index) in m.assignments.iter().zip(indices.iter().copied()){
     let handle=m.owners[index].instance.audio_handle().map_err(str::to_owned)?;
     let attached=match assignment.destination{
      fl_rust_audio::plugin_host::project::Destination::Instrument(ch)=>graph.attach_instrument(ch as usize,handle),
      fl_rust_audio::plugin_host::project::Destination::Insert{bus,slot}=>graph.attach_slot(bus as usize,slot as usize,handle),
     };
     if !attached{return Err(format!("Cannot restore plugin {}",assignment.plugin_id));}
     if !graph.set_initial_bypass(assignment.destination,assignment.bypass){return Err("Cannot restore plugin bypass state".into());}
    }
   }
   self.configure_plugin_pdc(&mut graph)?;
   Ok(graph)
  })();
  let graph=match graph_result{Ok(g)=>g,Err(e)=>{self.plugin_manager.capture_pending=false;self.status=format!("Plugin state captured, but graph restart failed: {e}");return;}};
  if self.send(Command::PluginGraph(graph)){
   let keep:std::collections::HashSet<usize>=indices.into_iter().collect();
   self.plugin_manager.owners=std::mem::take(&mut self.plugin_manager.owners).into_iter().enumerate().filter_map(|(i,o)|keep.contains(&i).then_some(o)).collect();
   self.plugin_manager.capture_pending=false;
   self.plugin_manager.state_dirty=!failures.is_empty();
   self.status=if failures.is_empty(){format!("Captured and restored state for {saved} CLAP plugins")}else{format!("Captured {saved} plugin states; {} plugins do not support state snapshots",failures.len())};
  }else{
   self.plugin_manager.capture_pending=false;
   self.status="Plugin states captured, but the audio queue is full; use Apply plugin graph to resume".into();
  }
 }
 fn plugin_parameter_editor(&mut self,ctx:&egui::Context){
  if !self.plugin_manager.parameter_editor_open{return;}
  let title=self.plugin_manager.parameter_target.and_then(|target|self.plugin_manager.parameter_sets.iter().find(|p|p.destination==target).map(|p|format!("CLAP Parameters — {}",p.plugin_id))).unwrap_or_else(||"CLAP Parameter Editor".into());
  let mut open=self.plugin_manager.parameter_editor_open;
  let mut changes=Vec::new();
  let mut automation_add=Vec::new();
  egui::Window::new(title).open(&mut open).default_size([520.0,560.0]).show(ctx,|ui|{
   if let Some(target)=self.plugin_manager.parameter_target{
    if let Some(set)=self.plugin_manager.parameter_sets.iter_mut().find(|p|p.destination==target){
     ui.label(format!("{} exposed parameters",set.parameters.len()));
     egui::ScrollArea::vertical().show(ui,|ui|{
      for (index,parameter) in set.parameters.iter().enumerate(){
       if parameter.flags&8!=0{ui.label(format!("{} (read only)",parameter.name));continue;}
       if (parameter.max-parameter.min).abs()<f64::EPSILON{ui.label(format!("{}: {}",parameter.name,parameter.default));continue;}
       let old=set.values[index];
       let mut value=old.clamp(parameter.min,parameter.max);
       ui.horizontal(|ui|{
        let mut slider=egui::Slider::new(&mut value,parameter.min..=parameter.max).text(parameter.name.as_str());
        if parameter.flags&1!=0{slider=slider.step_by(1.0);}
        if ui.add(slider).changed(){
         let updated=value;
         if let Some(event)=fl_rust_audio::plugin_host::clap::AutomationEvent::new(0,parameter,updated){
          set.values[index]=updated;changes.push((target,event,index,old,parameter.id,updated));
         }
        }
        let min=parameter.min as f32;let max=parameter.max as f32;
        let current=value as f32;
        if min.is_finite()&&max.is_finite()&&min<max&&ui.small_button("A").on_hover_text("Create an automation lane for this plugin parameter").clicked(){automation_add.push((target,parameter.id,min,max,current));}
       });
      }
     });
    }else{ui.label("Apply the plugin graph to inspect its parameters.");}
   }else{ui.label("Select Parameters on an assigned plugin.");}
  });
  self.plugin_manager.parameter_editor_open=open;
  for (destination,param_id,min,max,value) in automation_add{
   let bus=match destination{fl_rust_audio::plugin_host::project::Destination::Instrument(ch)=>ch as usize,fl_rust_audio::plugin_host::project::Destination::Insert{bus,..}=>bus as usize};
   let target=fl_rust_audio::automation::Target::PluginParameter{destination,parameter_id:param_id,min,max};
   if !self.automation.iter().any(|lane|lane.bus==bus&&lane.target==target){
    let mut lanes=self.automation.clone();
    lanes.push(fl_rust_audio::automation::Lane{bus,target,points:vec![fl_rust_audio::automation::Point{beat:0.0,value:value.clamp(min,max)},fl_rust_audio::automation::Point{beat:4.0,value:value.clamp(min,max)}],curve:fl_rust_audio::automation::CurveMode::Linear});
    if lanes.iter().all(fl_rust_audio::automation::Lane::valid)&&self.send(Command::Automation(lanes.clone())){self.automation=lanes;self.status=format!("Automation lane created for plugin parameter {param_id}");}
   }
  }
  for (destination,event,index,previous,param_id,value) in changes{
   if self.send(Command::PluginParameter(destination,event)){
    if let Some(assignment)=self.plugin_manager.assignments.iter_mut().find(|a|a.destination==destination){
     assignment.parameter_values.retain(|(id,_)|*id!=param_id);
     assignment.parameter_values.push((param_id,value));
    }
    self.plugin_manager.state_dirty=true;
   }else if let Some(set)=self.plugin_manager.parameter_sets.iter_mut().find(|p|p.destination==destination){
    if let Some(value)=set.values.get_mut(index){*value=previous;}
   }
  }
 }
}


#[cfg(windows)]
impl Studio{
 fn apply_plugin_automation(&mut self){
  if !self.song||!self.transport_playing{return;}
  let beat=f32::from_bits(self.meter.beat.load(Ordering::Relaxed)) as f64;
  let mut pending=Vec::new();
  for set in &self.plugin_manager.parameter_sets{for (index,parameter) in set.parameters.iter().enumerate(){
   let target=fl_rust_audio::automation::Target::PluginParameter{destination:set.destination,parameter_id:parameter.id,min:parameter.min as f32,max:parameter.max as f32};
   if let Some(lane)=self.automation.iter().find(|lane|lane.target==target){if let Some(value)=lane.value(beat){
    let value=(value as f64).clamp(parameter.min,parameter.max);
    if (set.values[index]-value).abs()>0.0001{if let Some(event)=fl_rust_audio::plugin_host::clap::AutomationEvent::new(0,parameter,value){pending.push((set.destination,index,value,event));}}
   }}
  }}
  for (destination,index,value,event) in pending{if self.send(Command::PluginParameter(destination,event)){
   if let Some(set)=self.plugin_manager.parameter_sets.iter_mut().find(|set|set.destination==destination){if let Some(current)=set.values.get_mut(index){*current=value;}}
   self.plugin_manager.state_dirty=true;
  }}
 }
}
#[cfg(test)]
mod launcher_sync_tests{
 use super::*;
 #[test]fn arrangement_to_launcher_uses_earliest_clip_per_four_bar_scene(){
  let clips=[Clip{pattern:2,start:80,track:1,length:0,offset:0},Clip{pattern:1,start:72,track:1,length:0,offset:0},Clip{pattern:3,start:64,track:0,length:0,offset:0},Clip{pattern:0,start:600,track:0,length:0,offset:0}];
  let slots=launcher_from_arrangement(&clips,4);assert_eq!(slots[1][1],Some(1));assert_eq!(slots[1][0],Some(3));assert_eq!(slots[0][0],None);
 }
 #[test]fn launcher_to_arrangement_uses_fixed_scene_origin(){let mut slots=[[None;8];8];slots[2][3]=Some(5);assert_eq!(clips_from_launcher(&slots,6),vec![Clip{pattern:5,start:128,track:3,length:0,offset:0}]);}
 #[test]fn recorded_launch_replaces_only_the_overlapping_track_clip(){
  use fl_rust_audio::session::Launch;
  let clips=vec![Clip{pattern:0,start:0,track:0,length:0,offset:0},Clip{pattern:1,start:0,track:1,length:0,offset:0}];
  let next=record_launcher_actions(clips,[Some(Launch::Pattern(2)),None,None,None,None,None,None,None],16,&[64,32,64]);
  assert_eq!(next.len(),2);assert!(next.contains(&Clip{pattern:2,start:16,track:0,length:0,offset:0}));assert!(next.contains(&Clip{pattern:1,start:0,track:1,length:0,offset:0}));
 }
}
