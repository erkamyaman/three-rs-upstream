import './black.mjs'
import fs from 'node:fs'
const {Image}=await import(process.env.THREE_JS_DIR+'/test/e2e/image.js')
const diffs=[]
for(let i of [0,31,63,71,95,127,159,191]){
const [a,b]=await Promise.all(['js','rs'].map(async key=>{
const p=await Image.read('black/mesh_batch-'+key+'-'+i+'.png')
if(p.width!==800||p.height!==500||new Set(p.bitmap.data).size<50)throw Error('blank')
return p.scale(.5)}))
const n=a.compare(b,b.clone(),.1)
diffs.push(n); if(n>=100)process.exitCode=1
}
console.log(diffs);fs.writeFileSync('results/diffs.json',JSON.stringify(diffs))
