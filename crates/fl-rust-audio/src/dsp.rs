use super::*;
use rayon::prelude::*;
const BLOCK: usize = 128;
type Frame = [f32; 2];
#[derive(Clone, Copy)]
pub(super) struct Config {
    rate: f32,
    smoothing: bool,
    smooth_coeff: f32,
    eq_coeff: Frame,
}
pub(super) struct Bus {
    pub fx: [effects::Fx; 10],
    pub processors: [effects::Processor; 10],
    pub peaks: Frame,
    pub smooth_gain: f32,
    pub smooth_pan: f32,
    pub smooth_eq: [f32; 3],
    filters: [Frame; 2],
    post: [Frame; BLOCK],
    pre: [Frame; BLOCK],
}
impl Bus {
    pub fn new(rate: u32) -> Self {
        Self {
            fx: [effects::Fx::default(); 10],
            processors: std::array::from_fn(|_| effects::Processor::with_buffer(rate, false)),
            peaks: [0.; 2],
            smooth_gain: 1.,
            smooth_pan: 0.,
            smooth_eq: [1.; 3],
            filters: [[0.; 2]; 2],
            post: [[0.; 2]; BLOCK],
            pre: [[0.; 2]; BLOCK],
        }
    }
    pub fn process(
        &mut self,
        mut frame: Frame,
        mut s: MixerStrip,
        eq: [f32; 3],
        cfg: Config,
        automation: (&[automation::Lane],usize,Option<f64>),
    ) -> (Frame, Frame) {
        if cfg.smoothing {
            self.smooth_gain += (s.gain - self.smooth_gain) * cfg.smooth_coeff;
            self.smooth_pan += (s.pan - self.smooth_pan) * cfg.smooth_coeff;
            s.gain = self.smooth_gain;
            s.pan = self.smooth_pan;
        }
        if frame == [0.0; 2]
            && !s.eq_enabled
            && self.fx.iter().all(|f| f.kind == effects::Kind::Empty)
        {
            return ([0.0; 2], [0.0; 2]);
        }
        if s.eq_enabled {
            let [a, b] = cfg.eq_coeff;
            let mut g = eq;
            if cfg.smoothing {
                for k in 0..3 {
                    self.smooth_eq[k] += (g[k] - self.smooth_eq[k]) * cfg.smooth_coeff;
                    g[k] = self.smooth_eq[k];
                }
            }
            for k in 0..2 {
                let low = &mut self.filters[0][k];
                *low += a * (frame[k] - *low);
                let l = *low;
                let upper = &mut self.filters[1][k];
                *upper += b * (frame[k] - *upper);
                frame[k] = l * g[0] + (*upper - l) * g[1] + (frame[k] - *upper) * g[2];
            }
        }
        for slot in 0..10 {
            if self.fx[slot].kind == effects::Kind::Empty {
                continue;
            }
            let fx=automation::fx_at(self.fx[slot],automation.1,slot,automation.0,automation.2);
            frame = self.processors[slot].process(frame, fx, cfg.rate);
        }
        let pre = if s.mute { [0.0; 2] } else { frame };
        frame[0] *= s.gain * (1.0 - s.pan.max(0.0));
        frame[1] *= s.gain * (1.0 + s.pan.min(0.0));
        if s.mute {
            frame = [0.0; 2];
        }
        for k in 0..2 {
            self.peaks[k] = self.peaks[k].max(frame[k].abs());
        }
        (pre, frame)
    }
}
impl Engine {
    pub(super) fn config(&self) -> Config {
        Config {
            rate: self.sample_rate as f32,
            smoothing: self.smoothing,
            smooth_coeff: self.smooth_coeff,
            eq_coeff: self.eq_coeff,
        }
    }
    /// Configure before transferring the engine to the device callback.
    pub fn set_workers(&mut self, count: usize) -> Result<(), rayon::ThreadPoolBuildError> {
        self.pool = if count < 2 {
            None
        } else {
            Some(
                rayon::ThreadPoolBuilder::new()
                    .num_threads(count.min(16))
                    .thread_name(|i| format!("insert-{i}"))
                    .build()?,
            )
        };
        Ok(())
    }
    pub(super) fn mix_blocks(&mut self, out: &mut [Frame]) {
        self.render_with_inserts(out,&mut plugin_host::graph::NoInserts);
    }
    /// Block renderer with externally owned insert nodes. Does not apply scalar PDC.
    pub fn render_with_inserts(&mut self, mut out: &mut [Frame], inserts:&mut impl plugin_host::graph::InsertGraph) {
        let previous=self.external_instruments;
        self.external_instruments=inserts.instrument_mask();
        while !out.is_empty() {
            let mut n = 0;
            let mut beats=[None;BLOCK];
            let mut gains=[[0.;2];32];
            let solo=(0..32).any(|i|self.active[i]&&self.solo[i]);
            for _ in 0..out.len().min(BLOCK) {
                let Some(input) = self.generate_buses() else {
                    break;
                };
                let mut mask=self.external_instruments;
                while mask!=0{
                    let ch=mask.trailing_zeros() as usize;mask&=mask-1;
                    let mut held=[0u8;128];
                    for note in self.poly.iter().flatten(){
                        if note.ch==ch&&note.remaining>0.&&self.active[ch]{
                            held[note.key as usize]=((note.velocity*127.).round() as u8).max(1);
                        }
                    }
                    inserts.instrument_notes(ch,n,&held);
                    if self.active[ch]&&!self.muted[ch]&&(!solo||self.solo[ch]){
                        let voice=&self.voices[ch];
                        gains[ch]=[voice.gain*(1.-voice.pan.max(0.)),voice.gain*(1.+voice.pan.min(0.))];
                    }

                }
                if self.external_instruments!=0{for note in self.poly.iter_mut().flatten(){if self.external_instruments&(1<<note.ch)!=0{note.remaining-=1./self.sample_rate;}}}
                for (i,(bus, frame)) in self.buses.iter_mut().zip(input).enumerate() {
                    bus.post[n] = if inserts.pdc_enabled(){inserts.pdc_local(i,frame)}else{frame};
                }
                beats[n]=if self.song&&self.playing{Some(self.automation_beat)}else{None};
                n += 1;
            }
            if n > 0 {
                let mut mask=self.external_instruments;
                let mut scratch=[[0.;2];BLOCK];
                while mask!=0{
                    let ch=mask.trailing_zeros() as usize;mask&=mask-1;
                    scratch[..n].fill([0.;2]);
                    inserts.instrument_block(ch,&mut scratch[..n]);
                    let bus=self.routing[ch];
                    if inserts.pdc_enabled(){inserts.pdc_instrument(ch,bus,&mut scratch[..n]);}
                    for (dst,src) in self.buses[bus].post[..n].iter_mut().zip(&scratch[..n]){
                        dst[0]+=src[0]*gains[ch][0];dst[1]+=src[1]*gains[ch][1];
                    }
                }
                self.process_block(&mut out[..n],&beats[..n],inserts);
                out = &mut out[n..];
            }
            if n == 0 {
                out[0] = [0.; 2];
                out = &mut out[1..];
            }
        }
        self.external_instruments=previous;
    }

    /// Continue rendering active voices and effect tails without scheduling new
    /// sequencer events. This follows the exact same block/PDC/plugin path as playback.
    pub fn render_tail_block(&mut self, output: &mut [Frame]) {
        self.render_tail_with_inserts(output, &mut plugin_host::graph::NoInserts);
    }

    pub fn render_tail_with_inserts(
        &mut self,
        output: &mut [Frame],
        inserts: &mut impl plugin_host::graph::InsertGraph,
    ) {
        self.playing = false;
        self.render_with_inserts(output, inserts);
    }

    fn process_block(&mut self, out: &mut [Frame], beats:&[Option<f64>], inserts:&mut impl plugin_host::graph::InsertGraph) {
        let n = out.len();
        let cfg = self.config();
        let solo = self.mixer[..32].iter().any(|s| s.solo);
        let mut audible = 0u32;
        for i in 0..32 {
            if !solo || self.mixer[i].solo || self.solo_safe[i] {
                audible |= 1 << i;
            } else {
                self.buses[i].post[..n].fill([0.; 2]);
            }
        }
        for i in self.send_order {
            if audible & (1 << i) != 0 && !self.mixer[i].mute {
                audible |= self.send_masks[i];
            }
        }
        for level in 0..self.dsp_level_count {
            let mask = self.dsp_levels[level];
            // Gather in the same fixed topological order as the scalar renderer.
            if level != 0 {
                for i in self.send_order {
                    if audible & (1 << i) == 0 {
                        continue;
                    }
                    let mut destinations = self.send_masks[i] & mask;
                    while destinations != 0 {
                        let j = destinations.trailing_zeros() as usize;
                        destinations &= destinations - 1;
                        let [src, dst] = self.buses.get_disjoint_mut([i, j]).expect("acyclic send");
                        let frames = if self.pre_masks[i] & (1 << j) != 0 {
                            &src.pre
                        } else {
                            &src.post
                        };
                        let gain = self.sends[i][j];
                        let sm = &mut self.smooth_sends[i][j];
                        if inserts.pdc_enabled(){
                            for (a,b) in dst.post[..n].iter_mut().zip(frames[..n].iter().copied()){
                                if cfg.smoothing{*sm+=(gain-*sm)*cfg.smooth_coeff;}else{*sm=gain;}
                                let delayed=inserts.pdc_send(i,j,b);
                                a[0]+=delayed[0]* *sm;a[1]+=delayed[1]* *sm;
                            }
                        }else if cfg.smoothing && *sm != gain {
                            for (a, b) in dst.post[..n].iter_mut().zip(frames) {
                                *sm += (gain - *sm) * cfg.smooth_coeff;
                                a[0] += b[0] * *sm;
                                a[1] += b[1] * *sm;
                            }
                        } else {
                            self.kernel.mix(
                                dst.post[..n].as_flattened_mut(),
                                frames[..n].as_flattened(),
                                gain,
                            );
                        }
                    }
                }
            }
            for i in 0..32 {if mask & (1<<i)!=0 {inserts.process_insert(i,&mut self.buses[i].post[..n]);}}
            let mixer = &self.mixer;
            let eq = &self.eq_gain;
            let lanes=&self.automation;
            let run = |(i, b): (usize, &mut Bus)| {
                if mask & (1 << i) == 0 {
                    return;
                }
                for k in 0..n {
                    let (pre, post) = b.process(b.post[k], Engine::strip_at(mixer[i],i,lanes,beats[k]), eq[i], cfg,(lanes,i,beats[k]));
                    b.post[k] = post;
                    b.pre[k] = pre;
                }
            };
            let buses = &mut self.buses[..32];
            if let Some(pool) = self
                .pool
                .as_ref()
                .filter(|_| mask.count_ones() > 1 && n >= 32)
            {
                pool.install(|| buses.par_iter_mut().enumerate().for_each(run));
            } else {
                buses.iter_mut().enumerate().for_each(run);
            }
        }
        out.fill([0.; 2]);
        for i in self.send_order {
            if audible & (1 << i) != 0 && self.direct[i] {
                if inserts.pdc_enabled(){
                    for (dst,src) in out.iter_mut().zip(self.buses[i].post[..n].iter().copied()){
                        let delayed=inserts.pdc_direct(i,src);dst[0]+=delayed[0];dst[1]+=delayed[1];
                    }
                }else{
                    self.kernel.mix(
                        out.as_flattened_mut(),
                        self.buses[i].post[..n].as_flattened(),
                        1.,
                    );
                }
            }
        }
        inserts.process_insert(32,out);
        for (k,f) in out.iter_mut().enumerate() {
            let strip=Engine::strip_at(self.mixer[32],32,&self.automation,beats[k]);
            *f=self.buses[32].process(*f,strip,self.eq_gain[32],cfg,(&self.automation,32,beats[k])).1.map(|x|x.clamp(-1.,1.));
        }
    }
}
impl Engine {
    /// Transfer device-owned workers without creating or dropping threads in the callback.
    pub fn swap_workers(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.pool, &mut other.pool);
    }
}
