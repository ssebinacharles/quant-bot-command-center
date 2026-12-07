from pathlib import Path
import sys,re,json
root=Path(__file__).resolve().parents[1];version=sys.argv[1]
p=root/'rust-backend/Cargo.toml';p.write_text(re.sub(r'version = "[^"]+"',f'version = "{version}"',p.read_text(),count=1))
for name in ['package.json','package-lock.json']:
 p=root/'frontend'/name;v=json.loads(p.read_text());v['version']=version
 if 'packages' in v:v['packages']['']['version']=version
 p.write_text(json.dumps(v,indent=2)+'\n')

p=root/'rust-backend/Cargo.lock'
s=p.read_text()
for name in ['snail-api','snail-backtest','snail-core']:
 s=re.sub(r'(name = "'+name+r'"\nversion = ")[^"]+(")',lambda m:m[1]+version+m[2],s)
p.write_text(s)
