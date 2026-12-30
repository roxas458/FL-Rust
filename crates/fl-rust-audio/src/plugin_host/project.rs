//! Serializable plugin assignments. Loading is explicit and never executes binaries.
use serde::{Serialize,Deserialize};
use std::path::PathBuf;
#[derive(Clone,Copy,Debug,PartialEq,Eq,Hash,Serialize,Deserialize)]
pub enum Destination{Instrument(u8),Insert{bus:u8,slot:u8}}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Assignment{
 pub destination:Destination,
 pub path:PathBuf,
 pub plugin_id:String,
 #[serde(default)] pub bypass:bool,
 #[serde(default)] pub state:Vec<u8>,
 /// Last known values for exposed CLAP parameters, restored before activation.
 #[serde(default)] pub parameter_values:Vec<(u32,f64)>,
}
pub fn validate(assignments:&[Assignment])->Result<(),&'static str>{
 if assignments.len()>362{return Err("Too many plugin assignments");}
 let mut seen=std::collections::HashSet::new();
 let mut bytes=0usize;
 for a in assignments{
  match a.destination{
   Destination::Instrument(ch) if ch<32=>{},
   Destination::Insert{bus,slot} if bus<33&&slot<10=>{},
   _=>return Err("Invalid plugin destination"),
  }
  if !seen.insert(a.destination){return Err("Duplicate plugin destination");}
  if super::classify(&a.path)!=Some(super::Format::Clap)||a.plugin_id.is_empty()||a.plugin_id.len()>4096||a.plugin_id.contains('\0'){return Err("Invalid CLAP reference");}
  if a.state.len()>16*1024*1024{return Err("Plugin state too large");}
  if a.parameter_values.len()>512{return Err("Too many stored plugin parameters");}
  let mut parameter_ids=std::collections::HashSet::new();
  if a.parameter_values.iter().any(|(id,value)|!value.is_finite()||!parameter_ids.insert(*id)){return Err("Invalid stored plugin parameter values");}
  bytes=bytes.checked_add(a.state.len()).ok_or("State size overflow")?;
  if bytes>64*1024*1024{return Err("Total plugin state too large");}
 }
 Ok(())
}
#[cfg(test)]
mod tests{
 use super::*;
 fn entry()->Assignment{Assignment{destination:Destination::Instrument(0),path:"test.clap".into(),plugin_id:"test".into(),bypass:false,state:vec![1,2],parameter_values:vec![(7,0.5)]}}
 #[test]fn validates_assignments(){
  assert!(validate(&[entry()]).is_ok());
  assert!(validate(&[entry(),entry()]).is_err());
  let mut a=entry();a.destination=Destination::Insert{bus:33,slot:0};assert!(validate(&[a]).is_err());
  let mut a=entry();a.parameter_values=vec![(1,f64::NAN)];assert!(validate(&[a]).is_err());
  let mut a=entry();a.parameter_values=vec![(1,0.2),(1,0.4)];assert!(validate(&[a]).is_err());
 }
}
