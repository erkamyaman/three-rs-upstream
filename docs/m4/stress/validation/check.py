from pathlib import Path
import os,sys,json,subprocess
p=Path(__file__).resolve().parent.parent
engine,case=sys.argv[1:]
assert engine in ('js','rs') and case in ('cloth','graph','terrain','cerberus')
cmd=['node','cpu.mjs'] if engine=='js' else ['../target/release/examples/stress_cpu']
if case in ('cloth','graph'):cmd.append(case)
else:cmd+=['load','terrain.obj' if case=='terrain' else os.environ['THREE_JS_DIR']+'/examples/models/obj/cerberus/Cerberus.obj']
out=subprocess.check_output(cmd,cwd=p,text=True)
assert out.splitlines()[0]=='ready'
checks=json.loads(out.splitlines()[-1])[1]
assert len(checks)==(100 if case in ('graph','cloth') else 1)
print(json.dumps(checks))
