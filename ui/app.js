'use strict';
const {invoke,Channel}=window.__TAURI__.core;
const $=id=>document.getElementById(id);
let ready=false,busy=false;
function error(e){$('message').textContent=String(e);$('failure').hidden=!e}
function action(label,disabled,percent=0){
 $('checkUpdate').disabled=disabled||updating;const b=$('start');b.textContent=label;b.disabled=disabled;
 b.style.setProperty('--p',percent+'%');
}
async function prepare(destination=base,installing=false){
 if(busy)return;
 const prior=ready;
 busy=true;ready=false;error('');
 $('relocate').disabled=true;
 if(installing){
  ++checkId;
  $('choose').hidden=true;$('installing').hidden=false;
  $('destination').textContent=destination;
  $('step').textContent='准备安装';$('pct').textContent='';
  $('progressBar').value=0;
 }
 action('检查环境…',true);
 const progress=new Channel();
 progress.onmessage=({label,current,total})=>{
  const p=total?Math.floor(100*current/total):0;
  if(installing){
   $('step').textContent=label;
   $('pct').textContent=total?p+'%':'';
   $('progressBar').value=p;
  }
  const state=label.startsWith('下载')?'下载中':label.startsWith('安装')?'安装中':'检查环境';
  action(state+(total?'　'+p+'%':'…'),true,p);
 };
 try{
  const path=await invoke('prepare',{base:destination,progress});
  document.querySelector('[data-open=folder]').title=path;
  base=destination;remember(base);
  $('installer').hidden=true;$('home').hidden=false;
  ready=true;action('启动游戏',false);
  if(installing)$('user').focus();
 }catch(e){
  if(installing){
   $('choose').hidden=false;$('installing').hidden=true;
   $('install').textContent='重试';feedback(String(e),false);
   $('space').classList.add('invalid');
   ready=prior;action(prior?'启动游戏':'重试',false);
  }else{error(e);action('重试',false)}
 }
 finally{busy=false;$('relocate').disabled=false}
}
let users=[];
function syncPassword(){
 const saved=$('remember').checked&&users.includes($('user').value.trim());
 $('pass').placeholder=saved?'已保存密码':'密码';
 $('pass').required=!saved;
}
function selectUser(name){
 $('user').value=name;
 $('pass').value='';
 $('remember').checked=true;
 reveal(false);syncPassword();
 if($('accounts').open)$('accounts').close();
 if(ready)error('');
 if(!$('home').hidden)(name&&ready?$('start'):$('user')).focus();
}
async function forget(name){
 await invoke('forget_user',{user:name});
 users=users.filter(n=>n!==name);
 syncPassword();
}
function renderUsers(){
 const list=$('accountList');
 list.replaceChildren();
 for(const name of users){
  const row=document.createElement('div'),pick=document.createElement('button'),remove=document.createElement('button');
  row.className='userRow';
  pick.textContent=name;pick.title=name;
  pick.setAttribute('aria-pressed',String(name===$('user').value.trim()));
  pick.onclick=()=>selectUser(name);
  remove.textContent='移除';remove.title='仅删除本机保存的账号';
  remove.onblur=()=>{remove.textContent='移除'};
  remove.onclick=async()=>{
   if(remove.textContent==='移除'){remove.textContent='确认移除';return}
   const current=$('user').value.trim()===name;
   $('accounts').close();$('switchUser').disabled=$('remember').disabled=true;
   try{await forget(name);if(current)selectUser(users[0]||'')}
   catch(e){error(e)}
   finally{$('switchUser').disabled=$('remember').disabled=false}
  };
  row.append(pick,remove);list.append(row);
 }
}
$('switchUser').onclick=()=>{renderUsers();$('accounts').showModal()};
$('closeAccounts').onclick=()=>$('accounts').close();
$('addUser').onclick=()=>selectUser('');
$('user').oninput=()=>{$('pass').value='';reveal(false);syncPassword()};
$('remember').onchange=async()=>{
 const name=$('user').value.trim();
 if(!$('remember').checked&&users.includes(name)){
  $('switchUser').disabled=$('remember').disabled=true;
  try{await forget(name)}
  catch(e){$('remember').checked=true;error(e)}
  finally{$('switchUser').disabled=$('remember').disabled=false}
 }
 syncPassword();
};
function reveal(show){
 $('pass').type=show?'text':'password';
 $('reveal').setAttribute('aria-label',show?'隐藏密码':'显示密码');
 $('reveal').setAttribute('aria-pressed',String(show));
}
$('reveal').onclick=()=>reveal($('pass').type==='password');
for(const el of document.querySelectorAll('[data-open]'))el.onclick=()=>{
 hideMenu();invoke('open',{kind:el.dataset.open}).catch(error);
};
$('start').onclick=e=>{if(!ready){e.preventDefault();prepare()}};
$('login').onsubmit=async e=>{
 e.preventDefault();if(!ready||busy||updating||$('remember').disabled)return;
 busy=true;error('');action('登录中…',true);
 const progress=new Channel();
 const user=$('user').value.trim(),remember=$('remember').checked;
 for(const id of ['user','pass','remember','switchUser'])$(id).disabled=true;
 progress.onmessage=status=>{
  if(status==='saved'){users=[user,...users.filter(n=>n!==user)];syncPassword()}
  else if(status==='unsaved')error('账号未能保存，下次需重新输入密码');
  else action('游戏运行中',true);
 };
 const task=invoke('play',{user,password:$('pass').value,remember,progress});
 $('pass').value='';reveal(false);
 try{await task}catch(e){error(e)}
 finally{for(const id of ['user','pass','remember','switchUser'])$(id).disabled=false;busy=false;syncPassword();action('启动游戏',false)}
};
function closeSettings(){
 $('prefs').hidden=true;$('home').hidden=false;$('settings').focus();
}
async function readSettings(reset){
 $('warning').textContent='';
 $('save').disabled=true;
 try{
  const data=await invoke('preferences',{reset});
  for(const key of ['host','port','memory'])$(key).value=data[key];
  for(const key of ['join','fullscreen'])$(key).checked=data[key];
  $('save').disabled=false;
 }catch(e){$('warning').textContent=String(e)}
}
$('settings').onclick=async()=>{
 reveal(false);
 $('home').hidden=true;$('prefs').hidden=false;
 await readSettings(false);
};
$('back').onclick=closeSettings;
$('reset').onclick=()=>readSettings(true);
document.addEventListener('keydown',e=>{if(e.key==='Escape'&&!$('prefs').hidden)closeSettings()});
$('options').onsubmit=async e=>{
 e.preventDefault();
 const settings={host:$('host').value.trim(),port:Number($('port').value),memory:Number($('memory').value),join:$('join').checked,fullscreen:$('fullscreen').checked};
 $('save').disabled=true;
 try{
  await invoke('save_preferences',{settings});
  closeSettings();error('');
 }catch(e){$('warning').textContent=String(e)}
 finally{$('save').disabled=false}
};


let base='',exeDir='',legacy=false,checkId=0;
function remember(dir){
 try{localStorage.setItem('installed:'+exeDir,dir)}catch{}
}
function feedback(text,invalid=false){
 $('space').textContent=text;$('space').classList.toggle('invalid',invalid);
 $('install').disabled=invalid;
}
async function capacity(){
 const current=++checkId;
 const value=$('path').value.trim();
 $('install').disabled=true;
 try{
  const bytes=await invoke('capacity',{path:value});
  if(current!==checkId)return;
  const size=bytes===null?'':(' · 可用 '+(bytes/1073741824).toFixed(1)+' GB');
  feedback('建议预留 3 GB'+size+'\n'+(legacy?'可复用旧版资源，原文件保留':'游戏将安装在此目录下的 .minecraft 文件夹'));
 }catch(e){if(current===checkId)feedback(String(e),true)}
}
function choose(path){
 $('home').hidden=true;$('installer').hidden=false;
 $('choose').hidden=false;$('installing').hidden=true;
 $('cancelInstall').hidden=!base;
 $('path').value=path;$('path').title=path;
 $('install').textContent=base?'安装并切换':'开始安装';
 capacity();
}
$('path').oninput=()=>{$('path').title=$('path').value;capacity()};
$('beside').onclick=()=>choose(exeDir);
$('browse').onclick=async()=>{
 try{
  const path=await invoke('browse',{path:$('path').value});
  if(path)choose(path);
 }catch(e){feedback(String(e),true)}
};
$('cancelInstall').onclick=()=>{
 $('installer').hidden=true;$('home').hidden=false;
};
$('choose').onsubmit=e=>{e.preventDefault();if(!busy&&!$('install').disabled)prepare($('path').value.trim(),true)};
$('relocate').onclick=()=>{
 $('tools').hidePopover();
 if(busy)return;
 $('pass').value='';reveal(false);choose(base||exeDir);
};
async function boot(){
 try{users=await invoke('saved_users');selectUser(users[0]||'')}
 catch{invoke('frontend_error',{stage:'account'}).catch(()=>{})}
 try{
  let info=await invoke('location',{saved:null});
  exeDir=info.beside;legacy=info.legacy;
  let saved;try{saved=localStorage.getItem('installed:'+exeDir)}catch{}
  if(!info.installed&&saved)info=await invoke('location',{saved});
  if(info.installed){
   base=info.base;$('checking').hidden=true;$('home').hidden=false;await update(false);
  }else if(!await update(false)){$('checking').hidden=true;choose(info.base);}
 }catch(e){$('checking').hidden=true;$('installer').hidden=false;feedback(String(e),true)}
}


const logs=$('logs');
let updating=false;
function hideMenu(){if($('tools').matches(':popover-open'))$('tools').hidePopover()}
async function readLog(){
 const view=await invoke('diagnostic_view');
 $('logText').textContent=view.text;
 $('logText').scrollTop=$('logText').scrollHeight;
 $('logFolder').title=view.folder;
 $('version').textContent='v'+view.version;
}
async function showLog(){
 hideMenu();$('result').textContent='';
 if(!logs.open)logs.showModal();
 try{await readLog()}catch(e){$('result').textContent=String(e)}
}
document.querySelectorAll('[data-log]').forEach(b=>b.onclick=showLog);
$('dismiss').onclick=()=>logs.close();
$('logFolder').onclick=()=>invoke('open_logs').catch(e=>$('result').textContent=String(e));
$('export').onclick=async()=>{
 try{if(await invoke('export_logs'))$('result').textContent='已保存'}catch(e){$('result').textContent='保存失败'}
};
let resetUpdate;
async function update(manual){
 if(updating||busy)return false;
 updating=true;
 clearTimeout(resetUpdate);
 const home=!$('home').hidden;
 const button=$('checkUpdate');
 const text=t=>{(home?button:$('checking')).textContent=t};
 const progress=new Channel();
 progress.onmessage=text;
 let failed=false;
 if(home){
  action('检查更新…',true);
  $('relocate').disabled=true;
  $('settings').disabled=true;
 }
 text('检查更新…');
 try{
  if(await invoke('check_update',{progress})){text('正在重启…');return true}
 }catch(e){failed=true}
 finally{updating=false}
 if(home){
  text('检查游戏…');
  await prepare(base,false);
  $('settings').disabled=false;
  if(failed&&manual&&ready)error('启动器更新失败，请查看日志');
  text(failed||!ready?'重新检查':'已是最新');
  resetUpdate=setTimeout(()=>button.textContent='检查更新',3500);
 }
 return false;
}
$('checkUpdate').onclick=()=>update(true);
window.addEventListener('error',()=>invoke('frontend_error',{stage:'UI'}).catch(()=>{}));
async function initialize(){

 await boot();
}
initialize();
