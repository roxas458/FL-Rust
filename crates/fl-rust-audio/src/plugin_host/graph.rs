//! Borrowed block processing hooks; ownership stays with the caller.
pub trait InsertGraph {
    fn instrument_mask(&self)->u32{0}
    fn instrument_frame(&mut self,_:usize,_:&[u8;128])->[f32;2]{[0.;2]}

    /// Process one stereo mixer bus before native EQ, effects and fader.
    fn process_insert(&mut self, bus:usize, frames:&mut [[f32;2]]);
}
pub(crate) struct NoInserts;
impl InsertGraph for NoInserts {
    #[inline] fn process_insert(&mut self,_:usize,_:&mut [[f32;2]]){}
}
#[cfg(windows)]
pub struct ClapInserts<'a,'b>{
    slots:[Option<&'a mut super::clap::AudioHandle<'b>>;33],
    instruments:[Option<&'a mut super::clap::AudioHandle<'b>>;32],
    held:[[u8;128];32],
    errors:u64,
}
#[cfg(windows)]
impl<'a,'b> ClapInserts<'a,'b>{
    pub fn new()->Self{Self{slots:std::array::from_fn(|_|None),instruments:std::array::from_fn(|_|None),held:[[0;128];32],errors:0}}
    pub fn attach(&mut self,bus:usize,node:&'a mut super::clap::AudioHandle<'b>)->bool{
        if bus>=33||node.is_instrument(){return false;}
        self.slots[bus]=Some(node);true
    }
    pub fn attach_instrument(&mut self,ch:usize,node:&'a mut super::clap::AudioHandle<'b>)->bool{
        if ch>=32||!node.is_instrument()||self.instruments[ch].is_some(){return false;}
        self.instruments[ch]=Some(node);true
    }
    pub fn errors(&self)->u64{self.errors}
}
#[cfg(windows)]
impl InsertGraph for ClapInserts<'_,'_>{
    fn instrument_mask(&self)->u32{
        self.instruments.iter().enumerate().fold(0,|mask,(i,n)|if n.is_some(){mask|(1<<i)}else{mask})
    }
    fn instrument_frame(&mut self,ch:usize,notes:&[u8;128])->[f32;2]{
        use super::clap::MidiEvent;
        let Some(node)=self.instruments[ch].as_deref_mut()else{return [0.;2];};
        let mut events=[MidiEvent::new(0,0,[0x80,0,0]).unwrap();256];
        let mut n=0;
        for key in 0..128{
            let old=self.held[ch][key];let new=notes[key];
            if old!=new{
                if old!=0{events[n]=MidiEvent::new(0,0,[0x80,key as u8,0]).unwrap();n+=1;}
                if new!=0{events[n]=MidiEvent::new(0,0,[0x90,key as u8,new]).unwrap();n+=1;}
            }
        }
        let mut frame=[[0.;2]];
        if node.render(&mut frame,&events[..n],&[]).is_ok(){self.held[ch]=*notes;}else{self.errors=self.errors.saturating_add(1);}
        frame[0]
    }
    fn process_insert(&mut self,bus:usize,frames:&mut [[f32;2]]){
        if let Some(node)=self.slots.get_mut(bus).and_then(Option::as_deref_mut){
            if node.render(frames,&[],&[]).is_err(){self.errors=self.errors.saturating_add(1);}
        }
    }
}
