// Same film, same analytic AgX and camera as the previous 960x600 Web trial.
// Excluding file I/O from the hot resolves. Suppress PNG encoding entirely.
import {createHash} from 'node:crypto';
import {readFileSync, writeFileSync, mkdirSync} from 'node:fs';
import {resolve,join} from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {cpus} from 'node:os';
import assert from 'node:assert/strict';
import './proof.cjs';
const here=fileURLToPath(new URL('./',import.meta.url));
const [pkg=join(here,'../../../npm'),output='.',names='relay-30,relay-31']=process.argv.slice(2);
const nb=await import(pathToFileURL(resolve(pkg,'index.js')));
const hash=x=>createHash('sha256').update(x).digest('hex');
const now=()=>performance.now();
mkdirSync(output,{recursive:true});
await nb.init();nb.setAgxLut(null);
const start=now();
const bytes=readFileSync(join(here,'proof.wasm')),loaded=now();
const net=await OIDNProof.create(bytes);
const cold=now()-start;
const data={node:process.version,cpu:cpus()[0].model,model:hash(bytes),model_bytes:bytes.length,
  host:hash(readFileSync(join(pkg,'pkg/neoblender_wasm_bg.wasm'))),read_ms:loaded-start,cold_ms:cold,frames:{}};
const look={look:'agx-punchy',exposure:.35};
const options={width:960,height:600,seed:120,denoise:'guided',maxBounces:5};
for(const key of names.split(',')){
  const [name,frame]=key.split('-');
  const scene=new nb.Scene();
  scene.eval(readFileSync(join(here,'../../../examples/optics',name+'-motion.nb'),'utf8'));
  const warm=scene.createPreview({...options,frame:+frame,width:160,height:100});
  warm.advance(3);warm.rgba(look);warm.free();
  const film=scene.createPreview({...options,frame:+frame});
  const p=film._live();
  try{
    const r=data.frames[key]={guided:[],unet:[]};const s=now();
    film.setDenoise(false);
    for(let i=1;i<=16;i++){
      while(film.step(4096)){}
      if(i===1||i===4)r['raw'+i]=hash(film.rgba(look));
    }
    r.trace_preview=now()-s;assert.equal(film.samples,16);
    for(let repeat=0;repeat<7;repeat++){
      for(const mode of (repeat+(+frame))%2?['guided','unet']:['unet','guided']){
        p.proof_clear();film.setDenoise(false);
        const t=now();film.setDenoise('guided');
        let im,stats={};
        if(mode==='unet'){
          const aov=p.proof_planes();net.input.set(aov);
          const c=now();const prediction=net.run(),e=now();
          im=p.proof_display(prediction);
          const d=now();
          stats={ms:d-t,guides:c-t,inference:e-c,display:d-e};
          if(repeat===0)r.planes=hash(aov);
        }else{
          im=film.rgba(look);stats.ms=now()-t;
        }
        assert.equal(im.length,960*600*4);
        const sha=hash(im);
        if(repeat===0){
          r[mode+'_hash']=sha;
          writeFileSync(join(output,key+'-'+mode+'.rgba'),im);
          r[mode+'_first']=stats;
        }else{
          assert.equal(sha,r[mode+'_hash']);
          r[mode].push(stats);
        }
      }
    }
    console.log(key,r.guided.map(x=>x.ms.toFixed(2)),r.unet.map(x=>x.ms.toFixed(2)));
    writeFileSync(join(output,'web.json'),JSON.stringify(data,null,2));
  }finally{film.free();scene.free()}
}
