import {createCanvas,loadImage} from '@napi-rs/canvas'
import fs from 'node:fs'
import {spawn} from 'node:child_process'
import {once} from 'node:events'
const summary=JSON.parse(fs.readFileSync('summary.json'))
const W=1280,H=1080,canvas=createCanvas(W,H),g=canvas.getContext('2d')
const white='#f5f6f8', muted='#b3c3d7'
function label(str,x,y,s,color=white,bold=false,max=1190){g.fillStyle=color;g.font=(bold?'bold ':'')+s+'px Helvetica Neue, Arial';g.fillText(str,x,y,Math.min(max,1220-x))}
function rect(x,y,w,h,col){g.fillStyle=col;g.fillRect(x,y,w,h)}
for(const [name,metric,title,detail,note,accent,hero] of [
 ['terrain','parse','180,000 triangles','12.95 MB OBJ   /   parse only','Mesh preview   •   File reads and rendering excluded','#ffbb74',26],
 ['cloth','cloth','16,384 cloth particles','6 solver passes per step','Simulation replay   •   CPU solver only','#63e9d4',68],
 ['batch','batch','100,000 moving objects','800 × 500   /   queue completion','Native replay   •   Offscreen Metal vs Chrome WebGPU','#b6b3ff',115]
]){
const row=summary.find(r=>r.name===metric)
const ff=spawn('ffmpeg',['-loglevel','error','-y','-f','rawvideo','-pixel_format','rgba','-video_size','1280x1080','-framerate','24','-i','-','-c:v','libx264','-crf','17','-pix_fmt','yuv420p','-movflags','+faststart','media/'+name+'.mp4'],{stdio:['pipe','inherit','inherit']})
for(let f=0;f<192;f++){
rect(0,0,W,H,'#0c121e')
label('three-rs   /   three.js',54,63,37,accent,true)
label('APPLE M4     •     '+(name==='batch'?'METAL & CHROME':'RUST & NODE 24'),769,59,25,muted,true)
label(title,52,132,61,white,true,735);label(detail,799,127,27,muted)
const frame=await loadImage('frames/'+name+'-'+f+(name==='batch'?'.png':'.jpg'))
if(name==='batch'){rect(0,180,1280,580,'#090e18');g.drawImage(frame,176,180,928,580)}
else g.drawImage(frame,0,148,1280,640)
rect(0,762,W,318,'#0c121e');rect(0,762,W*(f+1)/192,5,accent)
label('three.js   /   '+(name==='batch'?'Chrome':'Node.js'),52,827,30,muted,true)
label('three-rs   /   native',450,827,30,accent,true)
label('Paired reduction',872,827,30,muted,true)
label(row.js[0].toFixed(2)+' ms',50,906,61,white,true)
label(row.rs[0].toFixed(2)+' ms',449,906,61,accent,true)
label((-row.pct).toFixed(1)+'%',870,906,61,white,true)
label('Medians   /   '+row.pairs+' pairs   /   '+note,53,963,29,muted)
rect(53,990,1172,1,'#3b4a5d')
label('github.com/oneilltomhq/three-rs',52,1047,32,accent,true)
label('Tom O’Neill and contributors',802,1045,28,white)
if(f===hero)fs.writeFileSync('media/'+name+'.png',canvas.toBuffer('image/png'))
if(!ff.stdin.write(canvas.data()))await once(ff.stdin,'drain')
}
ff.stdin.end();if((await once(ff,'close'))[0])throw Error('ffmpeg')
console.log(name)
}
