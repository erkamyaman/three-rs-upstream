import fs from 'node:fs'
import {createRequire} from 'node:module'
import http from 'node:http'
const root=process.env.THREE_JS_DIR
const pup=createRequire(root+'/package.json')('puppeteer')
const server=http.createServer((req,res)=>{
 const p=req.url
 if(p==='/'){res.setHeader('Content-Type','text/html');res.end('<script type="importmap">'+JSON.stringify({imports:{three:'/build/three.module.js'}})+'</script>');return}
 if(!['/cloth.bin','/terrain.obj','/build/three.module.js','/build/three.core.js','/examples/jsm/loaders/OBJLoader.js'].includes(p)){res.writeHead(404);res.end();return}
 res.setHeader('Content-Type',p.endsWith('.js')?'application/javascript':'application/octet-stream')
 fs.createReadStream((p.endsWith('.js')?root:'.')+p).pipe(res)
})
await new Promise(r=>server.listen(0,'127.0.0.1',r))
const browser=await pup.launch({executablePath:'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',headless:true})
try{
for(const mode of ['cloth','terrain']){
 const page=await browser.newPage()
 await page.goto('http://127.0.0.1:'+server.address().port)
 await page.evaluate(async mode=>{
 const T=await import('three'),{OBJLoader}=await import('/examples/jsm/loaders/OBJLoader.js')
 const scene=new T.Scene(),cam=new T.PerspectiveCamera(32,2,1,1500)
 const r=new T.WebGLRenderer({antialias:true,preserveDrawingBuffer:true})
 r.setSize(1280,640)
 scene.background=new T.Color('#091422')
 scene.add(new T.HemisphereLight(0xc5efff,0x493558,1.28))
 for(const [color,power,x,y,z] of [[0xfbf7ed,2.35,-80,120,50],[0x89cdff,2.2,100,90,-90],[0xff9850,2,-60,30,-90]]){
 const l=new T.DirectionalLight(color,power);l.position.set(x,y,z);scene.add(l)
 }
 let update
 if(mode==='terrain'){
 const model=new OBJLoader().parse(await (await fetch('/terrain.obj')).text())
 const geom=model.children[0].geometry
 geom.translate(-150,0,-150)
 if(geom.attributes.position.count!==540000)throw Error('geometry')
 const palette=['#082557','#026d9f','#28b9b2','#bed596','#f2ac5e','#fb6648'].map(x=>new T.Color(x))
 const colors=[]
 for(let i=0;i<540000;i++){
 const h=(geom.attributes.position.getY(i)+12)/24*4.999,j=Math.floor(h)
 const col=palette[j].clone().lerp(palette[j+1],h-j)
 colors.push(...col.toArray())
 }
 geom.setAttribute('color',new T.Float32BufferAttribute(colors,3))
 const m=new T.Mesh(geom,new T.MeshStandardMaterial({vertexColors:true,roughness:.76}))
 scene.add(m)
 const grid=new T.Mesh(geom,new T.MeshBasicMaterial({wireframe:true,transparent:true,opacity:.13,color:0x071827}))
 scene.add(grid)
 scene.fog=new T.FogExp2(0x091422,.00155)
 update=f=>{const a=f*Math.PI/96;cam.position.set(Math.sin(a)*374,195+22*Math.sin(a*2),Math.cos(a)*374);cam.lookAt(0,2,0)}
 }else{
 const coords=new Float32Array(await(await fetch('/cloth.bin')).arrayBuffer())
 if(coords.length!==192*16384*3)throw Error('cloth')
 const geom=new T.PlaneGeometry(127,127,127,127)
 const tex=document.createElement('canvas');tex.width=tex.height=1024
 const g=tex.getContext('2d')
 for(let y=0;y<16;y++)for(let x=0;x<16;x++){g.fillStyle=(x+y)%2?'#00b9a6':'#057f99';g.fillRect(x*64,y*64,64,64)}
 g.strokeStyle='#ffcb74';g.lineWidth=12;g.strokeRect(15,15,994,994)
 const map=new T.CanvasTexture(tex);map.colorSpace=T.SRGBColorSpace
 const m=new T.Mesh(geom,new T.MeshStandardMaterial({map,side:T.DoubleSide,roughness:.45}))
 m.frustumCulled=false;scene.add(m)
 const ball=new T.Mesh(new T.SphereGeometry(31.8,64,32),new T.MeshStandardMaterial({color:0xff8339,roughness:.32}));scene.add(ball)
 update=f=>{geom.attributes.position.array.set(coords.subarray(f*49152,(f+1)*49152));geom.attributes.position.needsUpdate=true;geom.computeVertexNormals()
 ball.position.set(Math.fround(24*Math.sin(f*.04)),4,-12)
 const a=1.05*Math.sin(f*.032-.8)
 cam.position.set(385*Math.sin(a),22,385*Math.cos(a));cam.lookAt(0,9,0)}
 }
 window.shot=f=>{update(f);r.render(scene,cam);return r.domElement.toDataURL('image/jpeg',.96)}
 },mode)
 for(let f=0;f<192;f++){
 const data=await page.evaluate(f=>window.shot(f),f)
 fs.writeFileSync('frames/'+mode+'-'+f+'.jpg',Buffer.from(data.split(',')[1],'base64'))
 }
 await page.close()
}
}finally{await browser.close();server.closeAllConnections();server.close()}
