import time,subprocess as sp,json,os,re,sys,pathlib
P=pathlib.Path
def run(mode,engine,path):
    cmd=['../target/release/examples/stress_cpu'] if engine=='rs' else ['node','cpu.mjs']
    start=time.perf_counter()
    with sp.Popen(['/usr/bin/time','-l',*cmd,mode,path],stdout=sp.PIPE,stderr=sp.PIPE,text=True) as p:
        ready=p.stdout.readline().strip()
        launch=(time.perf_counter()-start)*1000
        out,err=p.communicate(timeout=120)
        if ready!='ready' or p.returncode: raise RuntimeError((cmd,ready,out[:100],err))
    ms,checks=json.loads(out)
    assert all(t>0 for t in ms)
    return dict(ready=launch,rss=int(re.search(r'(\d+)\s+maximum resident set size',err)[1])/1048576,ms=ms,checks=checks)
jobs=[('graph',''),('cloth',''),('parse','terrain.obj'),('load','terrain.obj'),('start',''),('parse',os.environ['THREE_JS_DIR']+'/examples/models/obj/cerberus/Cerberus.obj')]
rows=[]
for i in range(int(sys.argv[1])):
    order=jobs[i%6:]+jobs[:i%6]
    for mode,path in order:
        name=mode if 'Cerberus' not in path else 'cerberus'
        keys=['rs','js'] if (i+jobs.index((mode,path)))%4 in [0,3] else ['js','rs']
        row=dict(name=name,session=i,first=keys[0])
        for k in keys: row[k]=run(mode,k,path)
        if row['js']['checks']!=row['rs']['checks']:
            print(name,'MISMATCH',[(n,a,b) for n,(a,b) in enumerate(zip(row['js']['checks'],row['rs']['checks'])) if a!=b][:3],flush=True)
            sys.exit(1)
        print(i,name,keys[0],*[round(row[k]['ms'][-1],3) for k in ['rs','js']],flush=True)
        rows.append(row)
        P('results/cpu-'+sys.argv[1]+'.json').write_text(json.dumps(rows))
