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
unsafe extern "C" fn empty_size(_: *const InputEvents)->u32{0}
unsafe extern "C" fn empty_get(_: *const InputEvents,_:u32)->*const c_void{std::ptr::null()}
unsafe extern "C" fn reject_event(_: *const OutputEvents,_:*const c_void)->bool{false}
/// Single-threaded prototype. The module outlives every instance.
/// Do not transfer to the audio callback until CLAP thread ownership is implemented.
pub struct Instance<'a>{
 plugin:NonNull<Plugin>,_module:&'a Module,_host:Box<Host>,requests:Box<AtomicU32>,
 active:bool,running:bool,max_frames:u32,inputs:u32,
}
impl Module{
 pub fn instantiate(&self,id:&str)->Result<Instance<'_>,String>{
  let id=CString::new(id).map_err(|_|"Invalid plugin ID")?;
  let mut requests=Box::new(AtomicU32::new(0));
  let host=Box::new(Host{version:Version{major:1,minor:2,revision:0},data:(&mut *requests as *mut AtomicU32).cast(),name:c"FL Rust Studio".as_ptr(),vendor:c"FL Rust Studio".as_ptr(),url:c"https://github.com/roxas458/FL-Rust".as_ptr(),version_text:c"0.8.0-dev".as_ptr(),extension:no_extension,restart,process:wake,callback});
  let create=unsafe{self.factory.as_ref()}.create.ok_or("Missing create_plugin")?;
  let plugin=NonNull::new(unsafe{create(self.factory.as_ptr(),&*host,id.as_ptr())}.cast_mut()).ok_or("Plugin creation failed")?;
  let instance=Instance{plugin,_module:self,_host:host,requests,active:false,running:false,max_frames:0,inputs:0};
  if !unsafe{(plugin.as_ref().init)(plugin.as_ptr())}{return Err("Plugin init failed".into());}
  Ok(instance)
 }
}
impl Instance<'_>{
 pub fn service_main_thread(&self)->u32{
  let flags=self.requests.swap(0,Ordering::Relaxed);
  if flags&4!=0{unsafe{(self.plugin.as_ref().main_thread)(self.plugin.as_ptr())};}
  flags
 }
 pub fn activate(&mut self,rate:f64,max_frames:u32)->Result<(),String>{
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
  if !self.active||self.running{return false;}
  self.running=unsafe{(self.plugin.as_ref().start)(self.plugin.as_ptr())};self.running
 }
 pub fn stop(&mut self){if self.running{unsafe{(self.plugin.as_ref().stop)(self.plugin.as_ptr())};self.running=false;}}
 pub fn deactivate(&mut self){self.stop();if self.active{unsafe{(self.plugin.as_ref().deactivate)(self.plugin.as_ptr())};self.active=false;}}
 pub fn process_stereo(&mut self,input:&mut [Vec<f32>;2],output:&mut [Vec<f32>;2],frames:usize)->Result<i32,&'static str>{
  if !self.running||frames==0||frames>self.max_frames as usize||input.iter().chain(output.iter()).any(|x|x.len()<frames){return Err("Invalid process buffers");}
  let mut ins=input.each_mut().map(|x|x.as_mut_ptr());let mut outs=output.each_mut().map(|x|{x[..frames].fill(0.);x.as_mut_ptr()});
  let ib=AudioBuffer{data32:ins.as_mut_ptr(),data64:std::ptr::null_mut(),channels:2,latency:0,constant_mask:0};
  let mut ob=AudioBuffer{data32:outs.as_mut_ptr(),data64:std::ptr::null_mut(),channels:2,latency:0,constant_mask:0};
  let events=InputEvents{ctx:std::ptr::null_mut(),size:empty_size,get:empty_get};
  let out_events=OutputEvents{ctx:std::ptr::null_mut(),push:reject_event};
  let process=Process{steady_time:-1,frames:frames as u32,transport:std::ptr::null(),inputs:if self.inputs==0{std::ptr::null()}else{&ib},outputs:&mut ob,input_count:self.inputs,output_count:1,events:&events,out_events:&out_events};
  let status=unsafe{(self.plugin.as_ref().process)(self.plugin.as_ptr(),&process)};
  if !(1..=4).contains(&status){for x in output{x[..frames].fill(0.);}return Err("Plugin process failed");}
  for x in output{for v in &mut x[..frames]{if !v.is_finite(){*v=0.;}}}Ok(status)
 }
}
impl Drop for Instance<'_>{fn drop(&mut self){self.deactivate();unsafe{(self.plugin.as_ref().destroy)(self.plugin.as_ptr())};}}
