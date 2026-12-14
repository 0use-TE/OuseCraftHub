from pathlib import Path
import zipfile,json,requests,threading,shutil,time,hashlib,concurrent.futures,os,sys
os.chdir(Path(__file__).resolve().parent)
base=Path('../minecraft-forge')
cache=Path('cache')
cache.mkdir(exist_ok=True)
mc=base/'minecraft-data'
bundle=next((base/'client-backups').glob('minecraft-client-1.21.1-neoforge-21.1.268.zip'))
with zipfile.ZipFile(bundle) as z:
 for name in z.namelist():
  assert name.startswith(('libraries/','versions/')) and '..' not in name
  z.extract(name,cache)
v=json.loads((cache/'versions/1.21.1/1.21.1.json').read_text())
n=json.loads((cache/'versions/neoforge-21.1.268/neoforge-21.1.268.json').read_text())
assert hashlib.sha1((cache/'versions/1.21.1/1.21.1.jar').read_bytes()).hexdigest()==v['downloads']['client']['sha1']
local=threading.local()
def fetch(task):
 rel,url,h=task
 dest=cache/rel
 dest.parent.mkdir(parents=True,exist_ok=True)
 for f in (dest,mc/rel):
  if f.is_file() and h and hashlib.sha1(f.read_bytes()).hexdigest()==h:
   if f!=dest:shutil.copyfile(f,dest)
   return
 if not hasattr(local,'s'):local.s=requests.Session()
 for i in range(4):
  try:
   r=local.s.get(url,timeout=20);r.raise_for_status()
   if not h or hashlib.sha1(r.content).hexdigest()!=h:raise ValueError('hash')
   dest.write_bytes(r.content);return
  except Exception as e:
   err=str(e);time.sleep(1+i)
 print('FAIL',rel,err,flush=True);return rel
idx=v['assetIndex']; ip='assets/indexes/'+idx['id']+'.json'
assert not fetch((ip,idx['url'],idx['sha1']))
items=json.loads((cache/ip).read_text())['objects']
tasks={}
for x in items.values():
 h=x['hash'];p=h[:2]+'/'+h;tasks['assets/objects/'+p]=('https://resources.download.minecraft.net/'+p,h)
libs={}
for x in n['libraries']+v['libraries']:
 if 'rules' in x and not any(r['action']=='allow' and r.get('os',{}).get('name','windows')=='windows' for r in x['rules']):continue
 a=x['downloads']['artifact'];p=a['path']
 if 'natives-' in p and not p.endswith('-natives-windows.jar'):continue
 k=x['name'].split(':');key=tuple(k[:2]+k[3:])
 if key in libs:continue
 libs[key]='libraries/'+p
 tasks['libraries/'+p]=(a['url'],a.get('sha1'))
(cache/'classpath.json').write_text(json.dumps(list(libs.values())))
print('Tasks',len(tasks),'libraries',len(libs),flush=True)
with concurrent.futures.ThreadPoolExecutor(16) as pool:
 fails=[]
 for i,a in enumerate(pool.map(fetch,[(p,*u) for p,u in reversed(list(tasks.items()))])):
  if a:fails.append(a)
  if i%250==0:print(i,flush=True)
print('missing',len(fails),flush=True)
sys.exit(bool(fails))
