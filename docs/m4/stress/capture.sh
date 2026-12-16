set -eu
mkdir -p frames
export FILM=1
echo 192 | ../target/release/examples/stress_gpu mesh_batch frames/batch check
../target/release/examples/stress_cpu cloth > cloth-rs.txt
node cpu.mjs cloth > cloth-js.txt
python3 - <<'PY'
import json
a,b=[json.loads(open('cloth-'+key+'.txt').readlines()[-1])[1] for key in ('js','rs')]
assert len(a)==192 and a==b
print('Matched 192 cloth steps')
PY
