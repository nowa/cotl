# hold.py SHELL lines.json calls.jsonl [WORKERS]: runs each line that has calls with the shell, and holds what each program got to what the calls say
import sys,json,subprocess,os,tempfile,shutil
from concurrent.futures import ThreadPoolExecutor
sh=sys.argv[1].split(); lines=json.load(open(sys.argv[2])); calls=[json.loads(l) for l in open(sys.argv[3])]
here=os.path.dirname(os.path.abspath(__file__)); assert len(lines)==len(calls)
def one(x):
    line,said=x; d=tempfile.mkdtemp()
    try:
        r=subprocess.run(sh+['-c',line],env={'PATH':here+':/usr/bin:/bin','OUT':d,'HOME':'/nowhere','LC_ALL':'C.UTF-8'},stdin=subprocess.DEVNULL,capture_output=True,timeout=20)
        for c in said:
            n=c['words'][1]
            try: args=open(f'{d}/{n}.args',encoding='utf-8',errors='backslashreplace',newline='').read(); got=open(f'{d}/{n}.in',encoding='utf-8',errors='backslashreplace',newline='').read()
            except FileNotFoundError: return ('did not run',line,said,r.stderr.decode(errors='replace'))
            if args!=''.join(a+'\n--\n' for a in c['words'][1:]): return ('words',line,said,args)
            if got!=(c['input'] or ''): return ('input',line,said,got)
        if len(os.listdir(d))!=2*len(said): return ('more ran',line,said,str(os.listdir(d)))
        if r.stderr: return ('told',line,said,r.stderr.decode(errors='replace'))
    except subprocess.TimeoutExpired: return ('time',line,said,'')
    finally: shutil.rmtree(d,ignore_errors=True)
todo=[x for x in zip(lines,calls) if x[1] and all(len(c['words'])>1 and c['words'][0]=='p' for c in x[1])]
with ThreadPoolExecutor(int(sys.argv[4]) if len(sys.argv)>4 else 8) as e: bad=[b for b in e.map(one,todo) if b]
kinds={}
for b in bad: kinds.setdefault(b[0],[]).append(b)
print(sys.argv[1],len(lines),'lines,',sum(c is not None for c in calls),'with calls,',len(todo),'run,',sum(1 for x in todo for c in x[1] if c['input'] is not None),'inputs;',{k:len(v) for k,v in kinds.items()} or 'none differs')
for k,v in kinds.items():
    for b in sorted(v,key=lambda b:len(b[1]))[:3]: print(k,json.dumps(b[1]),'\n   said',json.dumps([(c['words'],c['input']) for c in b[2]]),'\n   got ',json.dumps(b[3]))
