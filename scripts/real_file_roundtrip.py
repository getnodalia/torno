#!/usr/bin/env python3
"""Open, export and reopen real CAD files with torno-cli and compare what came back.

For every file under a folder with one of the extensions (default .stp, .step; set the
environment variable ROUNDTRIP_EXT, e.g. "fcstd,igs,iges", to read other formats, matched in any
letter case; the export is STEP unless ROUNDTRIP_OUT names another extension, e.g. "stl"; ROUNDTRIP_JOBS runs several files at once): `eval` it (volume, area, face and body counts), export it
with `run --out`, `eval` the export, and also `run --save` it as a .torno and `eval` that.
Nothing is downloaded or committed here: the files are public ones fetched by hand (see
docs/real-files.md). Usage:

    python3 -I scripts/real_file_roundtrip.py TORNO_CLI FILES_DIR WORK_DIR

Writes WORK_DIR/results.json and prints one line per file.
"""
import concurrent.futures
import glob
import json
import os
import re
import subprocess
import sys
import time

B, root, work = sys.argv[1], sys.argv[2], sys.argv[3]
os.makedirs(work, exist_ok=True)
exts={"."+e.strip().lower() for e in os.environ.get("ROUNDTRIP_EXT","stp,step").split(",")}
files=sorted(f for f in glob.glob(root+"/**/*",recursive=True)
             if os.path.isfile(f) and os.path.splitext(f)[1].lower() in exts)
def run(args,t=400):
    s=time.time()
    p=subprocess.run([B]+args,capture_output=True,text=True,timeout=t)
    return p.returncode,time.time()-s,(p.stdout+p.stderr)[-400:]
def meas(path,out):
    rc,dt,msg=run(["eval",path,"--json-out",out])
    if rc!=0 or not os.path.exists(out): return None,dt,msg
    return json.load(open(out)),dt,msg
def one(f):
    name=re.sub(r"[^A-Za-z0-9]+","_",os.path.splitext(os.path.relpath(f,root))[0]).strip("_")
    r={"file":os.path.relpath(f,root),"bytes":os.path.getsize(f)}
    try:
        a,dt,msg=meas(f,f"{work}/{name}.a.json"); r["open_s"]=round(dt,2)
        if a is None: r["error"]="open: "+msg; return r
        r["a"]=a["total"]; r["bodies"]=a["body_count"]
        out=f"{work}/{name}.rt.{OUT}"
        rc,dt,msg=run(["run","--in",f,"--out",out]); r["export_s"]=round(dt,2)
        if rc!=0 or not os.path.exists(out): r["error"]="export: "+msg
        else:
            r["rt_bytes"]=os.path.getsize(out)
            b,dt,msg=meas(out,f"{work}/{name}.b.json"); r["reopen_s"]=round(dt,2)
            if b is None: r["error"]="reopen: "+msg
            else: r["b"]=b["total"]; r["rt_bodies"]=b["body_count"]
        sv=f"{work}/{name}.torno"
        rc,dt,msg=run(["run","--in",f,"--save",sv])
        if rc==0 and os.path.exists(sv):
            c,dt,msg=meas(sv,f"{work}/{name}.c.json")
            if c: r["c"]=c["total"]
            else: r["error_native"]=msg
        else: r["error_native"]="save: "+msg
    except subprocess.TimeoutExpired: r["error"]="timeout"
    return r
OUT=os.environ.get("ROUNDTRIP_OUT","step")
res=[]
with concurrent.futures.ThreadPoolExecutor(max_workers=int(os.environ.get("ROUNDTRIP_JOBS","1"))) as pool:
    for r in pool.map(one,files):
        res.append(r); print(json.dumps(r)[:400],flush=True)
json.dump(res,open(work+"/results.json","w"),indent=1)
print("ALLDONE")
