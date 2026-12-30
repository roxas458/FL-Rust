//! Windows CLAP entry and factory discovery. Explicit loading of trusted plugins only.
use std::{ffi::{c_char,c_void,CStr,CString},path::Path,os::windows::ffi::OsStrExt,ptr::NonNull};
#[link(name="kernel32")]
unsafe extern "system" {
 fn LoadLibraryExW(path:*const u16,file:*mut c_void,flags:u32)->*mut c_void;
 fn GetProcAddress(module:*mut c_void,name:*const c_char)->*mut c_void;
 fn FreeLibrary(module:*mut c_void)->i32;
}
#[repr(C)]
#[derive(Clone,Copy)]
pub struct Version{pub major:u32,pub minor:u32,pub revision:u32}
#[repr(C)]
struct Entry{version:Version,init:Option<unsafe extern "C" fn(*const c_char)->bool>,deinit:Option<unsafe extern "C" fn()>,factory:Option<unsafe extern "C" fn(*const c_char)->*const c_void>}
#[repr(C)]
struct Descriptor{version:Version,id:*const c_char,name:*const c_char,vendor:*const c_char,url:*const c_char,manual:*const c_char,support:*const c_char,version_text:*const c_char,description:*const c_char,features:*const *const c_char}
#[repr(C)]
struct Factory{count:Option<unsafe extern "C" fn(*const Factory)->u32>,descriptor:Option<unsafe extern "C" fn(*const Factory,u32)->*const Descriptor>,create:Option<unsafe extern "C" fn(*const Factory,*const Host,*const c_char)->*const Plugin>}
struct Library(NonNull<c_void>);
impl Drop for Library{fn drop(&mut self){unsafe{FreeLibrary(self.0.as_ptr());}}}
pub struct Module{entry:NonNull<Entry>,factory:NonNull<Factory>,_library:Library}
#[derive(Debug,Clone)]
pub struct PluginInfo{pub id:String,pub name:String}
impl Module{
 /// # Safety
 /// The caller must trust the binary: native plugins execute arbitrary code in this process.
 pub unsafe fn open(path:&Path)->Result<Self,String>{
  let path=path.canonicalize().map_err(|e|e.to_string())?;
  if !path.is_file()||super::classify(&path)!=Some(super::Format::Clap){return Err("Expected CLAP file".into());}
  let utf8=CString::new(path.to_str().ok_or("Non UTF-8 path")?).map_err(|_|"Invalid path")?;
  let wide:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
  let library=Library(NonNull::new(unsafe{LoadLibraryExW(wide.as_ptr(),std::ptr::null_mut(),0x1100)}).ok_or("Cannot load CLAP library")?);
  let entry=NonNull::new(unsafe{GetProcAddress(library.0.as_ptr(),c"clap_entry".as_ptr())}.cast::<Entry>()).ok_or("Missing clap_entry")?;
  let e=unsafe{entry.as_ref()};
  if e.version.major!=1{return Err("Unsupported CLAP ABI".into());}
  let init=e.init.ok_or("Missing init")?;let deinit=e.deinit.ok_or("Missing deinit")?;let factory=e.factory.ok_or("Missing get_factory")?;
  if !unsafe{init(utf8.as_ptr())}{return Err("CLAP initialization failed".into());}
  let Some(factory)=NonNull::new(unsafe{factory(c"clap.plugin-factory".as_ptr())}.cast_mut().cast::<Factory>())else{unsafe{deinit()};return Err("Missing plugin factory".into());};
  Ok(Self{entry,factory,_library:library})
 }
 pub fn plugins(&self)->Vec<PluginInfo>{
  let f=unsafe{self.factory.as_ref()};let (Some(count),Some(descriptor))=(f.count,f.descriptor)else{return vec![];};
  let mut out=Vec::new();
  for i in 0..unsafe{count(self.factory.as_ptr())}.min(4096){
   let Some(d)=(unsafe{descriptor(self.factory.as_ptr(),i).as_ref()})else{continue;};
   if d.version.major!=1||d.id.is_null()||d.name.is_null(){continue;}
   let id=unsafe{CStr::from_ptr(d.id)}.to_string_lossy().into_owned();
   let name=unsafe{CStr::from_ptr(d.name)}.to_string_lossy().into_owned();
   if !id.is_empty()&&!out.iter().any(|p:&PluginInfo|p.id==id){out.push(PluginInfo{id,name});}
  }out
 }
}
impl Drop for Module{fn drop(&mut self){if let Some(f)=unsafe{self.entry.as_ref()}.deinit{unsafe{f()};}}}

#[repr(C)]
struct Host {
 version:Version,data:*mut c_void,name:*const c_char,vendor:*const c_char,url:*const c_char,version_text:*const c_char,
 extension:unsafe extern "C" fn(*const Host,*const c_char)->*const c_void,
 restart:unsafe extern "C" fn(*const Host),process:unsafe extern "C" fn(*const Host),callback:unsafe extern "C" fn(*const Host),
}
#[repr(C)]
struct Plugin {
 descriptor:*const Descriptor,data:*mut c_void,
 init:unsafe extern "C" fn(*const Plugin)->bool,
 destroy:unsafe extern "C" fn(*const Plugin),
 activate:unsafe extern "C" fn(*const Plugin,f64,u32,u32)->bool,
 deactivate:unsafe extern "C" fn(*const Plugin),
 start:unsafe extern "C" fn(*const Plugin)->bool,
 stop:unsafe extern "C" fn(*const Plugin),
 reset:unsafe extern "C" fn(*const Plugin),
 process:unsafe extern "C" fn(*const Plugin,*const Process)->i32,
 extension:unsafe extern "C" fn(*const Plugin,*const c_char)->*const c_void,
 main_thread:unsafe extern "C" fn(*const Plugin),
}
#[repr(C)]
struct AudioBuffer{data32:*mut *mut f32,data64:*mut *mut f64,channels:u32,latency:u32,constant_mask:u64}
#[repr(C)]
struct InputEvents{ctx:*mut c_void,size:unsafe extern "C" fn(*const InputEvents)->u32,get:unsafe extern "C" fn(*const InputEvents,u32)->*const c_void}
#[repr(C)]
struct OutputEvents{ctx:*mut c_void,push:unsafe extern "C" fn(*const OutputEvents,*const c_void)->bool}
#[repr(C)]
struct Process{steady_time:i64,frames:u32,transport:*const c_void,inputs:*const AudioBuffer,outputs:*mut AudioBuffer,input_count:u32,output_count:u32,events:*const InputEvents,out_events:*const OutputEvents}
#[repr(C)]
struct PortInfo{id:u32,name:[c_char;256],flags:u32,channels:u32,port_type:*const c_char,in_place_pair:u32}
#[repr(C)]
struct AudioPorts{count:unsafe extern "C" fn(*const Plugin,bool)->u32,get:unsafe extern "C" fn(*const Plugin,u32,bool,*mut PortInfo)->bool}
use std::sync::atomic::{AtomicU32,Ordering};
unsafe extern "C" fn no_extension(_: *const Host,_:*const c_char)->*const c_void{std::ptr::null()}
unsafe fn request(h:*const Host,bit:u32){let data=unsafe{(*h).data.cast::<AtomicU32>()};unsafe{(*data).fetch_or(bit,Ordering::Relaxed);}}
unsafe extern "C" fn restart(h:*const Host){unsafe{request(h,1)}}
unsafe extern "C" fn wake(h:*const Host){unsafe{request(h,2)}}
unsafe extern "C" fn callback(h:*const Host){unsafe{request(h,4)}}
unsafe extern "C" fn reject_event(_: *const OutputEvents,_:*const c_void)->bool{false}
/// Single-threaded prototype. The module outlives every instance.
/// Do not transfer to the audio callback until CLAP thread ownership is implemented.
pub struct Instance{
 plugin:NonNull<Plugin>,_module:std::rc::Rc<Module>,_host:Box<Host>,requests:Box<AtomicU32>,
 lease:std::sync::Arc<std::sync::atomic::AtomicBool>,
 active:bool,running:bool,max_frames:u32,inputs:u32,
}
impl Module{
 pub fn instantiate(self:&std::rc::Rc<Self>,id:&str)->Result<Instance,String>{
  let id=CString::new(id).map_err(|_|"Invalid plugin ID")?;
  let mut requests=Box::new(AtomicU32::new(0));
  let host=Box::new(Host{version:Version{major:1,minor:2,revision:0},data:(&mut *requests as *mut AtomicU32).cast(),name:c"FL Rust Studio".as_ptr(),vendor:c"FL Rust Studio".as_ptr(),url:c"https://github.com/roxas458/FL-Rust".as_ptr(),version_text:c"0.8.0-dev".as_ptr(),extension:no_extension,restart,process:wake,callback});
  let create=unsafe{self.factory.as_ref()}.create.ok_or("Missing create_plugin")?;
  let plugin=NonNull::new(unsafe{create(self.factory.as_ptr(),&*host,id.as_ptr())}.cast_mut()).ok_or("Plugin creation failed")?;
  let instance=Instance{plugin,_module:self.clone(),_host:host,requests,lease:std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),active:false,running:false,max_frames:0,inputs:0};
  if !unsafe{(plugin.as_ref().init)(plugin.as_ptr())}{return Err("Plugin init failed".into());}
  Ok(instance)
 }
}
impl Instance{
 pub fn audio_leased(&self)->bool{self.lease.load(Ordering::Acquire)}
 pub fn service_main_thread(&self)->u32{
  let flags=self.requests.swap(0,Ordering::Relaxed);
  if flags&4!=0{unsafe{(self.plugin.as_ref().main_thread)(self.plugin.as_ptr())};}
  flags
 }
 pub fn activate(&mut self,rate:f64,max_frames:u32)->Result<(),String>{
  if self.lease.load(Ordering::Acquire){return Err("Audio lease outstanding".into());}
  if self.active||!rate.is_finite()||!(8000.0..=384000.0).contains(&rate)||!(1..=8192).contains(&max_frames){return Err("Invalid activation".into());}
  let p=unsafe{self.plugin.as_ref()};
  let ports=unsafe{(p.extension)(self.plugin.as_ptr(),c"clap.audio-ports".as_ptr()).cast::<AudioPorts>().as_ref()}.ok_or("Missing audio ports")?;
  let inputs=unsafe{(ports.count)(self.plugin.as_ptr(),true)};
  if inputs>1||unsafe{(ports.count)(self.plugin.as_ptr(),false)}!=1{return Err("Only one stereo output and zero or one stereo input supported".into());}
  for input in [true,false]{if input&&inputs==0{continue;}let mut info:PortInfo=unsafe{std::mem::zeroed()};if !unsafe{(ports.get)(self.plugin.as_ptr(),0,input,&mut info)}||info.channels!=2{return Err("Expected stereo port".into());}}
  if !unsafe{(p.activate)(self.plugin.as_ptr(),rate,1,max_frames)}{return Err("Activation failed".into());}
  self.active=true;self.max_frames=max_frames;self.inputs=inputs;Ok(())
 }
 pub fn start(&mut self)->bool{
  if self.lease.load(Ordering::Acquire){return false;}
  if !self.active||self.running{return false;}
  self.running=unsafe{(self.plugin.as_ref().start)(self.plugin.as_ptr())};self.running
 }
 pub fn stop(&mut self){if self.running{unsafe{(self.plugin.as_ref().stop)(self.plugin.as_ptr())};self.running=false;}}
 pub fn deactivate(&mut self){if self.lease.load(Ordering::Acquire){return;}self.stop();if self.active{unsafe{(self.plugin.as_ref().deactivate)(self.plugin.as_ptr())};self.active=false;}}
 pub fn process_stereo(&mut self,input:&mut [Vec<f32>;2],output:&mut [Vec<f32>;2],frames:usize)->Result<i32,&'static str>{
  self.process_events(input,output,frames,&[])
 }
 pub fn process_events(&mut self,input:&mut [Vec<f32>;2],output:&mut [Vec<f32>;2],frames:usize,midi:&[MidiEvent])->Result<i32,&'static str>{
  self.process_automation(input,output,frames,midi,&[])
 }
 pub fn process_automation(&mut self,input:&mut [Vec<f32>;2],output:&mut [Vec<f32>;2],frames:usize,midi:&[MidiEvent],params:&[AutomationEvent])->Result<i32,&'static str>{
  process_block(self.plugin,self.running,self.max_frames,self.inputs,input,output,frames,midi,params)
 }
}
impl Drop for Instance{fn drop(&mut self){
 if self.lease.load(Ordering::Acquire){
  // Fail closed: keep native code and host alive if owner is prematurely dropped.
  // Normal shutdown returns the audio lease before dropping the owner.
  std::mem::forget(self._module.clone());
  let replacement=Box::new(unsafe{std::ptr::read(&*self._host)});
  let host=std::mem::replace(&mut self._host,replacement);
  std::mem::forget(host);
  let requests=std::mem::replace(&mut self.requests,Box::new(AtomicU32::new(0)));
  std::mem::forget(requests);
  return;
 }
 self.deactivate();unsafe{(self.plugin.as_ref().destroy)(self.plugin.as_ptr())};
}}

#[repr(C)]
#[derive(Clone,Copy,Debug)]
struct EventHeader{size:u32,time:u32,space:u16,kind:u16,flags:u32}
#[repr(C)]
#[derive(Clone,Copy,Debug)]
pub struct MidiEvent{header:EventHeader,port:u16,data:[u8;3]}
impl MidiEvent{
 pub fn new(time:u32,port:u16,data:[u8;3])->Option<Self>{
  if !(0x80..=0xef).contains(&data[0])||data[1]>127||data[2]>127{return None;}
  Some(Self{header:EventHeader{size:std::mem::size_of::<Self>() as u32,time,space:0,kind:10,flags:0},port,data})
 }
}
fn valid_midi(events:&[MidiEvent],frames:usize)->bool{
 events.len()<=4096&&events.iter().all(|e|(e.header.time as usize)<frames)&&events.windows(2).all(|w|w[0].header.time<=w[1].header.time)
}
struct MidiList<'a>{events:&'a [MidiEvent]}
unsafe extern "C" fn midi_size(e:*const InputEvents)->u32{
 let list=unsafe{&*((*e).ctx.cast::<MidiList<'_>>())};list.events.len() as u32
}
unsafe extern "C" fn midi_get(e:*const InputEvents,i:u32)->*const c_void{
 let list=unsafe{&*((*e).ctx.cast::<MidiList<'_>>())};
 list.events.get(i as usize).map_or(std::ptr::null(),|v|(v as *const MidiEvent).cast())
}
#[repr(C)]
struct OStream{ctx:*mut c_void,write:unsafe extern "C" fn(*const OStream,*const c_void,u64)->i64}
#[repr(C)]
struct IStream{ctx:*mut c_void,read:unsafe extern "C" fn(*const IStream,*mut c_void,u64)->i64}
#[repr(C)]
struct State{save:unsafe extern "C" fn(*const Plugin,*const OStream)->bool,load:unsafe extern "C" fn(*const Plugin,*const IStream)->bool}
const STATE_LIMIT:usize=16*1024*1024;
unsafe extern "C" fn state_write(s:*const OStream,data:*const c_void,n:u64)->i64{
 let v=unsafe{&mut *((*s).ctx.cast::<Vec<u8>>())};
 let Ok(n)=usize::try_from(n)else{return -1;};
 if n==0{return 0;}if data.is_null()||n>STATE_LIMIT-v.len(){return -1;}
 if v.try_reserve(n).is_err(){return -1;}
 v.extend_from_slice(unsafe{std::slice::from_raw_parts(data.cast::<u8>(),n)});n as i64
}
struct StateReader<'a>{bytes:&'a [u8],pos:usize}
unsafe extern "C" fn state_read(s:*const IStream,data:*mut c_void,n:u64)->i64{
 let r=unsafe{&mut *((*s).ctx.cast::<StateReader<'_>>())};
 let n=n.min((r.bytes.len()-r.pos) as u64) as usize;
 if n==0{return 0;}if data.is_null(){return -1;}
 unsafe{std::ptr::copy_nonoverlapping(r.bytes.as_ptr().add(r.pos),data.cast::<u8>(),n)};r.pos+=n;n as i64
}
impl Instance{
 fn state_extension(&self)->Option<&State>{unsafe{(self.plugin.as_ref().extension)(self.plugin.as_ptr(),c"clap.state".as_ptr()).cast::<State>().as_ref()}}
 pub fn save_state(&self)->Result<Vec<u8>,&'static str>{
  if self.running||self.lease.load(Ordering::Acquire){return Err("Stop processing before saving");}
  let state=self.state_extension().ok_or("State extension unavailable")?;
  let mut bytes=Vec::new();let stream=OStream{ctx:(&mut bytes as *mut Vec<u8>).cast(),write:state_write};
  if unsafe{(state.save)(self.plugin.as_ptr(),&stream)}{Ok(bytes)}else{Err("State save failed")}
 }
 pub fn load_state(&mut self,bytes:&[u8])->Result<(),&'static str>{
  if self.active||bytes.len()>STATE_LIMIT{return Err("Deactivate before restoring state or reduce state size");}
  let state=self.state_extension().ok_or("State extension unavailable")?;
  let mut reader=StateReader{bytes,pos:0};let stream=IStream{ctx:(&mut reader as *mut StateReader<'_>).cast(),read:state_read};
  if unsafe{(state.load)(self.plugin.as_ptr(),&stream)}{Ok(())}else{Err("State restore failed")}
 }
}
#[test]
fn midi_validation(){
 let a=MidiEvent::new(0,0,[0x90,60,100]).unwrap();let b=MidiEvent::new(127,0,[0x80,60,0]).unwrap();
 assert!(valid_midi(&[a,b],128));assert!(!valid_midi(&[b,a],128));assert!(!valid_midi(&[b],127));
 assert!(MidiEvent::new(0,0,[0x90,128,100]).is_none());assert_eq!(std::mem::size_of::<MidiEvent>(),24);
}

#[repr(C)]
struct ParamInfo{ id:u32,flags:u32,cookie:*mut c_void,name:[c_char;256],module:[c_char;1024],min:f64,max:f64,default:f64 }
#[repr(C)]
struct Params{
 count:unsafe extern "C" fn(*const Plugin)->u32,
 info:unsafe extern "C" fn(*const Plugin,u32,*mut ParamInfo)->bool,
 value:unsafe extern "C" fn(*const Plugin,u32,*mut f64)->bool,
 to_text:unsafe extern "C" fn(*const Plugin,u32,f64,*mut c_char,u32)->bool,
 from_text:unsafe extern "C" fn(*const Plugin,u32,*const c_char,*mut f64)->bool,
 flush:unsafe extern "C" fn(*const Plugin,*const InputEvents,*const OutputEvents),
}
#[repr(C)]
struct NotePortInfo{id:u32,supported:u32,preferred:u32,name:[c_char;256]}
#[repr(C)]
struct NotePorts{count:unsafe extern "C" fn(*const Plugin,bool)->u32,get:unsafe extern "C" fn(*const Plugin,u32,bool,*mut NotePortInfo)->bool}
#[derive(Clone,Debug)]
pub struct Parameter{pub id:u32,pub flags:u32,pub name:String,pub module:String,pub min:f64,pub max:f64,pub default:f64}
#[derive(Clone,Debug)]
pub struct NotePort{pub id:u32,pub supported:u32,pub preferred:u32,pub name:String}
fn fixed_text(v:&[c_char])->String{let bytes:Vec<u8>=v.iter().take_while(|&&c|c!=0).map(|&c|c as u8).collect();String::from_utf8_lossy(&bytes).into_owned()}
#[repr(C)]
#[derive(Clone,Copy)]
struct ParamEvent{header:EventHeader,id:u32,cookie:*mut c_void,note_id:i32,port:i16,channel:i16,key:i16,value:f64}
unsafe extern "C" fn one_size(_: *const InputEvents)->u32{1}
unsafe extern "C" fn one_get(e:*const InputEvents,i:u32)->*const c_void{if i==0{unsafe{(*e).ctx.cast_const()}}else{std::ptr::null()}}
impl Instance{
 fn params(&self)->Option<&Params>{unsafe{(self.plugin.as_ref().extension)(self.plugin.as_ptr(),c"clap.params".as_ptr()).cast::<Params>().as_ref()}}
 pub fn parameters(&self)->Vec<Parameter>{
  let Some(p)=self.params()else{return vec![];};let mut out=Vec::new();
  for i in 0..unsafe{(p.count)(self.plugin.as_ptr())}.min(65536){
   let mut info:ParamInfo=unsafe{std::mem::zeroed()};
   if !unsafe{(p.info)(self.plugin.as_ptr(),i,&mut info)}||!info.min.is_finite()||!info.max.is_finite()||!info.default.is_finite()||info.min>info.max||!(info.min..=info.max).contains(&info.default){continue;}
   out.push(Parameter{id:info.id,flags:info.flags,name:fixed_text(&info.name),module:fixed_text(&info.module),min:info.min,max:info.max,default:info.default});
  }out
 }
 pub fn parameter_value(&self,id:u32)->Option<f64>{let p=self.params()?;let mut v=0.;if unsafe{(p.value)(self.plugin.as_ptr(),id,&mut v)}&&v.is_finite(){Some(v)}else{None}}
 /// Main-thread parameter edit while inactive. Active instances require audio-thread event delivery.
 pub fn set_parameter(&mut self,id:u32,value:f64)->Result<(),&'static str>{
  if self.active{return Err("Deactivate before editing parameters");}
  let info=self.parameters().into_iter().find(|p|p.id==id).ok_or("Unknown parameter")?;
  if !value.is_finite()||!(info.min..=info.max).contains(&value)||info.flags&8!=0{return Err("Invalid or read-only parameter");}
  let value=if info.flags&1!=0{value.trunc()}else{value};
  let p=self.params().ok_or("Parameters unavailable")?;
  let mut event=ParamEvent{header:EventHeader{size:std::mem::size_of::<ParamEvent>() as u32,time:0,space:0,kind:5,flags:0},id,cookie:std::ptr::null_mut(),note_id:-1,port:-1,channel:-1,key:-1,value};
  let input=InputEvents{ctx:(&mut event as *mut ParamEvent).cast(),size:one_size,get:one_get};
  let output=OutputEvents{ctx:std::ptr::null_mut(),push:reject_event};
  unsafe{(p.flush)(self.plugin.as_ptr(),&input,&output)};Ok(())
 }
 pub fn note_ports(&self,input:bool)->Vec<NotePort>{
  let Some(p)=(unsafe{(self.plugin.as_ref().extension)(self.plugin.as_ptr(),c"clap.note-ports".as_ptr()).cast::<NotePorts>().as_ref()})else{return vec![];};
  let mut out=Vec::new();
  for i in 0..unsafe{(p.count)(self.plugin.as_ptr(),input)}.min(256){
   let mut info:NotePortInfo=unsafe{std::mem::zeroed()};
   if unsafe{(p.get)(self.plugin.as_ptr(),i,input,&mut info)}{out.push(NotePort{id:info.id,supported:info.supported,preferred:info.preferred,name:fixed_text(&info.name)});}
  }out
 }
}
#[test]fn fixed_string_is_bounded(){assert_eq!(fixed_text(&[65,66,0,67]),"AB");assert_eq!(fixed_text(&[65,66]),"AB");}

#[repr(transparent)]
#[derive(Clone,Copy)]
pub struct AutomationEvent(ParamEvent);
// SAFETY: the embedded CLAP cookie is always null; the event owns no cross-thread data.
unsafe impl Send for AutomationEvent {}
impl AutomationEvent{
 pub fn new(time:u32,param:&Parameter,value:f64)->Option<Self>{
  if param.flags&8!=0||!value.is_finite()||!(param.min..=param.max).contains(&value){return None;}
  let value=if param.flags&1!=0{value.trunc()}else{value};
  if !(param.min..=param.max).contains(&value){return None;}
  Some(Self(ParamEvent{header:EventHeader{size:std::mem::size_of::<ParamEvent>() as u32,time,space:0,kind:5,flags:0},id:param.id,cookie:std::ptr::null_mut(),note_id:-1,port:-1,channel:-1,key:-1,value}))
 }
 pub fn parameter_id(&self)->u32{self.0.id}
 fn at_block_start(mut self)->Self{self.0.header.time=0;self}
}
fn valid_automation(p:&[AutomationEvent],frames:usize)->bool{
 p.len()<=4096&&p.iter().all(|e|(e.0.header.time as usize)<frames)&&p.windows(2).all(|w|w[0].0.header.time<=w[1].0.header.time)
}
struct MixedList<'a>{midi:&'a [MidiEvent],params:&'a [AutomationEvent],mi:usize,pi:usize,next:usize}
impl MixedList<'_>{
 fn get(&mut self,i:usize)->*const c_void{
  if i>=self.midi.len()+self.params.len(){return std::ptr::null();}
  if i<self.next{self.mi=0;self.pi=0;self.next=0;}
  loop{
   let m=self.midi.get(self.mi);let p=self.params.get(self.pi);
   let ptr=match (m,p){
    (Some(m),Some(p)) if m.header.time<p.0.header.time=>{self.mi+=1;(m as *const MidiEvent).cast()},
    (_,Some(p))=>{self.pi+=1;(&p.0 as *const ParamEvent).cast()},
    (Some(m),None)=>{self.mi+=1;(m as *const MidiEvent).cast()},
    _=>return std::ptr::null(),
   };
   self.next+=1;if self.next==i+1{return ptr;}
  }
 }
}
unsafe extern "C" fn mixed_size(e:*const InputEvents)->u32{
 let list=unsafe{&*((*e).ctx.cast::<MixedList<'_>>())};(list.midi.len()+list.params.len()) as u32
}
unsafe extern "C" fn mixed_get(e:*const InputEvents,i:u32)->*const c_void{
 unsafe{(&mut *((*e).ctx.cast::<MixedList<'_>>())).get(i as usize)}
}
#[repr(C)]
struct Latency{get:unsafe extern "C" fn(*const Plugin)->u32}
impl Instance{
 /// Query on the main thread while activated; does not yet update mixer PDC.
 pub fn latency_samples(&self)->Option<u32>{
  if !self.active{return None;}
  let ext=unsafe{(self.plugin.as_ref().extension)(self.plugin.as_ptr(),c"clap.latency".as_ptr()).cast::<Latency>().as_ref()}?;
  Some(unsafe{(ext.get)(self.plugin.as_ptr())})
 }
}
#[test]fn mixed_event_order(){
 let param=Parameter{id:1,flags:0,name:String::new(),module:String::new(),min:0.,max:1.,default:0.};
 let p=[AutomationEvent::new(4,&param,0.5).unwrap()];
 let m=[MidiEvent::new(0,0,[0x90,60,100]).unwrap(),MidiEvent::new(4,0,[0x80,60,0]).unwrap()];
 let mut l=MixedList{midi:&m,params:&p,mi:0,pi:0,next:0};
 assert_eq!(l.get(0),(&m[0] as *const MidiEvent).cast());assert_eq!(l.get(1),(&p[0].0 as *const ParamEvent).cast());assert_eq!(l.get(2),(&m[1] as *const MidiEvent).cast());assert_eq!(l.get(0),(&m[0] as *const MidiEvent).cast());assert!(l.get(3).is_null());
 assert!(!valid_automation(&p,4));assert!(AutomationEvent::new(0,&param,2.).is_none());
}

/// Prepared stereo node for the offline graph. All audio storage is allocated
/// before processing; the instance and its module remain on their owner thread.
pub struct StereoNode{
 instance:Instance,input:[Vec<f32>;2],output:[Vec<f32>;2],latency:u32,
}
impl StereoNode{
 pub fn prepare(module:&std::rc::Rc<Module>,id:&str,rate:f64,block:u32,state:Option<&[u8]>)->Result<Self,String>{
  let mut instance=module.instantiate(id)?;
  if let Some(state)=state{instance.load_state(state)?;}
  instance.activate(rate,block)?;
  let latency=instance.latency_samples().unwrap_or(0);
  let input=std::array::from_fn(|_|vec![0.;block as usize]);
  let output=std::array::from_fn(|_|vec![0.;block as usize]);
  if !instance.start(){return Err("Plugin start failed".into());}
  Ok(Self{instance,input,output,latency})
 }
 pub fn latency(&self)->u32{self.latency}
 pub fn is_instrument(&self)->bool{self.instance.inputs==0}
 /// In-place graph adapter. On plugin error effects retain dry audio and
 /// instruments produce silence. Caller owns the scheduling of MIDI events.
 pub fn render(&mut self,frames:&mut [[f32;2]],midi:&[MidiEvent],params:&[AutomationEvent])->Result<i32,&'static str>{
  let n=frames.len();
  if n==0||n>self.input[0].len(){return Err("Invalid graph block size");}
  for (i,f) in frames.iter().enumerate(){self.input[0][i]=f[0];self.input[1][i]=f[1];}
  match self.instance.process_automation(&mut self.input,&mut self.output,n,midi,params){
   Ok(status)=>{for (i,f) in frames.iter_mut().enumerate(){*f=[self.output[0][i],self.output[1][i]];}Ok(status)}
   Err(e)=>{if self.is_instrument(){frames.fill([0.;2]);}Err(e)}
  }
 }
 pub fn service(&self)->u32{self.instance.service_main_thread()}
 pub fn snapshot(&mut self)->Result<Vec<u8>,&'static str>{
  self.instance.stop();
  let state=self.instance.save_state();
  if !self.instance.start(){return Err("Plugin restart failed");}
  state
 }
}

fn process_block(plugin:NonNull<Plugin>,running:bool,max_frames:u32,inputs:u32,input:&mut [Vec<f32>;2],output:&mut [Vec<f32>;2],frames:usize,midi:&[MidiEvent],params:&[AutomationEvent])->Result<i32,&'static str>{
  if !valid_automation(params,frames){return Err("Invalid automation events");}
  if !valid_midi(midi,frames){return Err("Invalid MIDI events");}
  if !running||frames==0||frames>max_frames as usize||input.iter().chain(output.iter()).any(|x|x.len()<frames){return Err("Invalid process buffers");}
  let mut ins=input.each_mut().map(|x|x.as_mut_ptr());let mut outs=output.each_mut().map(|x|{x[..frames].fill(0.);x.as_mut_ptr()});
  let ib=AudioBuffer{data32:ins.as_mut_ptr(),data64:std::ptr::null_mut(),channels:2,latency:0,constant_mask:0};
  let mut ob=AudioBuffer{data32:outs.as_mut_ptr(),data64:std::ptr::null_mut(),channels:2,latency:0,constant_mask:0};
  let mut list=MixedList{midi,params,mi:0,pi:0,next:0};
  let events=InputEvents{ctx:(&mut list as *mut MixedList<'_>).cast(),size:mixed_size,get:mixed_get};
  let out_events=OutputEvents{ctx:std::ptr::null_mut(),push:reject_event};
  let process=Process{steady_time:-1,frames:frames as u32,transport:std::ptr::null(),inputs:if inputs==0{std::ptr::null()}else{&ib},outputs:&mut ob,input_count:inputs,output_count:1,events:&events,out_events:&out_events};
  let status=unsafe{(plugin.as_ref().process)(plugin.as_ptr(),&process)};
  if !(1..=4).contains(&status){for x in output{x[..frames].fill(0.);}return Err("Plugin process failed");}
  for x in output{for v in &mut x[..frames]{if !v.is_finite(){*v=0.;}}}Ok(status)
}
/// Scoped audio-thread handle. The exclusive borrow keeps the main-thread
/// instance, host and module alive until the audio handle is returned.
pub struct AudioHandle{
 plugin:NonNull<Plugin>,running:bool,max_frames:u32,inputs:u32,latency:u32,
 input:[Vec<f32>;2],output:[Vec<f32>;2],
 pending_params:Vec<AutomationEvent>,
 lease:std::sync::Arc<std::sync::atomic::AtomicBool>,
}
// SAFETY: only audio-thread CLAP callbacks are exposed. The owner is exclusively
// borrowed for the handle lifetime; activation, destruction and host storage
// remain on the original thread. CLAP requires these callbacks to be movable
// to the symbolic audio thread, with no concurrent processing.
unsafe impl Send for AudioHandle{}
impl Instance{
 /// # Safety
 /// Caller must stop the handle on the audio thread and drop it before owner reuse; never forget it.
 pub fn audio_handle(&mut self)->Result<AudioHandle,&'static str>{
  if !self.active||self.running||self.lease.load(Ordering::Acquire){return Err("Activate and stop instance before transferring audio access");}
  let latency=self.latency_samples().unwrap_or(0);
  if self.lease.swap(true,Ordering::AcqRel){return Err("Audio lease outstanding");}
  Ok(AudioHandle{plugin:self.plugin,running:false,max_frames:self.max_frames,inputs:self.inputs,latency,
   input:std::array::from_fn(|_|vec![0.;self.max_frames as usize]),
   output:std::array::from_fn(|_|vec![0.;self.max_frames as usize]),
   pending_params:Vec::with_capacity(256),lease:self.lease.clone()})
 }
}
impl AudioHandle{
 pub fn is_instrument(&self)->bool{self.inputs==0}
 pub fn latency_samples(&self)->u32{self.latency}
 pub fn start(&mut self)->bool{
  if self.running{return true;}
  self.running=unsafe{(self.plugin.as_ref().start)(self.plugin.as_ptr())};self.running
 }
 pub fn stop(&mut self){if self.running{unsafe{(self.plugin.as_ref().stop)(self.plugin.as_ptr())};self.running=false;}}
 pub fn reset(&mut self){unsafe{(self.plugin.as_ref().reset)(self.plugin.as_ptr())};}
 /// Queue a parameter update for the next audio block. Repeated edits to the
 /// same parameter are coalesced; the fixed capacity prevents callback allocation.
 pub fn queue_parameter(&mut self,event:AutomationEvent)->bool{
  let event=event.at_block_start();
  if let Some(old)=self.pending_params.iter_mut().find(|v|v.parameter_id()==event.parameter_id()){
   *old=event;return true;
  }
  if self.pending_params.len()==self.pending_params.capacity(){return false;}
  self.pending_params.push(event);true
 }
 pub fn render(&mut self,frames:&mut [[f32;2]],midi:&[MidiEvent],params:&[AutomationEvent])->Result<i32,&'static str>{
  render_audio(self.plugin,self.running,self.max_frames,self.inputs,&mut self.input,&mut self.output,frames,midi,params)
 }
 pub fn render_queued(&mut self,frames:&mut [[f32;2]],midi:&[MidiEvent])->Result<i32,&'static str>{
  let result=render_audio(self.plugin,self.running,self.max_frames,self.inputs,&mut self.input,&mut self.output,frames,midi,&self.pending_params);
  self.pending_params.clear();result
 }
}
fn render_audio(plugin:NonNull<Plugin>,running:bool,max_frames:u32,inputs:u32,input:&mut [Vec<f32>;2],output:&mut [Vec<f32>;2],frames:&mut [[f32;2]],midi:&[MidiEvent],params:&[AutomationEvent])->Result<i32,&'static str>{
 let n=frames.len();if n==0||n>max_frames as usize{return Err("Invalid block size");}
 for (i,f) in frames.iter().enumerate(){input[0][i]=f[0];input[1][i]=f[1];}
 match process_block(plugin,running,max_frames,inputs,input,output,n,midi,params){
  Ok(status)=>{for (i,f) in frames.iter_mut().enumerate(){*f=[output[0][i],output[1][i]];}Ok(status)}
  Err(e)=>{if inputs==0{frames.fill([0.;2]);}Err(e)}
 }
}
impl Drop for AudioHandle{
 fn drop(&mut self){
  if self.running{
   // stop_processing is an audio-thread callback. Never call it from an
   // arbitrary destructor thread; keep the lease set so Instance::drop
   // fails closed and leaves the plugin/module/host alive rather than
   // destroying a still-running plugin.
   return;
  }
  self.lease.store(false,Ordering::Release);
 }
}
