"use strict";
// This protects the Settings UI from casual access on a shared device.
// Profile encryption and access to the operating system account are independent.
const unlockPreferences=(()=>{
  for(const name of ["contrast-mode","reduce-motion"]){
    const box=$(name);
    box.checked=localStorage.getItem(name)==="1";
    const apply=()=>document.documentElement.classList.toggle(name,box.checked);
    apply();
    box.onchange=()=>{localStorage.setItem(name,box.checked?"1":"0");apply();};
  }
  const id="settings-pin";
  let attempts=0, retryAt=0, pending=false;
  async function digest(pin,salt){
    const key=await crypto.subtle.importKey("raw",new TextEncoder().encode(pin),"PBKDF2",false,["deriveBits"]);
    const bits=await crypto.subtle.deriveBits({name:"PBKDF2",hash:"SHA-256",iterations:600000,salt},key,256);
    return btoa(String.fromCharCode(...new Uint8Array(bits)));
  }
  function entry(area,title){
    const input=field(area,title,"","password");
    input.inputMode="numeric";input.maxLength=12;
    return input;
  }
  function promptPin(setup){
    if(pending)return Promise.resolve(false);
    pending=true;
    const sheet=$("sheet");
    const area=panel("Settings PIN",setup?"Use 6 to 12 digits. This locks the Settings screen only.":"Enter your Settings PIN.");
    const input=entry(area,"PIN"),repeat=setup?entry(area,"Confirm PIN"):null;
    return new Promise(resolve=>{
      let ok=false,closed=false;
      function finish(){
        if(sheet.open)return;
        sheet.removeEventListener("close",finish);
        closed=true;pending=false;
        input.value="";if(repeat)repeat.value="";
        resolve(ok);
      }
      sheet.addEventListener("close",finish);
      const submit=action(setup?"Save":"Unlock settings",async()=>{
        if(Date.now()<retryAt)throw Error(i18n.tr("Too many attempts. Wait a minute."));
        if(!/^[0-9]{6,12}$/.test(input.value))throw Error(i18n.tr("Use 6 to 12 digits."));
        if(setup && repeat.value!==input.value)throw Error(i18n.tr("PINs do not match."));
        const record=setup?null:JSON.parse(localStorage.getItem(id));
        const salt=setup?crypto.getRandomValues(new Uint8Array(16)):new Uint8Array(record.salt);
        const hash=await digest(input.value,salt);
        if(closed||!sheet.open||!area.isConnected)return;
        if(setup)localStorage.setItem(id,JSON.stringify({salt:Array.from(salt),hash}));
        else if(hash!==record.hash){
          input.value="";input.focus();
          if(++attempts>=5){attempts=0;retryAt=Date.now()+60000;}
          throw Error(i18n.tr("Incorrect PIN."));
        }
        attempts=0;ok=true;sheet.close();
      },"primary");
      area.append(submit);
      area.onkeydown=e=>{if(e.key==="Enter"){e.preventDefault();submit.click();}};
      input.focus();
    });
  }
  $(id).onclick=async()=>{
    if(!localStorage.getItem(id)){await promptPin(true);return;}
    if(await promptPin(false) && await ask("Remove Settings PIN?","Remove"))localStorage.removeItem(id);
  };
  function relock(){
    if(page!=="settings"||!localStorage.getItem(id))return;
    if($("sheet").open)$("sheet").close();
    $("settings").hidden=true;
    if(locked){setTimeout(relock,300);return;}
    go("home");
  }
  document.addEventListener("visibilitychange",()=>{if(document.hidden)relock();});
  addEventListener("blur",()=>{if(!document.hasFocus())relock();});
  return ()=>promptPin(false);
})();
