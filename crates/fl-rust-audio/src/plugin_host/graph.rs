//! Borrowed block processing hooks; ownership stays with the caller.
pub trait InsertGraph {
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
    errors:u64,
}
#[cfg(windows)]
impl<'a,'b> ClapInserts<'a,'b>{
    pub fn new()->Self{Self{slots:std::array::from_fn(|_|None),errors:0}}
    pub fn attach(&mut self,bus:usize,node:&'a mut super::clap::AudioHandle<'b>)->bool{
        if bus>=33||node.is_instrument(){return false;}
        self.slots[bus]=Some(node);true
    }
    pub fn errors(&self)->u64{self.errors}
}
#[cfg(windows)]
impl InsertGraph for ClapInserts<'_,'_>{
    fn process_insert(&mut self,bus:usize,frames:&mut [[f32;2]]){
        if let Some(node)=self.slots.get_mut(bus).and_then(Option::as_deref_mut){
            if node.render(frames,&[],&[]).is_err(){self.errors=self.errors.saturating_add(1);}
        }
    }
}
