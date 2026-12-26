"""Instrumentation for one Web experiment at b2fa6e01, in a disposable checkout."""
from pathlib import Path
import hashlib,sys
assert __debug__
here=Path(__file__).resolve().parent
base=here.parents[2]
weights=base/'crates/neoblender-render/weights/rt_hdr_alb_nrm_small.tza'
tza=weights.read_bytes()
assert hashlib.sha256(tza).hexdigest()=='980ea307e7825cae23ed8b1addf8de62ece84b61094795a5631ebf1c91b2e1a7'
# Make the model available to compilers that do not implement C23 embed.
(here/'weights.inc').write_text('\n'.join(','.join(map(str,tza[i:i+32]))+',' for i in range(0,len(tza),32)))
def insert(p,k,v):
    s=p.read_text()
    assert s.count(k)==1 and "fn proof_planes" not in s
    p.write_text(s.replace(k,v+k))
p=base/'crates/neoblender-render/src/pathtracer/preview.rs'
s=p.read_text()
copy=s[s.index('        let samples = self.samples() as f32;',s.index('    fn resolve(')):s.index('            hdr = if self.filter == PreviewFilter::Guided')]
assert copy.count('self.filter == PreviewFilter::Guided')==1
copy=copy.replace('self.filter == PreviewFilter::Guided','false') # Native neural guide path
post=s[s.index('        if let Some(post) = &self.post {',s.index('    fn resolve(')):s.index('\n        hdr\n    }',s.index('    fn resolve('))]
display=s[s.index('        self.opts.view = view;',s.index('    pub fn image(')):s.index('\n}',s.index('    pub fn image('))]
assert 'self.resolved[index].as_ref().unwrap()' in display
display=display.replace('self.resolved[index].as_ref().unwrap()','&hdr')
insert(p,'    fn resolve(&mut self)',"""
    // Expose the averaged buffers that nn_denoise expects. A production
    // integration would also need bounds checks, error recovery and UI.
    pub fn proof_planes(&mut self) -> Vec<f32> {
        assert!(self.cam.w == 960 && self.cam.h == 600 && self.samples() == 16 && self.partial == 0);
"""+copy+"""
            let mut data = Vec::with_capacity(9*960*600);
            for plane in [buffers.color,buffers.albedo,buffers.normal] {
                data.extend_from_slice(plane.as_flattened());
            }
            return data;
        }
        panic!("guides required")
    }
    pub fn proof_display(&mut self, data: Vec<f32>) -> Result<ImageBuffer,String> {
        assert_eq!(data.len(),3*960*600);
        let mut hdr = data.chunks_exact(3).map(|x|[x[0],x[1],x[2]]).collect::<Vec<_>>();
        let view = ViewTransform::AgXPunchy;
        let exposure = 0.35;
"""+post+"\n"+display+"""
    pub fn proof_clear(&mut self) {
        self.resolved=[None,None,None];
    }
""")
p=base/'crates/neoblender-wasm/src/lib.rs'
insert(p,'    /// Row-major, top-left RGBA8. Display changes leave the film untouched.',"""
    pub fn proof_planes(&mut self) -> Vec<f32> { self.inner.proof_planes() }
    pub fn proof_display(&mut self, data: Box<[f32]>) -> Vec<u8> {
        self.inner.proof_display(data.into_vec()).unwrap().rgba
    }
    pub fn proof_clear(&mut self) { self.inner.proof_clear() }
""")
