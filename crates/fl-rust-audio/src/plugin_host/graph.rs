//! Real-time CLAP graph adapters. All plugin instances are prepared before the CPAL callback.
pub trait InsertGraph {
    fn instrument_mask(&self)->u32{0}
    fn instrument_notes(&mut self,_:usize,_:usize,_:&[u8;128]){}
    fn instrument_block(&mut self,_:usize,frames:&mut [[f32;2]]){frames.fill([0.;2]);}
    fn process_insert(&mut self, bus:usize, frames:&mut [[f32;2]]);
    fn pdc_enabled(&self)->bool{false}
    fn pdc_local(&mut self,_:usize,frame:[f32;2])->[f32;2]{frame}
    fn pdc_instrument(&mut self,_:usize,_:usize,_:&mut [[f32;2]]){}
    fn pdc_send(&mut self,_:usize,_:usize,frame:[f32;2])->[f32;2]{frame}
    fn pdc_direct(&mut self,_:usize,frame:[f32;2])->[f32;2]{frame}
}
pub(crate) struct NoInserts;
impl InsertGraph for NoInserts {
    #[inline] fn process_insert(&mut self,_:usize,_:&mut [[f32;2]]){}
}
/// PDC buffers prepared outside CPAL and swapped into the live graph without allocation.
#[cfg_attr(not(windows),allow(dead_code))]
pub struct PluginPdc{
    runtime:Option<crate::latency::Runtime>,
    instrument_delay:[Option<crate::latency::Delay>;32],
}
impl PluginPdc{
    pub fn prepare(instrument_latency:[Option<u32>;32],insert_latency:[u32;33],order:[usize;32],edges:[u32;32],direct:[bool;32],routes:[usize;32])->Option<Self>{
        let mut sources=[0u32;32];
        for ch in 0..32{
            let bus=routes[ch];if bus>=32{return None;}
            if let Some(latency)=instrument_latency[ch]{sources[bus]=sources[bus].max(latency);}
        }
        let active=instrument_latency.iter().flatten().any(|&v|v!=0)||insert_latency.iter().any(|&v|v!=0);
        let mut runtime=None;
        let mut delays=std::array::from_fn(|_|None);
        if active{
            let p=crate::latency::Runtime::new_with_sources(order,edges,direct,std::array::from_fn(|i|insert_latency[i]),sources,insert_latency[32])?;
            let mut instrument_frames=0usize;
            for ch in 0..32{
                if let Some(latency)=instrument_latency[ch]{
                    let delay=sources[routes[ch]].checked_sub(latency)?;
                    instrument_frames=instrument_frames.checked_add(delay as usize)?;
                    delays[ch]=crate::latency::Delay::new(delay);
                }
            }
            if p.delay_frames().checked_add(instrument_frames)? > 4_000_000{return None;}
            runtime=Some(p);
        }
        Some(Self{runtime,instrument_delay:delays})
    }
}
#[cfg(windows)]
pub struct ClapInserts{
    slots:[[Option<super::clap::AudioHandle>;10];33],
    instruments:[Option<super::clap::AudioHandle>;32],
    bypass:[[bool;10];33],
    instrument_bypass:[bool;32],
    held:[[u8;128];32],
    events:[Vec<super::clap::MidiEvent>;32],
    overflow:[bool;32],
    insert_latency:[u32;33],
    pdc:Option<Box<PluginPdc>>,
    errors:u64,
}
#[cfg(windows)]
impl ClapInserts{
    pub fn new()->Self{Self{
        slots:std::array::from_fn(|_|std::array::from_fn(|_|None)),
        instruments:std::array::from_fn(|_|None),
        bypass:[[false;10];33],instrument_bypass:[false;32],
        held:[[0;128];32],events:std::array::from_fn(|_|Vec::new()),
        overflow:[false;32],insert_latency:[0;33],pdc:None,errors:0
    }}
    pub fn attach(&mut self,bus:usize,node:super::clap::AudioHandle)->bool{self.attach_slot(bus,0,node)}
    pub fn attach_slot(&mut self,bus:usize,slot:usize,node:super::clap::AudioHandle)->bool{
        if bus>=33||slot>=10||node.is_instrument()||self.slots[bus][slot].is_some(){return false;}
        let Some(latency)=self.insert_latency[bus].checked_add(node.latency_samples())else{return false;};
        if latency>crate::latency::MAX_LATENCY{return false;}
        self.insert_latency[bus]=latency;self.slots[bus][slot]=Some(node);true
    }
    pub fn attach_instrument(&mut self,ch:usize,node:super::clap::AudioHandle)->bool{
        if ch>=32||!node.is_instrument()||self.instruments[ch].is_some(){return false;}
        self.events[ch]=Vec::with_capacity(4096);
        self.instruments[ch]=Some(node);true
    }
    /// Configure a fresh graph before ownership moves to CPAL; no plugin callbacks.
    pub fn set_initial_bypass(&mut self,destination:super::project::Destination,bypass:bool)->bool{
        match destination{
            super::project::Destination::Instrument(ch)=>{
                let ch=ch as usize;if ch>=32||self.instruments[ch].is_none(){return false;}
                self.instrument_bypass[ch]=bypass;true
            }
            super::project::Destination::Insert{bus,slot}=>{
                let (bus,slot)=(bus as usize,slot as usize);
                if bus>=33||slot>=10||self.slots[bus][slot].is_none(){return false;}
                self.bypass[bus][slot]=bypass;true
            }
        }
    }
    /// Called only by the CPAL callback: reset is an audio-thread CLAP operation.
    pub fn set_bypass(&mut self,destination:super::project::Destination,bypass:bool)->bool{
        match destination{
            super::project::Destination::Instrument(ch)=>{
                let ch=ch as usize;if ch>=32||self.instruments[ch].is_none(){return false;}
                if self.instrument_bypass[ch]!=bypass{
                    if let Some(node)=self.instruments[ch].as_mut(){node.reset();}
                    self.held[ch]=[0;128];self.events[ch].clear();self.overflow[ch]=false;
                    self.instrument_bypass[ch]=bypass;
                }true
            }
            super::project::Destination::Insert{bus,slot}=>{
                let (bus,slot)=(bus as usize,slot as usize);
                if bus>=33||slot>=10||self.slots[bus][slot].is_none(){return false;}
                if self.bypass[bus][slot]!=bypass{
                    if let Some(node)=self.slots[bus][slot].as_mut(){node.reset();}
                    self.bypass[bus][slot]=bypass;
                }true
            }
        }
    }
    pub fn queue_parameter(&mut self,destination:super::project::Destination,event:super::clap::AutomationEvent)->bool{
        match destination{
            super::project::Destination::Instrument(ch)=>self.instruments.get_mut(ch as usize).and_then(Option::as_mut).is_some_and(|n|n.queue_parameter(event)),
            super::project::Destination::Insert{bus,slot}=>self.slots.get_mut(bus as usize).and_then(|row|row.get_mut(slot as usize)).and_then(Option::as_mut).is_some_and(|n|n.queue_parameter(event)),
        }
    }
    /// Prepare all compensation buffers before the graph is transferred to CPAL.
    pub fn prepare_pdc(&mut self,order:[usize;32],edges:[u32;32],direct:[bool;32],routes:[usize;32])->bool{
        let instrument_latency=std::array::from_fn(|ch|{
            (!self.instrument_bypass[ch]).then(||self.instruments[ch].as_ref().map(|node|node.latency_samples())).flatten()
        });
        let mut insert_latency=[0u32;33];
        for bus in 0..33{
            for slot in 0..10{
                if !self.bypass[bus][slot]{
                    if let Some(node)=self.slots[bus][slot].as_ref(){
                        let Some(total)=insert_latency[bus].checked_add(node.latency_samples())else{return false;};
                        if total>crate::latency::MAX_LATENCY{return false;}
                        insert_latency[bus]=total;
                    }
                }
            }
        }
        let Some(plan)=PluginPdc::prepare(instrument_latency,insert_latency,order,edges,direct,routes)else{return false;};
        self.replace_pdc(Box::new(plan));true
    }
    /// Swap prebuilt buffers without freeing the previous plan on the audio thread.
    pub fn replace_pdc(&mut self,plan:Box<PluginPdc>)->Option<Box<PluginPdc>>{self.pdc.replace(plan)}
    pub fn start_all(&mut self){
        for node in self.slots.iter_mut().flatten().chain(self.instruments.iter_mut()).flatten(){if !node.start(){self.errors=self.errors.saturating_add(1);}}
    }
    pub fn stop_all(&mut self){
        for node in self.slots.iter_mut().flatten().chain(self.instruments.iter_mut()).flatten(){node.stop();}
        self.held.fill([0;128]);for events in &mut self.events{events.clear();}self.overflow.fill(false);
    }
    pub fn errors(&self)->u64{self.errors}
}
#[cfg(windows)]
impl InsertGraph for ClapInserts{
    fn instrument_mask(&self)->u32{
        self.instruments.iter().enumerate().fold(0,|mask,(i,n)|if n.is_some()&&!self.instrument_bypass[i]{mask|(1<<i)}else{mask})
    }
    fn instrument_notes(&mut self,ch:usize,offset:usize,notes:&[u8;128]){
        use super::clap::MidiEvent;
        if self.overflow[ch]{return;}
        let queue=&mut self.events[ch];
        for key in 0..128{
            let old=self.held[ch][key];let new=notes[key];
            if old!=new{
                let needed=usize::from(old!=0)+usize::from(new!=0);
                if queue.len()+needed>queue.capacity(){self.overflow[ch]=true;return;}
                if old!=0{queue.push(MidiEvent::new(offset as u32,0,[0x80,key as u8,0]).unwrap());}
                if new!=0{queue.push(MidiEvent::new(offset as u32,0,[0x90,key as u8,new]).unwrap());}
                self.held[ch][key]=new;
            }
        }
    }
    fn instrument_block(&mut self,ch:usize,frames:&mut [[f32;2]]){
        let Some(node)=self.instruments[ch].as_mut()else{frames.fill([0.;2]);return;};
        if self.overflow[ch]||node.render_queued(frames,&self.events[ch]).is_err(){
            node.reset();self.held[ch]=[0;128];frames.fill([0.;2]);self.errors=self.errors.saturating_add(1);
        }
        self.events[ch].clear();self.overflow[ch]=false;
    }
    fn process_insert(&mut self,bus:usize,frames:&mut [[f32;2]]){
        if bus>=33{return;}
        for slot in 0..10{
            if self.bypass[bus][slot]{continue;}
            if let Some(node)=self.slots[bus][slot].as_mut(){
                if node.render_queued(frames,&[]).is_err(){self.errors=self.errors.saturating_add(1);}
            }
        }
    }
    fn pdc_enabled(&self)->bool{self.pdc.as_ref().is_some_and(|p|p.runtime.is_some())}
    fn pdc_local(&mut self,bus:usize,frame:[f32;2])->[f32;2]{
        self.pdc.as_mut().and_then(|p|p.runtime.as_mut()).map_or(frame,|p|p.local(bus,frame))
    }
    fn pdc_instrument(&mut self,ch:usize,_bus:usize,frames:&mut [[f32;2]]){
        if let Some(delay)=self.pdc.as_mut().and_then(|p|p.instrument_delay.get_mut(ch)).and_then(Option::as_mut){
            for frame in frames{*frame=delay.process(*frame);}
        }
    }
    fn pdc_send(&mut self,from:usize,to:usize,frame:[f32;2])->[f32;2]{
        self.pdc.as_mut().and_then(|p|p.runtime.as_mut()).map_or(frame,|p|p.send(from,to,frame))
    }
    fn pdc_direct(&mut self,bus:usize,frame:[f32;2])->[f32;2]{
        self.pdc.as_mut().and_then(|p|p.runtime.as_mut()).map_or(frame,|p|p.direct(bus,frame))
    }
}

#[cfg(test)]
mod pdc_tests{
 use super::*;
 #[test]
 fn only_allocates_instrument_delays_for_assigned_channels(){
  let mut instruments=[None;32];instruments[0]=Some(64);instruments[1]=Some(16);
  let routes=[0;32];
  let p=PluginPdc::prepare(instruments,[0;33],std::array::from_fn(|i|i),[0;32],[true;32],routes).unwrap();
  assert!(p.instrument_delay[0].is_some());
  assert!(p.instrument_delay[1].is_some());
  assert!(p.instrument_delay[2].is_none());
 }
}
