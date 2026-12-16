import fs from 'node:fs';
import {createRequire} from 'node:module';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
const root=process.env.THREE_JS_DIR;
const require=createRequire(root+'/package.json');
const pup=require('puppeteer');
const {createServer}=await import(root+'/utils/server.js');
const server=createServer({root});
await new Promise(r=>server.listen(0,'127.0.0.1',r));
const url='http://127.0.0.1:'+server.address().port;
const browser=await pup.launch({executablePath:process.env.CHROME||'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',headless:true,args:['--enable-unsafe-webgpu','--hide-scrollbars'],defaultViewport:{width:800,height:500,deviceScaleFactor:1}});
const check=process.argv[2]==='check';
const scenes=process.argv.slice(3);
try {
 console.log(await browser.version());
 const rows=[];
 for(let session=0;session<(check?1:8);session++){
 for(const name of (session%2?[...scenes].reverse():scenes)){
 const native=spawn('../target/release/examples/stress_gpu',[name,'results/'+name+'-rs',...(check?['check']:[])],{stdio:['pipe','pipe','inherit']});
 const lines=createInterface({input:native.stdout})[Symbol.asyncIterator]();
 const receive=async()=>{const msg=await lines.next();if(msg.done)throw Error('native exited');return msg.value};
 if(await receive()!=='ready')throw Error('bad handshake');
 const rust=async n=>{native.stdin.write(n+'\n');return JSON.parse(await receive())};
 try{
 const p=await browser.newPage(), errors=[];
 p.on('pageerror',e=>errors.push(String(e)));
 p.on('console',e=>{if(e.type()==='error')errors.push(e.text())});
 const script=fs.readFileSync(root+'/test/e2e/deterministic-injection.js','utf8').replace('const now = () => 0;', 'const now = () => globalThis.tick || 0;');
 await p.evaluateOnNewDocument(script);
 await p.setRequestInterception(true);
 p.on('request',r=>{
 const path=r.url().slice(url.length);
 if(!r.url().startsWith(url+'/'))return r.abort();
 if(path==='/favicon.ico')return r.respond({status:204});
 if(path==='/examples/webgpu_'+name+'.html'){
 const body=fs.readFileSync(root+path,'utf8').replace('MAX_GEOMETRY_COUNT = 20000','MAX_GEOMETRY_COUNT = 100000').replace('count: 512,','count: 100000,').replace('dynamic: 16,','dynamic: 100000,').replace('renderer.inspector = new Inspector();','globalThis.original=renderer.inspector;renderer.inspector = new Inspector();').replace('original:renderer.inspector','original:globalThis.original').replace('renderer.setAnimationLoop( animate );','globalThis.bench = {renderer, original:globalThis.original, animate, ready:()=>api.count===100000&&api.dynamic===100000&&mesh.instanceCount===100000};');
 return r.respond({status:200,headers:{'Cross-Origin-Opener-Policy':'same-origin','Cross-Origin-Embedder-Policy':'require-corp'},contentType:'text/html',body});
 }
 if(path==='/build/three.tsl.js' && name==='instance_mesh'){
 const source=fs.readFileSync(root+path,'utf8');
 const key='lerp( minElementValue, maxElementValue, Math.random() )';
 if(!source.includes(key))throw Error('unknown RangeNode');
 return r.respond({status:200,contentType:'application/javascript',body:source.replace(key,'lerp( minElementValue, maxElementValue, globalThis.rangeRandom() )')});
 }
 if(/^\/build\/three\.(core|module|webgpu)\.js$/.test(path))return r.respond({status:200,contentType:'application/javascript',body:fs.readFileSync(root+path,'utf8').replaceAll('Math.random() * 0xffffffff','Math._random() * 0xffffffff')});
 return r.continue();
 });
 await p.goto(url+'/examples/webgpu_'+name+'.html',{waitUntil:'networkidle0'});
 if(errors.length)throw Error(errors.join('\n'));
 const info=await p.evaluate(async()=>{
 let seed=Math.PI/4;
 globalThis.rangeRandom=()=>{const x=Math.sin(seed++)*10000;return x-Math.floor(x)};
 if(!crossOriginIsolated)throw Error('timer isolation');
 const {renderer,ready}=bench;
 if(!ready())throw Error('missing geometry');
 renderer.inspector=bench.original;
 await renderer.init();
 const a={info:renderer.backend.device.adapterInfo};
 return [a.info.vendor,a.info.architecture,a.info.isFallbackAdapter,renderer.domElement.width,renderer.domElement.height];
 });
 console.log(name,info);
 if(info[0]!=='apple'||!info[1].startsWith('metal')||info[2]!==false||info[3]!==800||info[4]!==500)throw Error('adapter/size');
 const run=async(n,offset)=>p.evaluate(async ([check,n,offset])=>{
 const {renderer,animate}=bench;
 const q=renderer.backend.device.queue;
 const result=[];
 for(let i=0;i<n;i++){
 globalThis.tick=(offset+i)*1000/60;
 const start=performance._now();
 renderer.info.reset(); renderer._nodes.nodeFrame.update(); renderer.info.frame=renderer._nodes.nodeFrame.frameId;
 animate();
 const png=check&&[0,31,63,71,95,127,159,191].includes(i)?renderer.domElement.toDataURL():null;
 await q.onSubmittedWorkDone();
 const elapsed=performance._now()-start;
 if(png)result.push([i,png]);else if(!check)result.push(elapsed);
 }
 return result;
 },[check,n,offset]);
 if(check){
   await rust(192);
   (await run(192,0)).forEach(([i,png])=>fs.writeFileSync('results/'+name+'-js-'+i+'.png',Buffer.from(png.split(',')[1],'base64')));
 }else{
   const start=(session%4===0||session%4===3)?'rs':'js';
   const other=start==='js'?'rs':'js';
   const step=(key,n,offset)=>key==='rs'?rust(n):run(n,offset);
   for(const offset of [0,32])for(const key of [other,start])await step(key,32,offset);
   let offset=64;
   for(const first of [start,other,other,start]){
     const second=first==='js'?'rs':'js';
     const row={name,session,first,offset};
     for(const key of [first,second]){
       const a=await step(key,32,offset);
       if(a.length!==32||!a.every(v=>Number.isFinite(v)&&v>0))throw Error('invalid block');
       row[key]=a;
     }
     rows.push(row);fs.writeFileSync('results/progress.json',JSON.stringify(rows));
     offset+=32;
   }
   console.log('done',name,session);
 }
 if(errors.length)throw Error(errors.join('\n'));
 await p.close();
 }finally{native.stdin.end('stop\n')}
 }
 }
 if(!check)fs.writeFileSync('results/timing.json',JSON.stringify(rows));
} finally {await browser.close();server.close();server.closeAllConnections?.();}
