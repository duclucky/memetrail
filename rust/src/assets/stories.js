const form=document.querySelector(".story-search");
form?.addEventListener("submit",()=>{
  if(!form.checkValidity())return;
  form.setAttribute("aria-busy","true");
  const status=form.querySelector("[data-story-loading]");
  if(status)status.textContent="Reading the selected CoinGecko history window. This can take a few seconds…";
  const button=form.querySelector('button[type="submit"]');
  if(button){button.disabled=true;button.textContent="Reading history…";}
});
window.addEventListener("pageshow",()=>{
  form?.removeAttribute("aria-busy");
  const button=form?.querySelector('button[type="submit"]');
  if(button){button.disabled=false;button.textContent="Read the story →";}
  const status=form?.querySelector("[data-story-loading]");if(status)status.textContent="";
});
const controls=document.querySelector("[data-story-controls]");
if(controls){
  controls.hidden=false;
  const slider=controls.querySelector('input[type="range"]');
  const play=controls.querySelector("[data-story-play]");
  const output=controls.querySelector("[data-story-time]");
  const empty=document.querySelector("[data-story-empty]");
  const candles=[...document.querySelectorAll("[data-story-candle]")];
  const facts=[...document.querySelectorAll("[data-story-fact]")];
  const rows=[...document.querySelectorAll("[data-story-row]")];
  const formatter=new Intl.DateTimeFormat("en-GB",{timeZone:"UTC",day:"2-digit",month:"short",hour:"2-digit",minute:"2-digit",hourCycle:"h23"});
  let timer=null;
  const filter=document.querySelector("[data-story-filter]");
  document.querySelector("[data-story-controls-extra]")?.removeAttribute("hidden");
  function render(){
    const at=Number(slider.value);
    for(const c of candles)c.classList.toggle("is-future",Number(c.dataset.at)>at);
    for(const row of rows)row.hidden=Number(row.dataset.at)>at;
    let count=0;
    for(const fact of facts){fact.hidden=Number(fact.dataset.at)>at||(filter&&filter.value!=="all"&&fact.dataset.kind!==filter.value);if(!fact.hidden)count++;}
    empty.hidden=count>0;
    output.textContent=formatter.format(new Date(at*1000))+" UTC";
    slider.setAttribute("aria-valuetext",output.textContent);
  }
  function stop(){
    if(timer!==null){clearInterval(timer);timer=null;}
    play.textContent="Play window";play.setAttribute("aria-pressed","false");
  }
  filter?.addEventListener("change",()=>{stop();render();});
  slider.addEventListener("input",()=>{stop();render();});
  play.addEventListener("click",()=>{
    if(timer!==null){stop();return;}
    if(Number(slider.value)>=Number(slider.max))slider.value=slider.min;
    play.textContent="Pause";play.setAttribute("aria-pressed","true");render();
    timer=setInterval(()=>{
      slider.value=String(Math.min(Number(slider.max),Number(slider.value)+3600));
      render();if(Number(slider.value)>=Number(slider.max))stop();
    },matchMedia("(prefers-reduced-motion: reduce)").matches?1800:800);
  });
  for(const jump of document.querySelectorAll("[data-story-seek]"))jump.addEventListener("click",()=>{
    stop();slider.value=String(Math.min(Number(slider.max),Math.ceil(Number(jump.dataset.storySeek)/3600)*3600));
    render();slider.focus({preventScroll:true});
    document.querySelector(".story-plot")?.scrollIntoView({behavior:"instant",block:"center"});
  });
  document.addEventListener("visibilitychange",()=>{if(document.hidden)stop();});
  window.addEventListener("pagehide",stop);
  render();
}

// Store only bounded lookup references on this device. Provider observations stay out of storage.
const historyPanel=document.querySelector("[data-story-history]");
const historyList=document.querySelector("[data-story-history-list]");
const historyStatus=document.querySelector("[data-story-history-status]");
const storageKey="memetrail.queries.v1";
const pubkey=/^[1-9A-HJ-NP-Za-km-z]{32,44}$/;
function validEntry(row){
  return row&&typeof row==="object"&&pubkey.test(row.mint)&&pubkey.test(row.pool)&&
    Number.isSafeInteger(row.end)&&row.end>0&&row.end%3600===0&&
    Number.isInteger(row.hours)&&row.hours>=1&&row.hours<=24&&
    typeof row.hash==="string"&&/^[a-f0-9]{64}$/.test(row.hash)&&
    typeof row.symbol==="string"&&row.symbol.length<=80;
}
function entryPath(row,fragment=true){
  const params=new URLSearchParams({mint:row.mint,pool:row.pool,
    endUtc:new Date(row.end*1000).toISOString().slice(0,16),hours:String(row.hours),network:"solana"});
  return "/stories?"+params+(fragment?"#report="+row.hash:"");
}
function readHistory(){
  const raw=localStorage.getItem(storageKey);
  if(!raw)return [];
  if(raw.length>24000)throw new Error("Invalid local history");
  const rows=JSON.parse(raw);
  if(!Array.isArray(rows))throw new Error("Invalid local history");
  return rows.filter(validEntry).slice(0,20);
}
function paintHistory(rows){
  historyList?.replaceChildren();
  for(const row of rows){
    const li=document.createElement("li"),a=document.createElement("a");
    a.href=entryPath(row);
    a.textContent=row.symbol+" · "+row.hours+"h · "+new Date(row.end*1000).toISOString().slice(0,16).replace("T"," ")+" UTC";
    const identity=document.createElement("span");
    identity.textContent=row.mint.slice(0,6)+"…"+row.mint.slice(-4);
    li.append(a,identity);historyList?.append(li);
  }
  if(historyStatus)historyStatus.textContent=rows.length?"Stored in this browser only.":"No saved lookups on this device.";
}
const result=document.querySelector("[data-story-result]");
let current=null;
if(result){
  current={mint:result.dataset.storyMint,pool:result.dataset.storyPool,
    symbol:result.dataset.storySymbol,end:Number(result.dataset.storyEnd),
    hours:Number(result.dataset.storyHours),hash:result.dataset.storyHash};
  if(!validEntry(current))current=null;
}
if(historyPanel){
  historyPanel.hidden=false;
  try{
    let rows=readHistory();
    if(current){
      const path=entryPath(current,false);
      rows=[current,...rows.filter(row=>entryPath(row,false)!==path)].slice(0,20);
      localStorage.setItem(storageKey,JSON.stringify(rows));
    }
    paintHistory(rows);
  }catch{
    if(historyStatus)historyStatus.textContent="Local history is unavailable in this browser. You can still read, share and download reports.";
  }
  historyPanel.querySelector("[data-story-history-clear]")?.addEventListener("click",()=>{
    try{localStorage.removeItem(storageKey);paintHistory([]);}
    catch{if(historyStatus)historyStatus.textContent="The browser did not allow clearing local history.";}
  });
}
if(current){
  function updateSharedHash(){
    const sharedHash=new URLSearchParams(location.hash.slice(1)).get("report");
    const changed=document.querySelector("[data-story-changed]");
    if(changed)changed.hidden=!(sharedHash&&/^[a-f0-9]{64}$/.test(sharedHash)&&sharedHash!==current.hash);
  }
  updateSharedHash();
  window.addEventListener("hashchange",updateSharedHash);
  const share=document.querySelector("[data-story-share]");
  if(share){
    share.hidden=false;
    share.addEventListener("click",async()=>{
      const link=new URL(entryPath(current),location.origin).href;
      const status=document.querySelector("[data-story-share-status]");
      try{
        if(!navigator.clipboard?.writeText)throw new Error("Clipboard unavailable");
        await navigator.clipboard.writeText(link);
        if(status)status.textContent="Lookup link copied. Opening it fetches the source again; observations may change.";
      }catch{
        const input=document.querySelector("[data-story-share-link]");
        if(input){input.closest("label").hidden=false;input.value=link;input.focus();input.select();}
        if(status)status.textContent="Select and copy the lookup link below. It is not a frozen snapshot.";
      }
    });
  }
}


const selectedPool=form?.querySelector("[data-story-selected-pool]");
form?.querySelector("#story-mint")?.addEventListener("input",()=>{
 if(selectedPool&&form.querySelector("#story-mint").value!==form.dataset.originalMint)selectedPool.value="";
});
