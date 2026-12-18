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
function logout(){
  revision++; key="";names=[];hide();$("account").reset();$("room").reset();$("login").reset();
  for(const id of ["users","rooms","leaders","summary","initial","lobby"])$(id).replaceChildren();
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
  $("mode").value=data.opened?"open":"closed";
  for(const id of ["initial","lobby"]){
    const select=$(id);
    select.replaceChildren(new Option("Aucun espace",""),...data.rooms.map(r=>new Option(r.name,r.name)));
  }
  $("lobby").value=data.lobby||"";
  $("lobby").disabled=!data.opened;
  $("users").replaceChildren(...data.accounts.map(({name,email})=>{
    const row=element("article","");
    row.append(element("b",name));
    if(email)row.append(element("span",email+" · ancien compte"));
    for(const room of data.rooms){
      const label=element("label","");
      const check=document.createElement("input");
      check.type="checkbox";
      check.checked=data.members.some(([user,space])=>user.toLowerCase()===name.toLowerCase() && space.toLowerCase()===room.name.toLowerCase());
      check.disabled=room.leader===name;
      check.onchange=async()=>{
        check.disabled=true;
        if(!await mutate({op:"assign",name,room:room.name,enabled:check.checked})){
          check.checked=!check.checked; check.disabled=false;
        }
      };
      label.append(check,room.name+(room.leader===name?" · chef":""));
      row.append(label);
    }
    row.append(action("Renouveler la clé",()=>{if(confirm("Révoquer la clé de "+name+" et en créer une nouvelle ?"))mutate({op:"rotate_key",name});}),
      action("Supprimer",()=>{if(confirm("Supprimer le compte "+name+" et ses directives ?"))mutate({op:"delete_account",name});},true));
    return row;
  }));
  $("rooms").replaceChildren(...data.rooms.map(({name,leader,online})=>{
    const row=element("article",""),select=document.createElement("select");
    choices(select,leader);select.setAttribute("aria-label","Chef de "+name);
    row.append(element("b",name+" · "+online+" en ligne"),element("span","Chef · "+leader),select,
      action("Transférer",()=>{if(confirm("Confier "+name+" à "+select.value+" ?"))mutate({op:"transfer",name,leader:select.value});}),
      action("Supprimer",()=>{if(confirm("Supprimer "+name+" et ses directives ?"))mutate({op:"delete_room",name});},true));
    return row;
  }));
}
async function mutate(payload){
  const data=await request(payload);if(!data)return;
  if(data.key){$("invite").value=data.key;$("secret").hidden=false;$("copy").textContent="Copier";$("secret").scrollIntoView();}
  if(payload.op==="create_account")$("account").reset();
  if(payload.op==="create_room")$("room").reset();
  await refresh();
  return true;
}
async function initialize(){
  const status=await request({op:"status"});
  if(!status)return;
  $("bootstrap").hidden=!status.setup;
  const fields=$("login").elements;
  fields.key.required=status.setup;
  fields.password.autocomplete=status.setup?"new-password":"current-password";
  $("enter").textContent=status.setup?"Créer le premier administrateur":"Se connecter";
  $("login").hidden=false;
}
$("login").onsubmit=async e=>{
  e.preventDefault();
  const fields=e.target.elements;
  const payload={op:"login",email:fields.email.value,password:fields.password.value};
  if(!$("bootstrap").hidden){payload.op="setup";payload.key=fields.key.value.trim();}
  const data=await request(payload);
  e.target.reset();
  if(!data)return;
  key=data.session;
  $("bootstrap").hidden=true;fields.key.required=false;fields.password.autocomplete="current-password";
  $("enter").textContent="Se connecter";
  await refresh();
};
$("mode").onchange=()=>{$("lobby").disabled=$("mode").value!=="open";};
$("config").onsubmit=e=>{e.preventDefault();mutate({op:"configure",opened:$("mode").value==="open",lobby:$("lobby").value||null});};
$("account").onsubmit=e=>{e.preventDefault();mutate({op:"create_account",name:e.target.elements.namedItem("name").value,room:$("initial").value||null});};
$("room").onsubmit=e=>{e.preventDefault();mutate({op:"create_room",...Object.fromEntries(new FormData(e.target))});};
$("refresh").onclick=refresh;$("logout").onclick=()=>{request({op:"logout"});logout();};$("hide").onclick=hide;
$("copy").onclick=async()=>{try{await navigator.clipboard.writeText($("invite").value);$("copy").textContent="Copié";}catch{$("invite").select();}};
window.addEventListener("pagehide",logout);
initialize();
