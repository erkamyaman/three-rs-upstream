set -eu
sed 's/{ 1 } else { 4 }/{ 1 } else { 16 }/' ../examples/stress_cpu.rs > ../examples/stress_warm.rs
sed "s/mode==='load'?1:4/mode==='load'?1:16/" cpu.mjs > warm.mjs
sed -e 's/stress_cpu/stress_warm/g' -e 's/cpu.mjs/warm.mjs/g' -e "s/^jobs=.*/jobs=[('parse','terrain.obj')]/" -e "s/results\/cpu-/results\/warm-/" pairs.py > warm.py
(cd .. && cargo build --locked --release --example stress_warm)
python3 warm.py 8
