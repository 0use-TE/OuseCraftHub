import json,hashlib,os,zipfile,shutil
from pathlib import Path
os.chdir(Path(__file__).resolve().parent)
mc=Path('../minecraft-forge/minecraft-data')
c=Path('cache')
pub=Path('packages')
pub.mkdir(exist_ok=True)
def sha(p):
 with open(p,'rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
assert sha('java.zip')=='e15ee1e54a5a3b38027a09cedfa87bc3348d7dd3ce50866dd3d9671d7fffc6c1'
with zipfile.ZipFile('java.zip') as z:
 for i in z.infolist():
  if i.is_dir():continue
  rel=i.filename.split('/',1)[1]
  assert '..' not in rel and not rel.startswith('/')
  d=c/'runtime'/rel;d.parent.mkdir(exist_ok=True,parents=True);d.write_bytes(z.read(i))
for src,dst in [('mods/automodpack-5.0.0-rc.8.jar','mods/automodpack-5.0.0-rc.8.jar'),('authlib/authlib-injector-1.2.8.jar','agent.jar')]:
 (c/dst).parent.mkdir(exist_ok=True,parents=True);shutil.copyfile(mc/src,c/dst)
v=json.loads((c/'versions/neoforge-21.1.268/neoforge-21.1.268.json').read_text())
cp=json.loads((c/'classpath.json').read_text())
for pattern in ['neoforged/neoforge/21.1.268/*-client.jar','neoforged/neoforge/21.1.268/*-universal.jar','minecraft/client/*/*-srg.jar','minecraft/client/*/*-extra.jar']:
 cp.append(str(next((c/'libraries/net').glob(pattern)).relative_to(c)))
(c/'launch.json').write_text(json.dumps(dict(cp=cp,main=v['mainClass'],args=v['arguments'])))
groups={'java':list((c/'runtime').rglob('*')),'game':[c/x for x in cp]+list((c/'versions').rglob('*'))+[c/'launch.json'],'mods':[c/'agent.jar',*list((c/'mods').glob('*.jar'))]}
a=0;size=0
for p in sorted((c/'assets').rglob('*')):
 if not p.is_file():continue
 if size>60*1024**2:a+=1;size=0
 groups.setdefault('assets-%02d'%a,[]).append(p);size+=p.stat().st_size
packs=[]
for name,paths in groups.items():
 files=[]
 tmp=pub/(name+'.tmp')
 with zipfile.ZipFile(tmp,'w',compression=zipfile.ZIP_STORED) as z:
  for p in sorted(paths):
   if p.is_dir():continue
   rel=str(p.relative_to(c))
   info=zipfile.ZipInfo(rel);info.external_attr=0o100644<<16
   z.writestr(info,p.read_bytes());files.append([rel,p.stat().st_size,sha(p)])
 digest=sha(tmp);url=name+'-'+digest[:16]+'.zip'
 packs.append(dict(url=url,size=tmp.stat().st_size,sha=digest,files=files));tmp.replace(pub/url)
 print(url,flush=True)
m=pub/'manifest.json';m.write_text(json.dumps(packs,separators=(',',':')))
print(sha(m),flush=True)
