//! Borrowed block processing hooks; ownership stays with the caller.
pub trait InsertGraph {
    fn instrument_mask(&self)->u32{0}
    fn instrument_notes(&mut self,_:usize,_:usize,_:&[u8;128]){}
    fn instrument_block(&mut self,_:usize,frames:&mut [[f32;2]]){frames.fill([0.;2]);}

    /// Process one stereo mixer bus before native EQ, effects and fader.
    fn process_insert(&mut self, bus:usize, frames:&mut [[f32;2]]);
}
pub(crate) struct NoInserts;
impl InsertGraph for NoInserts {
    #[inline] fn process_insert(&mut self,_:usize,_:&mut [[f32;2]]){}
}
#[cfg(windows)]
pub struct ClapInserts{
    slots:[[Option<super::clap::AudioHandle>;10];33],
    instruments:[Option<super::clap::AudioHandle>;32],
    held:[[u8;128];32],
    events:[Vec<super::clap::MidiEvent>;32],
    overflow:[bool;32],
    errors:u64,
}
#[cfg(windows)]
impl ClapInserts{
    pub fn new()->Self{Self{slots:std::array::from_fn(|_|std::array::from_fn(|_|None)),instruments:std::array::from_fn(|_|None),held:[[0;128];32],events:std::array::from_fn(|_|Vec::new()),overflow:[false;32],errors:0}}
    pub fn attach(&mut self,bus:usize,node:super::clap::AudioHandle)->bool{
        self.attach_slot(bus,0,node)
    }
    pub fn attach_slot(&mut self,bus:usize,slot:usize,node:super::clap::AudioHandle)->bool{
        if bus>=33||slot>=10||node.is_instrument()||self.slots[bus][slot].is_some(){return false;}
        self.slots[bus][slot]=Some(node);true
    }
    pub fn attach_instrument(&mut self,ch:usize,node:super::clap::AudioHandle)->bool{
        if ch>=32||!node.is_instrument()||self.instruments[ch].is_some(){return false;}
        self.events[ch]=Vec::with_capacity(4096);self.instruments[ch]=Some(node);true
    }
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
        self.instruments.iter().enumerate().fold(0,|mask,(i,n)|if n.is_some(){mask|(1<<i)}else{mask})
    }
    fn instrument_notes(&mut self,ch:usize,offset:usize,notes:&[u8;128]){
        use super::clap::MidiEvent;
        if self.overflow[ch]{return;}
        let queue=&mut self.events[ch];
        for key in 0..128{
            let old=self.held[ch][key];let new=notes[key];
            if old!=new{
                let needed=usize::from(old!=0)+usize::from(new!=0);
                if queue.len()+needed>4096{self.overflow[ch]=true;return;}
                if old!=0{queue.push(MidiEvent::new(offset as u32,0,[0x80,key as u8,0]).unwrap());}
                if new!=0{queue.push(MidiEvent::new(offset as u32,0,[0x90,key as u8,new]).unwrap());}
                self.held[ch][key]=new;
            }
        }
    }
    fn instrument_block(&mut self,ch:usize,frames:&mut [[f32;2]]){
        let Some(node)=self.instruments[ch].as_mut()else{frames.fill([0.;2]);return;};
        if self.overflow[ch]||node.render(frames,&self.events[ch],&[]).is_err(){
            node.reset();self.held[ch]=[0;128];frames.fill([0.;2]);self.errors=self.errors.saturating_add(1);
        }
        self.events[ch].clear();self.overflow[ch]=false;
    }
    fn process_insert(&mut self,bus:usize,frames:&mut [[f32;2]]){
        for node in self.slots[bus].iter_mut().flatten(){
            if node.render(frames,&[],&[]).is_err(){self.errors=self.errors.saturating_add(1);}
        }
    }
}
