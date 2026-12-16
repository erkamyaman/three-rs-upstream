import fs from 'node:fs'
const root=process.env.THREE_JS_DIR
const {Object3D,Vector3:V,Frustum,Matrix4,Sphere}=await import(root+'/build/three.module.js')
const [mode,file]=process.argv.slice(2),times=[],checks=[]
const hash=(h,x)=>Math.imul(h^x,16777619)>>>0
const ready=()=>console.log('ready')
if(mode==='graph'||mode==='start'){
const scene=new Object3D()
for(let i=0;i<100;i++){
const g=new Object3D();g.position.set(i%10*40-180,0,-(Math.floor(i/10)*32+20));scene.add(g)
for(let j=0;j<500;j++){
const n=new Object3D();n.position.set(j%25-12,(i*31+j*17)%43-21,Math.floor(j/25)-10);g.add(n)
}}
const fr=new Frustum().setFromProjectionMatrix(new Matrix4().makePerspective(-.6,.6,.4,-.4,1,280))
for(let f=0;f<(mode==='start'?1:100);f++){
const t=performance.now();scene.position.x=Math.sin(f*.063)*110;scene.updateMatrixWorld(true)
let count=0,h=2166136261;const sphere=new Sphere(new V(),.5)
scene.traverse(n=>{if(n.children.length)return;sphere.center.setFromMatrixPosition(n.matrixWorld)
const visible=+fr.intersectsSphere(sphere);h=hash(h,visible);count+=visible})
times.push(performance.now()-t);checks.push([h,count]);if(!f)ready()
}
}else if(mode==='cloth'){
const p=Array.from({length:16384},(_,i)=>new V(i%128-63.5,75-Math.floor(i/128),0)),prev=p.map(v=>v.clone()),d=new V()
const b=new Float32Array(1),u=new Uint32Array(b.buffer),film=!!process.env.FILM
for(let f=0;f<(film?192:100);f++){
const t=performance.now(),wind=new V(.004,-.035,Math.fround(.023*Math.cos(f*.065)))
for(let i=128;i<p.length;i++){d.subVectors(p[i],prev[i]);prev[i].copy(p[i]);p[i].addScaledVector(d,.992).add(wind)}
const ball=new V(Math.fround(24*Math.sin(f*.04)),4,-12)
for(let k=0;k<6;k++){
for(let i=128;i<p.length;i++){
for(let q=0;q<2;q++){
if(q&&i%128===0)continue
const j=i-(q?1:128);d.subVectors(p[i],p[j]);const s=1-1/d.length()
if(j<128)p[i].addScaledVector(d,-s)
else{p[i].addScaledVector(d,-s*.5);p[j].addScaledVector(d,s*.5)}
}
d.subVectors(p[i],ball);const l=d.length();if(l<32)p[i].addScaledVector(d,32/l-1)
}}
times.push(performance.now()-t);if(!f)ready()
let h=2166136261
for(const v of p){for(const x of [v.x,v.y,v.z]){if(!Number.isFinite(x))throw Error();b[0]=x;h=hash(h,u[0])}}
checks.push([h,p.length])
}
}else{
const {OBJLoader}=await import(root+'/examples/jsm/loaders/OBJLoader.js')
const src=mode==='parse'?fs.readFileSync(file,'utf8'):null,loader=new OBJLoader()
for(let i=0;i<(mode==='load'?1:4);i++){
const t=performance.now(),obj=loader.parse(src??fs.readFileSync(file,'utf8'))
times.push(performance.now()-t);if(!i)ready()
let h=2166136261,n=0
for(const child of obj.children)for(const name of ['position','normal','uv']){
const a=child.geometry.attributes[name].array
for(const x of new Uint32Array(a.buffer,a.byteOffset,a.length)){h=hash(h,x);n++}
}
checks.push([h,n])
}}
console.log(JSON.stringify([times,checks]))
