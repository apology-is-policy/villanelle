"""breaks.py : each break of facts/completion.rs fails a unit test of the module; run in v2"""
import re,subprocess,sys
P="src/facts/completion.rs"; whole=open(P).read()
B=[
 ("no content for a write","AtomTerm::Update { base, index, value } => Some(Content::Written(Write {","AtomTerm::Update { base, index, value } if false => Some(Content::Written(Write {"),
 ("a write changes nothing","(!is_written).then(|| write.vector.clone())","{ let _ = is_written; Some(write.vector.clone()) }"),
 ("a write changes every element","matches!(slot, Slot::Element(index) if *index == write.index)","matches!(slot, Slot::Element(_))"),
 ("a write changes the length","(!is_written).then(","(!is_written && *slot != Slot::Len).then("),
 ("rows say nothing of vectors before","            match self.before(&vector, slot) {\n                Some(earlier) => vector = earlier,\n                None => break,","            match self.before(&vector, slot).filter(|_| false) {\n                Some(earlier) => vector = earlier,\n                None => break,"),
 ("only writes of rows have a number at first","if let Some(number) = model.get(&id)\n","if constrained.contains(&id)\n                && let Some(number) = model.get(&id)\n"),
 ("a literal has no elements","for (index, item) in (0..).zip(items) {","for (index, item) in (0..).zip(items).take(0) {"),
 ("an element without a value stays its own","                            fixed.say(vector, &slot, &own);\n",""),
]
def run():
    r=subprocess.run(["cargo","test","--locked","--lib","facts::completion"],capture_output=True,text=True); o=r.stdout+r.stderr
    return r.returncode,re.findall(r"^test (\S+) \.\.\. FAILED",o,re.M),"could not compile" in o,o
code,failed,_,o=run(); print("NO BREAK:",code,failed)
if code: print(o[-3000:]); sys.exit(1)
bad=0
for name,a,b in B:
    assert whole.count(a)==1,(name,whole.count(a))
    open(P,"w").write(whole.replace(a,b)); code,failed,refused,o=run(); open(P,"w").write(whole)
    print("BREAK",name,":", "DOES NOT COMPILE" if refused else ", ".join(f.split("::")[-1] for f in failed) or "SURVIVES")
    if refused: print(o[-1500:])
    bad+=refused or not failed
print("breaks",len(B),"not caught",bad); sys.exit(bool(bad))
