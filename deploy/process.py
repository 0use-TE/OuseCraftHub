from pathlib import Path
import json, zipfile, subprocess, hashlib, requests, shutil, os
os.chdir(Path(__file__).resolve().parent)
mc=Path('../minecraft-forge/minecraft-data')
with zipfile.ZipFile('../atm10-8.7/server/neoforge-21.1.268-installer.jar') as z:
 profile=json.loads(z.read('install_profile.json'))
proc=[p for p in profile['processors'] if 'client' in p.get('sides',['client'])]
arts={x['name']:x['downloads']['artifact'] for x in profile["libraries"]}
out=Path('cache/libraries/net/minecraft/client/1.21.1-20240808.144430')
out.mkdir(exist_ok=True,parents=True)
Path('tools').mkdir(exist_ok=True)
vm=json.loads(Path('cache/versions/1.21.1/1.21.1.json').read_bytes())
ma=vm['downloads']['client_mappings']
file=Path('tools/mappings.txt')
if not file.exists():file.write_bytes(requests.get(ma['url'],timeout=60).content)
assert hashlib.sha1(file.read_bytes()).hexdigest()==ma['sha1']
shutil.copyfile(next((mc/'libraries/net/neoforged/neoform/1.21.1-20240808.144430').glob('*-mappings.txt')),'tools/base.txt')
prefix=str(out/'client-1.21.1-20240808.144430')
vals={'{MAPPINGS}':'tools/base.txt','{MOJMAPS}':str(file),'{MERGED_MAPPINGS}':'tools/merged.txt','{MINECRAFT_JAR}':'cache/versions/1.21.1/1.21.1.jar','{MC_SLIM}':'tools/slim.jar','{MC_EXTRA}':prefix+'-extra.jar','{MC_SRG}':prefix+'-srg.jar'}
for p in proc[2:5]:
 cp=[]
 for key in [p['jar']]+p['classpath']:
  a=arts[key];src=mc/'libraries'/a['path'];dst=Path('tools')/src.name
  if src.exists():shutil.copyfile(src,dst)
  else:dst.write_bytes(requests.get(a['url'],timeout=35).content)
  assert hashlib.sha1(dst.read_bytes()).hexdigest()==a['sha1'],key
  cp.append(str(dst))
 main=zipfile.ZipFile(cp[0]).read('META-INF/MANIFEST.MF').decode().split('Main-Class: ')[1].splitlines()[0]
 subprocess.run(['docker','run','--rm','--network','none','--cpus','3','-u',f'{os.getuid()}:{os.getgid()}','-v',f'{Path.cwd()}:/build','-w','/build','eclipse-temurin:21-jdk','java','-Xmx1500m','-cp',':'.join(cp),main]+[vals.get(x,x) for x in p['args']],check=True)
u='libraries/net/neoforged/neoforge/21.1.268/neoforge-21.1.268-universal.jar'
shutil.copyfile(mc/u,Path('cache')/u)
print('OK')
