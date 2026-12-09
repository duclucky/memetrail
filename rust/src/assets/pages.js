import {validateFocus,withFocus,readFocus} from '/assets/focus.mjs';
const list=document.getElementById('history-page-list'),status=document.getElementById('history-page-status'),clear=document.getElementById('clear-page-history');
const key='memetrail.queries.v1',address=/^[1-9A-HJ-NP-Za-km-z]{32,44}$/;
function read(){
 const raw=localStorage.getItem(key);if(!raw)return [];
 if(raw.length>24000)throw Error('History exceeds its local bound.');
 const rows=JSON.parse(raw);if(!Array.isArray(rows))throw Error('Invalid history.');
 return rows.filter(r=>r&&address.test(r.mint)&&address.test(r.pool)&&Number.isSafeInteger(r.end)&&r.end>0&&r.end%3600===0&&Number.isInteger(r.hours)&&r.hours>=1&&r.hours<=24&&typeof r.symbol==='string'&&r.symbol.length<=80&&/^[a-f0-9]{64}$/.test(r.hash)).slice(0,20);
}
function paint(message){
 list.replaceChildren();
 try{
  const rows=read();
  status.textContent=message||(rows.length?rows.length+' lookup references on this device.':'No investigations yet. Find a token to start a trail.');
  for(const row of rows){
   const link=document.createElement('a');link.className='history-entry';
   const q=new URLSearchParams({mint:row.mint,pool:row.pool,endUtc:new Date(row.end*1000).toISOString().slice(0,16),hours:String(row.hours),network:'solana'});
   link.href=withFocus('/stories?'+q+'#report='+row.hash,validateFocus(row.focus,row.mint),row.mint);
   const title=document.createElement('strong');title.textContent=row.symbol+' · '+row.hours+'h';
   const detail=document.createElement('small');detail.textContent=new Date(row.end*1000).toISOString().slice(0,16).replace('T',' ')+' UTC · '+row.mint.slice(0,6)+'…'+row.mint.slice(-4);
   link.append(title,detail);list.append(link);
  }
 }catch{status.textContent='Local history is unavailable. You can still investigate, share and export.';}
}
if(list){
 paint();clear.addEventListener('click',()=>{try{localStorage.removeItem(key);paint('History cleared on this device.');}catch{status.textContent='Browser storage could not be cleared.';}});
 window.addEventListener('storage',e=>{if(e.key===key)paint();});
}

for(const form of document.querySelectorAll('form[action="/compare"]')){
 form.addEventListener('submit',event=>{
  const mint=form.elements.namedItem('mint')?.value;
  const focus=readFocus(location.hash,mint).focus;
  if(!focus)return;
  event.preventDefault();
  const query=new URLSearchParams(new FormData(form));
  location.href=withFocus('/compare?'+query,focus,mint);
 });
}
for(const link of document.querySelectorAll('a[data-keep-focus]')){
 const url=new URL(link.href),mint=url.searchParams.get('mint');
 link.href=withFocus(url.pathname+url.search+url.hash,readFocus(location.hash,mint).focus,mint);
}
