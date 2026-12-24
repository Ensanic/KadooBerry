'use strict';
const el=id=>document.getElementById(id);
const fa=navigator.language.startsWith('fa');
document.documentElement.dir=fa?'rtl':'ltr';
document.documentElement.lang=fa?'fa':'en';
const tr=(a,b)=>fa?b:a;
el('pair').textContent=tr('Link desktop','اتصال به دسکتاپ');
el('forget').textContent=tr('Unlink','لغو پیوند');
el('refresh').textContent=tr('Refresh','به‌روزرسانی');
el('hint').textContent=tr('Paste the pairing code from Settings → Browser & local control.','کد پیوند را از تنظیمات ← مرورگر و کنترل محلی وارد کنید.');
let code='',busy=false;
const valid=s=>/^[1-9][0-9]{3,4}:[a-f0-9]{64}$/.test(s)&&Number(s.split(':')[0])<=65535;
const labels={'Connected':'متصل','Disconnected':'قطع','Paused':'مکث','Reconnecting':'اتصال مجدد','Connection failed':'اتصال ناموفق'};
async function run(command){
  if(busy||!valid(code))return;
  busy=true;
  const [port,token]=code.split(':');
  const buttons=document.querySelectorAll('button');
  buttons.forEach(b=>b.disabled=true);
  try{
    const response=await fetch('http://127.0.0.1:'+port+'/v1/'+command,{
      method:'POST',headers:{Authorization:'Bearer '+token},cache:'no-store',redirect:'error',
      credentials:'omit',referrerPolicy:'no-referrer',signal:AbortSignal.timeout(10000)
    });
    if(!response.ok)throw Error();
    const {phase,blocked}=await response.json();
    if(!Object.hasOwn(labels,phase))throw Error();
    await chrome.storage.session.set({code});
    el('code').value='';
    el('status').textContent=blocked?tr('Traffic blocked','ترافیک مسدود است'):fa?labels[phase]:phase;
    const live=blocked||['Connected','Paused','Reconnecting'].includes(phase);
    el('power').textContent=live?tr('Disconnect','قطع اتصال'):tr('Connect','اتصال');
    el('power').onclick=()=>run(live?'disconnect':'connect');
    el('pause').hidden=blocked||!['Connected','Paused'].includes(phase);
    el('pause').textContent=phase==='Paused'?tr('Resume','ادامه'):tr('Pause','مکث');
    el('pause').onclick=()=>run(phase==='Paused'?'resume':'pause');
    el('controls').hidden=el('forget').hidden=false;
    el('pairing').hidden=true;
  }catch{
    await chrome.storage.session.remove('code');
    el('controls').hidden=el('forget').hidden=true;
    el('pairing').hidden=false;
    el('status').textContent=tr('Check desktop status and pair again.','وضعیت دسکتاپ را بررسی و دوباره پیوند ایجاد کنید.');
    code='';
  }finally{busy=false;buttons.forEach(b=>b.disabled=false);}
}
el('pairing').onsubmit=e=>{
  e.preventDefault();code=el('code').value.trim();
  if(valid(code))run('status');
  else el('status').textContent=tr('Invalid pairing code','کد پیوند نامعتبر است');
};
el('forget').onclick=async()=>{await chrome.storage.session.remove('code');window.close();};
el('refresh').onclick=()=>run('status');
chrome.storage.session.get('code').then(saved=>{if(valid(saved.code||'')){code=saved.code;run('status');}});
