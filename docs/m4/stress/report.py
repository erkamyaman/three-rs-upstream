from pathlib import Path
import json,statistics as st,math,random
gpu=json.loads(Path('results/timing.json').read_text())
cpu=json.loads(Path('results/cpu-12.json').read_text())
assert len(gpu)==32 and len(cpu)==72
out=[]
def report(name,rows,fn,unit='ms'):
 a=[[fn(r,k) for k in ['rs','js']] for r in rows]
 def metric(i):
  x=sorted(z for v in a for z in v[i])
  return [st.median(x),x[math.ceil(len(x)*.95)-1]]
 logs=[math.log(st.median(x)/st.median(y)) for x,y in a]
 def pct(l):return (math.exp(st.mean(l))-1)*100
 orders=[[l for l,r in zip(logs,rows) if r['first']==k] for k in ['rs','js']]
 assert len(orders[0])==len(orders[1])
 ids=sorted(set(r['session'] for r in rows))
 sessions=[st.mean(l for l,r in zip(logs,rows) if r['session']==i) for i in ids]
 rng=random.Random(382)
 boot=sorted(pct(rng.choices(sessions,k=len(ids))) for i in range(5000))
 obj=dict(name=name,unit=unit,rs=metric(0),js=metric(1),pct=pct(logs),ci=[boot[124],boot[4874]],order=list(map(pct,orders)),wins=sum(l<0 for l in logs),pairs=len(logs))
 print(name,*[round(z,3) for z in obj['rs']+obj['js']],*[round(z,1) for z in [obj['pct'],*obj['ci'],*obj['order']]],obj['wins'])
 out.append(obj)
for s in range(8):
 b=[r for r in gpu if r['session']==s]
 assert [r['offset'] for r in b]==[64,96,128,160] and sum(r['first']=='rs' for r in b)==2
assert all(len(r[k])==32 for r in gpu for k in ['js','rs'])
report('batch',gpu,lambda r,k:r[k][8:])
for mode in ['graph','cloth','parse','cerberus','load','start']:
 b=[r for r in cpu if r['name']==mode]
 assert len(b)==12 and all(r['js']['checks']==r['rs']['checks'] for r in b)
 skip=20 if mode in ['graph','cloth'] else int(mode in ['cerberus','parse'])
 report(mode,b,lambda r,k:r[k]['ms'][skip:])
 if mode in ['start','load']:
  report(mode+'-rss',b,lambda r,k:[r[k]['rss']],'MiB')
  report(mode+'-ready',b,lambda r,k:[r[k]['ready']])
Path('summary.json').write_text(json.dumps(out,indent=2))
if Path('results/warm-8.json').exists():
 rows=json.loads(Path('results/warm-8.json').read_text())
 assert len(rows)==8 and all(len(r['js']['ms'])==len(r['rs']['ms'])==16 and r['js']['checks']==r['rs']['checks'] for r in rows)
 report('warm',rows,lambda r,k:r[k]['ms'][8:])
 Path('summary.json').write_text(json.dumps(out,indent=2))
