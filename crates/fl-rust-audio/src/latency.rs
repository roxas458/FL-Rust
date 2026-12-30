//! Feed-forward mixer latency planning. Latencies are reported in samples.
pub const MAX_LATENCY:u32=65536;
/// Stable topological order for a 32-bus directed mixer graph.
pub fn topological_order(edges:[u32;32])->Option<[usize;32]>{
 let mut indegree=[0u8;32];
 for mask in edges{
  let mut bits=mask;
  while bits!=0{let j=bits.trailing_zeros() as usize;bits&=bits-1;indegree[j]=indegree[j].checked_add(1)?;}
 }
 let mut order=[0usize;32];let mut used=0u32;
 for slot in &mut order{
  let i=(0..32).find(|&i|indegree[i]==0&&used&(1u32<<i)==0)?;
  *slot=i;used|=1u32<<i;
  let mut bits=edges[i];
  while bits!=0{let j=bits.trailing_zeros() as usize;bits&=bits-1;indegree[j]-=1;}
 }
 Some(order)
}
#[derive(Debug,PartialEq,Eq)]
pub struct Plan {pub input:[u32;32],pub output:[u32;32],pub master:u32}
impl Plan {
 pub fn build(order:[usize;32],edges:[u32;32],direct:[bool;32],latency:[u32;32])->Option<Self>{
  Self::build_with_sources(order,edges,direct,latency,[0;32],0)
 }
 pub(crate) fn build_with_sources(order:[usize;32],edges:[u32;32],direct:[bool;32],latency:[u32;32],sources:[u32;32],master_latency:u32)->Option<Self>{
  if sources.iter().any(|&v|v>MAX_LATENCY)||master_latency>MAX_LATENCY{return None;}
  let mut seen=0u32;let mut p=Self{input:sources,output:[0;32],master:0};
  for i in order{
   if i>=32||seen&(1<<i)!=0||edges[i]&(seen|(1<<i))!=0{return None;}
   seen|=1<<i;
   p.output[i]=p.input[i].checked_add(latency[i])?;
   if p.output[i]>MAX_LATENCY{return None;}
   if direct[i]{p.master=p.master.max(p.output[i]);}
   let mut mask=edges[i];
   while mask!=0{let j=mask.trailing_zeros() as usize;mask&=mask-1;p.input[j]=p.input[j].max(p.output[i]);}
  }
  p.master=p.master.checked_add(master_latency)?;
  if p.master>MAX_LATENCY{return None;}
  Some(p)
 }
 pub fn send_delay(&self,from:usize,to:usize)->Option<u32>{self.input.get(to)?.checked_sub(*self.output.get(from)?)}
 pub fn direct_delay(&self,bus:usize)->Option<u32>{self.master.checked_sub(*self.output.get(bus)?)}
}
pub struct Delay {frames:Vec<[f32;2]>,cursor:usize}
impl Delay {
 pub fn new(samples:u32)->Option<Self>{if samples>MAX_LATENCY{return None;}Some(Self{frames:vec![[0.;2];samples as usize],cursor:0})}
 pub fn process(&mut self,frame:[f32;2])->[f32;2]{if self.frames.is_empty(){return frame;}let out=std::mem::replace(&mut self.frames[self.cursor],frame);self.cursor=(self.cursor+1)%self.frames.len();out}
 pub fn clear(&mut self){self.frames.fill([0.;2]);self.cursor=0;}
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn parallel_paths(){let mut edges=[0;32];edges[0]=1<<2;edges[1]=1<<2;let mut latency=[0;32];latency[0]=128;latency[2]=64;let p=Plan::build(std::array::from_fn(|i|i),edges,[true;32],latency).unwrap();assert_eq!(p.send_delay(1,2),Some(128));assert_eq!(p.master,192);assert_eq!(p.direct_delay(0),Some(64));}
 #[test]fn impulse(){let mut d=Delay::new(2).unwrap();assert_eq!(d.process([1.;2]),[0.;2]);assert_eq!(d.process([0.;2]),[0.;2]);assert_eq!(d.process([0.;2]),[1.;2]);}
}

pub struct Runtime {
 local: [Delay;32],
 sends: Vec<Delay>,
 send_index: [[usize;32];32],
 direct: [Delay;32],
 delay_frames: usize,
}
impl Runtime {
 pub fn new(order:[usize;32],edges:[u32;32],direct:[bool;32],latency:[u32;32])->Option<Self>{
  Self::new_with_sources(order,edges,direct,latency,[0;32],0)
 }
 pub(crate) fn new_with_sources(order:[usize;32],edges:[u32;32],direct:[bool;32],latency:[u32;32],sources:[u32;32],master_latency:u32)->Option<Self>{
  let p=Plan::build_with_sources(order,edges,direct,latency,sources,master_latency)?;
  let mut budget=0u64;
  let mut make=|n:u32|{budget+=n as u64;if budget>4_000_000{return None;}Delay::new(n)};
  let mut local=Vec::new();let mut outputs=Vec::new();let mut sends=Vec::new();
  let mut send_index=[[usize::MAX;32];32];
  for i in 0..32{
   local.push(make(p.input[i])?);
   outputs.push(make(if direct[i]{p.direct_delay(i)?}else{0})?);
   for j in 0..32{if edges[i]&(1<<j)!=0{
    send_index[i][j]=sends.len();
    sends.push(make(p.send_delay(i,j)?)?);
   }}
  }
  Some(Self{local:local.try_into().ok()?,direct:outputs.try_into().ok()?,sends,send_index,delay_frames:budget as usize})
 }
 pub(crate) fn local(&mut self,i:usize,f:[f32;2])->[f32;2]{self.local[i].process(f)}
 pub(crate) fn direct(&mut self,i:usize,f:[f32;2])->[f32;2]{self.direct[i].process(f)}
 pub(crate) fn send(&mut self,i:usize,j:usize,f:[f32;2])->[f32;2]{
  let Some(index)=self.send_index.get(i).and_then(|row|row.get(j)).copied()else{return f;};
  self.sends.get_mut(index).map_or(f,|d|d.process(f))
 }
 pub(crate) fn delay_frames(&self)->usize{self.delay_frames}
}
impl crate::Engine {
 /// Prepare off the audio thread; latency values describe processors already delaying their signal.
 pub fn prepare_pdc(&self,latency:[u32;32])->Option<Runtime>{Runtime::new(self.send_order,self.send_masks,self.direct,latency)}
 pub fn swap_pdc(&mut self,next:Option<Runtime>)->Option<Runtime>{std::mem::replace(&mut self.pdc,next)}
}

impl crate::Engine {
 pub fn native_latency_samples(&self)->[u32;32]{std::array::from_fn(|i|self.buses[i].fx.iter().filter(|f|f.enabled).map(|f|f.latency_samples()).sum())}
 pub fn prepare_native_pdc(&self)->Option<Runtime>{let latency=self.native_latency_samples();if latency.iter().all(|&n|n==0){None}else{self.prepare_pdc(latency)}}
}

#[cfg(test)]
#[test] fn rejects_feedback_and_excess_latency(){let order=std::array::from_fn(|i|i);let mut edges=[0;32];edges[1]=1;assert!(Plan::build(order,edges,[true;32],[0;32]).is_none());assert!(Plan::build(order,[0;32],[true;32],[MAX_LATENCY+1;32]).is_none());}

#[cfg(test)]
#[test] fn source_and_master_latency_are_compensated(){
 let mut edges=[0;32];edges[0]=1<<1;
 let mut source=[0;32];source[0]=64;source[1]=16;
 let p=Plan::build_with_sources(std::array::from_fn(|i|i),edges,[true;32],[0;32],source,32).unwrap();
 assert_eq!(p.input[0],64);assert_eq!(p.output[0],64);assert_eq!(p.input[1],64);assert_eq!(p.output[1],64);
 assert_eq!(p.master,96);assert_eq!(p.direct_delay(1),Some(32));
}
#[cfg(test)]
#[test] fn topological_order_rejects_cycles(){
 let mut edges=[0;32];edges[0]=1;assert!(topological_order(edges).is_none());
 edges=[0;32];edges[0]=1<<1;assert_eq!(topological_order(edges).unwrap()[..2],[0,1]);
}

#[cfg(test)]
#[test]
fn send_delay_index_routes_to_the_correct_ring(){
 let mut edges=[0;32];edges[0]=1<<1;edges[2]=1<<1;
 let mut latency=[0;32];latency[0]=4;latency[2]=8;
 let order=topological_order(edges).unwrap();
 let mut runtime=Runtime::new(order,edges,[true;32],latency).unwrap();
 for _ in 0..4{assert_eq!(runtime.send(0,1,[1.0,1.0]),[0.0,0.0]);}
 assert_eq!(runtime.send(0,1,[2.0,2.0]),[1.0,1.0]);
 assert_eq!(runtime.send(2,1,[3.0,3.0]),[3.0,3.0]);
}
