"use strict";
const $=id=>document.getElementById(id);
let key="",names=[],revision=0;
function element(tag,text){
  const node=document.createElement(tag);node.textContent=text;return node;
}
function action(text,fn,danger=false){
  const b=element("button",text);b.type="button";b.onclick=fn;
  if(danger)b.className="danger";
  return b;
}
function hide(){ $("secret").hidden=true;$("invite").value=""; }
function cancel(){ $("account").reset();$("account").elements.namedItem("name").readOnly=false;$("cancel").hidden=true;$("account-submit").textContent="Créer un compte"; }
function logout(){
  revision++; key="";names=[];hide();cancel();$("room").reset();$("login").reset();
  for(const id of ["users","rooms","leaders","summary"])$(id).replaceChildren();
  $("dashboard").hidden=$("logout").hidden=true;$("gate").hidden=false;$("error").textContent="";
}
function choices(select,selected){
  select.replaceChildren(...names.map(name=>new Option(name,name,false,name===selected)));
}
async function request(payload){
  const epoch=revision;
  $("error").textContent="";
  try{
    const res=await fetch("admin/api",{method:"POST",cache:"no-store",credentials:"omit",redirect:"error",headers:{"Content-Type":"application/json","Authorization":"Bearer "+key},body:JSON.stringify(payload)});
    const data=await res.json();
    if(epoch!==revision)return;
    if(!res.ok){
      if(res.status===401)logout();
      throw new Error(data.error||"Opération refusée");
    }
    return data;
  }catch(e){$("error").textContent=e.message;}
}
async function refresh(){
  const data=await request({op:"list"});if(!data)return;
  $("gate").hidden=true;$("dashboard").hidden=$("logout").hidden=false;
  $("summary").textContent="MIRA "+data.version+"   /   "+data.accounts.length+" COMPTES   /   "+data.rooms.length+" ESPACES";
  names=data.accounts.map(a=>a.name);choices($("leaders"),$("leaders").value);
  $("users").replaceChildren(...data.accounts.map(({name,email})=>{
    const row=element("article","");
    row.append(element("b",name),element("span",email||"Ancien compte par clé"),
      action("Réinitialiser",()=>{
        cancel();const f=$("account").elements;
        f.namedItem("name").value=name;f.namedItem("name").readOnly=true;f.email.value=email||"";
        $("cancel").hidden=false;$("account-submit").textContent="Remplacer les identifiants";f.password.focus();
      }),action("Supprimer",()=>{if(confirm("Supprimer le compte "+name+" et ses directives ?"))mutate({op:"delete_account",name});},true));
    return row;
  }));
  $("rooms").replaceChildren(...data.rooms.map(({name,leader,online})=>{
    const row=element("article",""),select=document.createElement("select");
    choices(select,leader);select.setAttribute("aria-label","Chef de "+name);
    row.append(element("b",name+" · "+online+" en ligne"),element("span","Chef · "+leader),select,
      action("Transférer",()=>{if(confirm("Confier "+name+" à "+select.value+" ?"))mutate({op:"transfer",name,leader:select.value});}),
      document.createElement("br"),action("Renouveler l’invitation",()=>{if(confirm("Invalider le code actuel et déconnecter les joueurs de "+name+" ?"))mutate({op:"rotate_invite",name});}),
      action("Supprimer",()=>{if(confirm("Supprimer "+name+" et ses directives ?"))mutate({op:"delete_room",name});},true));
    return row;
  }));
}
async function mutate(payload){
  const data=await request(payload);if(!data)return;
  if(data.invite){$("invite").value=data.invite;$("secret").hidden=false;$("copy").textContent="Copier";$("secret").scrollIntoView();}
  if(payload.op.endsWith("account"))cancel();
  if(payload.op==="create_room")$("room").reset();
  await refresh();
}
$("login").onsubmit=e=>{e.preventDefault();key=e.target.elements.key.value.trim();e.target.reset();refresh();};
$("account").onsubmit=e=>{e.preventDefault();const reset=!$("cancel").hidden;
  if(!reset||confirm("Remplacer le mot de passe et révoquer les accès existants ?"))mutate({op:reset?"reset_account":"create_account",...Object.fromEntries(new FormData(e.target))});};
$("room").onsubmit=e=>{e.preventDefault();mutate({op:"create_room",...Object.fromEntries(new FormData(e.target))});};
$("refresh").onclick=refresh;$("logout").onclick=logout;$("cancel").onclick=cancel;$("hide").onclick=hide;
$("copy").onclick=async()=>{try{await navigator.clipboard.writeText($("invite").value);$("copy").textContent="Copié";}catch{$("invite").select();}};
window.addEventListener("pagehide",logout);
