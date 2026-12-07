from pathlib import Path
import subprocess,zipfile,io,hashlib,json
root=Path(__file__).resolve().parents[1];dest=root.parent.parent/'deliverables'/'Snail-AI-Autonomous-Build.zip';dest.parent.mkdir(exist_ok=True)
versions=[]
for v in ['0.5.0','0.6.0','0.7.0','0.8.0','0.9.0','1.0.0']:
 r=subprocess.run(['git','rev-parse','--verify','v'+v],cwd=root,capture_output=True,text=True)
 if r.returncode==0:versions.append((v,r.stdout.strip()))
with zipfile.ZipFile(dest,'w',zipfile.ZIP_DEFLATED,compresslevel=9) as out:
 manifest=[]
 for v,commit in versions:
  raw=subprocess.check_output(['git','archive','--format=zip','--prefix=snail-ai-v'+v+'/','v'+v],cwd=root)
  out.writestr('versions/snail-ai-v'+v+'-source.zip',raw);manifest.append(dict(version=v,commit=commit,sha256=hashlib.sha256(raw).hexdigest()))
  if v==versions[-1][0]:
   with zipfile.ZipFile(io.BytesIO(raw)) as z:
    for n in z.namelist():
     if not n.endswith('/'):out.writestr('current/'+n.split('/',1)[1],z.read(n))
 out.writestr('VERSION_MANIFEST.json',json.dumps(manifest,indent=2))
 out.writestr('START_HERE.txt','Snail AI source bundle. Latest completed milestone: '+versions[-1][0]+'.\nRead current/README.md and current/docs/RELEASE_STATUS.md when present.\nLive trading is disabled. Profitability and actual broker acceptance are unverified.\n')
print(dest);print(dest.stat().st_size)
