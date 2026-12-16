import {createRequire} from 'node:module';
import fs from 'node:fs';
const require=createRequire(process.env.THREE_JS_DIR+'/package.json');
const {PNG}=require('pngjs');
for(const f of fs.readdirSync('results').filter(f=>f.endsWith('.png'))){
 const p=PNG.sync.read(fs.readFileSync('results/'+f));
 for(let k=0;k<p.data.length;k+=4){
 if(f.includes('-js-'))for(let j=0;j<3;j++)p.data[k+j]=Math.round(p.data[k+j]*p.data[k+3]/255);
 p.data[k+3]=255;
 }
 fs.writeFileSync('black/'+f,PNG.sync.write(p));
}
