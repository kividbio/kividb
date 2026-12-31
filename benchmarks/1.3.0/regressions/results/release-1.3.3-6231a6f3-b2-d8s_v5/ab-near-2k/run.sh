cd ~; R=harness/benchmarks/1.3.0/regressions; PY=~/.cache/kividb-regress/venv/bin/python
[ -x $PY ] || PY=$(ls -d ~/.cache/*/venv/bin/python | head -1)
rm -rf ab; mkdir ab
B132=~/.cache/kividb-regress/releases/v1.3.2/default/kividb; B133=~/cand/target/release/kividb
one(){ mkdir -p ab/$1-$2-$3; timeout 300 $PY $R/suites/near-2k-ab.py --config near-2k --engine candidate --kind kividb --bin $4 --out ab/$1-$2-$3 </dev/null > ab/$1-$2-$3/log 2>&1; }
for i in $(seq 1 20); do
 if [ $((i%2)) = 1 ]; then one v132 $i a $B132; one v133 $i a $B133; else one v133 $i a $B133; one v132 $i a $B132; fi
done
echo AB-DONE > ab/done
