import {validateFocus,readFocus,aroundWindow,withFocus,sourcePath,originMatches,focusStatus} from '/assets/focus.mjs';
// Owner's Stitch design with real server observations; no fixture responses.
const $ = id => document.getElementById(id);
const boot = JSON.parse($('memetrail-bootstrap').textContent);
document.body.dataset.page=boot.view==='discovery'?'discover':boot.view==='compare'?'compare':'investigate';
document.body.dataset.landingMode=boot.view==='discovery'?'results':boot.error?'error':'home';
const story = boot.view === 'story' ? boot.report?.story : null;
const report = story ? boot.report : null;
const comparison = boot.view === 'compare' ? boot.report : null;
const esc = value => String(value ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const short = value => value ? value.slice(0,6)+'…'+value.slice(-4) : 'Unknown';
const stamp = value => new Date(value*1000).toISOString().slice(0,16).replace('T',' ')+' UTC';
const hm = value => new Date(value*1000).toISOString().slice(11,16);
const money = value => value == null || !Number.isFinite(Number(value)) ? 'Unavailable' : '$'+Number(value).toLocaleString('en-US',{notation:Number(value)>=10000?'compact':'standard',maximumSignificantDigits:5});
const percent = value => value == null ? 'Unavailable' : Number(value).toLocaleString('en-US',{maximumFractionDigits:2,notation:Math.abs(Number(value))>=10000?'compact':'standard'})+'%';
const paramsFor = s => new URLSearchParams({mint:s.mint,pool:s.pool,endUtc:new Date(s.endsAt*1000).toISOString().slice(0,16),hours:String((s.endsAt-s.startsAt)/3600),network:'solana'});
const storyPath = s => '/stories?'+paramsFor(s);
const storyLink = (s,reference=focus) => withFocus(storyPath(s)+'#report='+s.reportHash,reference,s.mint);
const labels = {price_move:'Price move',volume_spike:'Volume spike',large_observed_trade:'Reported large swap'};
const shapes = {price_move:'◆',volume_spike:'▲',large_observed_trade:'●'};
const colors = {price_move:'#7BD0FF',volume_spike:'#F59E0B',large_observed_trade:'#5EEAD4'};
const statuses = {source_math_checked:'Calculation checked · source observations',context_checked:'Transaction context checked',context_mismatch:'Context mismatch · inspect fields',unavailable:'Verification unavailable'};
const state = {cursor:story?.coverage.expectedHours||1,filter:'all',mode:'candle',scale:'linear',selected:null,checks:new Map(),timer:null};
const events = story ? report.eventIndex.map(e=>({...story.facts[e.factIndex],id:e.eventId,idx:Math.floor(((story.facts[e.factIndex].bucketStart ?? e.at)-story.startsAt)/3600)})) : [];
const candleMap = new Map(story?.candles.map(c=>[c.at,c])||[]);
const focusMint=story?.mint||comparison?.mint||boot.query.mint;
const initialFocus=readFocus(location.hash,focusMint);
let focus=initialFocus.focus;
let activeOverlay = null, returnFocus = null;
let pickerCatalog=comparison?.catalog||null, catalogAbort=null;
const badge = (text, cls='unverified') => '<span class="badge badge-'+cls+'">'+esc(text)+'</span>';
const definitions = pairs => '<dl class="exact-grid">'+pairs.map(([k,v])=>'<dt>'+esc(k)+'</dt><dd>'+esc(v)+'</dd>').join('')+'</dl>';
function banner(message, error=false) {
 const el=$('status-banner');el.classList.remove('hidden');el.textContent=message;el.setAttribute('role',error?'alert':'status');
}
function setView(view) {
 document.body.dataset.view=view;
 stop();
 for(const name of ['landing','workspace','compare']) $('view-'+name).classList.toggle('hidden',name!==view);
 const active=view==='workspace'?'investigate':view==='compare'?'compare':document.body.dataset.page;
 for(const link of document.querySelectorAll('.site-header [data-nav]')){
  if(link.dataset.nav===active)link.setAttribute('aria-current','page');else link.removeAttribute('aria-current');
 }
 $('btn-share').disabled=!story;$('btn-export').disabled=!story;if(view==='workspace'&&story)renderChart();if(view==='compare'&&comparison)renderComparison();
}
function openOverlay(id) {
 if(activeOverlay) closeOverlay(false);
 returnFocus=document.activeElement;activeOverlay=$(id);
 $('app-main').inert=true;document.querySelector('.site-header').inert=true;
 activeOverlay.classList.add('open');document.body.style.overflow='hidden';
 (activeOverlay.querySelector('button,input,a')||activeOverlay).focus();
}
function closeOverlay(restore=true) {
 if(!activeOverlay)return;
 catalogAbort?.abort();catalogAbort=null;
 activeOverlay.classList.remove('open');activeOverlay=null;
 $('app-main').inert=false;document.querySelector('.site-header').inert=false;document.body.style.overflow='';
 if(restore){if(returnFocus?.isConnected)returnFocus.focus();else if(state.selected)document.querySelector('#event-list [data-event="'+state.selected+'"]')?.focus();}
}
document.addEventListener('keydown',e=>{
 if(!activeOverlay)return;
 if(e.key==='Escape'){e.preventDefault();closeOverlay();}
 if(e.key==='Tab'){
  const nodes=[...activeOverlay.querySelectorAll('button:not(:disabled),a[href],input:not(:disabled),select:not(:disabled),summary,[tabindex="0"]')].filter(el=>el.getClientRects().length);
  const first=nodes[0],last=nodes.at(-1);
  if(!first){e.preventDefault();activeOverlay.focus();}
  else if(e.shiftKey&&(document.activeElement===first||document.activeElement===activeOverlay)){e.preventDefault();last.focus();}
  else if(!e.shiftKey&&document.activeElement===last){e.preventDefault();first.focus();}
 }
});
for(const id of ['evidence-backdrop','modal-backdrop']) $(id).addEventListener('click',e=>{if(e.target===$(id))closeOverlay();});
$('ev-close').onclick=()=>closeOverlay();$('modal-close').onclick=()=>closeOverlay();
function modal(title,html){$('modal-title').textContent=title;$('modal-body').innerHTML=html;openOverlay('modal-backdrop');}
const storageKey='memetrail.queries.v1', pubkey=/^[1-9A-HJ-NP-Za-km-z]{32,44}$/;
let storageIssue=false;
function valid(row){return row&&pubkey.test(row.mint)&&pubkey.test(row.pool)&&Number.isSafeInteger(row.end)&&row.end>0&&row.end%3600===0&&Number.isInteger(row.hours)&&row.hours>=1&&row.hours<=24&&typeof row.symbol==='string'&&row.symbol.length<=80&&/^[a-f0-9]{64}$/.test(row.hash);}
function historyRead(){
 try{const raw=localStorage.getItem(storageKey);if(!raw)return [];if(raw.length>24000)throw Error();const rows=JSON.parse(raw);if(!Array.isArray(rows))throw Error();return rows.filter(valid).slice(0,20).map(row=>({mint:row.mint,pool:row.pool,symbol:row.symbol,end:row.end,hours:row.hours,hash:row.hash,...(validateFocus(row.focus,row.mint)?{focus:validateFocus(row.focus,row.mint)}:{})}));}
 catch{storageIssue=true;return [];}
}
function historyMarkup(rows){return rows.length?rows.map(row=>{
 const s={mint:row.mint,pool:row.pool,endsAt:row.end,startsAt:row.end-row.hours*3600,reportHash:row.hash};
 return '<a class="event-card" href="'+esc(storyLink(s,validateFocus(row.focus,row.mint)))+'"><strong>'+esc(row.symbol)+' · '+row.hours+'h</strong><br><span class="mono text-muted">'+esc(short(row.mint))+' · '+esc(stamp(row.end))+'</span></a>';
}).join(''):'<p class="text-muted">No recent lookups on this device.</p>';}
function paintHistory(){
 const rows=historyRead();$('history-count').textContent=rows.length;$('landing-history-list').innerHTML=historyMarkup(rows);
 $('history-status').textContent=storageIssue?'Local history is unavailable. You can still investigate, share and export.':'Only lookup references are stored on this device. No raw market observations.';
}
function saveCurrentHistory(){if(story){
 try{
  const row={mint:story.mint,pool:story.pool,symbol:report.symbol||'Token',end:story.endsAt,hours:story.coverage.expectedHours,hash:story.reportHash,...(focus?{focus}: {})};
  const rows=historyRead();if(valid(row))localStorage.setItem(storageKey,JSON.stringify([row,...rows.filter(r=>r.mint!==row.mint||r.pool!==row.pool||r.end!==row.end||r.hours!==row.hours)].slice(0,20)));
 }catch{storageIssue=true;}
}}
saveCurrentHistory();
paintHistory();
$('landing-clear-history').onclick=()=>{try{localStorage.removeItem(storageKey);storageIssue=false;}catch{storageIssue=true;}paintHistory();};
$('btn-history').onclick=()=>{modal('Recent lookups · this device',historyMarkup(historyRead())+'<p class="text-muted">'+(storageIssue?'Browser storage is unavailable.':'Lookup links refetch observations; they are not frozen snapshots.')+'</p><button class="btn" id="modal-clear-history">Clear history</button>');$('modal-clear-history').onclick=()=>{$('landing-clear-history').click();closeOverlay();};};
const form=$('landing-form');
$('landing-mint').value=boot.query.mint||'';$('landing-pool').value=boot.query.pool||'';
$('landing-end').value=boot.query.endUtc||new Date(Math.floor(Date.now()/3600000)*3600000).toISOString().slice(0,16);
const hours=boot.query.hours||24;if(!$('landing-hours').querySelector('option[value="'+hours+'"]'))$('landing-hours').add(new Option(hours+'h',hours));$('landing-hours').value=hours;
$('landing-mint').addEventListener('input',()=>{
 if($('landing-mint').value!==boot.query.mint)$('landing-pool').value='';
 if($('landing-mint').hasAttribute('aria-invalid')&&pubkey.test($('landing-mint').value.trim())){
  $('landing-mint').removeAttribute('aria-invalid');$('landing-mint-error').textContent='';$('landing-mint-error').classList.add('hidden');
 }
});
form.addEventListener('submit',e=>{
 const mint=$('landing-mint').value.trim();$('landing-mint').value=mint;
 if(!pubkey.test(mint)){e.preventDefault();$('landing-mint-error').textContent='Enter a valid Base58 Solana mint address.';$('landing-mint-error').classList.remove('hidden');$('landing-mint').setAttribute('aria-invalid','true');$('landing-mint').focus();return;}
 form.setAttribute('aria-busy','true');form.querySelector('[type=submit]').disabled=true;banner('Reading the selected closed UTC window from CoinGecko…');
});
window.addEventListener('pageshow',()=>{form.removeAttribute('aria-busy');form.querySelector('[type=submit]').disabled=false;});

function setNavigationHref(key,href){
 for(const link of document.querySelectorAll('.site-header [data-nav="'+key+'"]'))link.href=href;
}
function syncNavigation(){
 if(story){
  const q=paramsFor(story);q.delete('pool');
  setNavigationHref('compare',withFocus('/compare?'+q,focus,story.mint));
  setNavigationHref('investigate',storyLink(story,focus));
 }else if(comparison){
  const available=comparison.rows.find(r=>r.story)?.story;
  if(available)setNavigationHref('investigate',storyLink(available,focus));
  setNavigationHref('compare',withFocus(location.pathname+location.search+location.hash,focus,comparison.mint));
 }
}

function lookup(){closeOverlay(false);setView('landing');$('landing-mint').focus();}
$('btn-change-mint').onclick=()=>{location.href='/stories';};
for(const btn of document.querySelectorAll('[data-load-case]'))btn.onclick=()=>{
 const cases={satinu:{mint:'wjtfbqJa2fGybxjmL7gqft2fW8S7mBRnx6aXDNTpump',hours:24},spcx:{mint:'SPCXxcqXj6e5dJDVNovHN8744zkbhM2bYudU45BimGb',hours:6}};
 location.href='/stories?'+new URLSearchParams({...cases[btn.dataset.loadCase],endUtc:'2026-12-08T01:00',network:'solana'});
};
function table(headers,rows){return '<div class="source-table" tabindex="0" role="region" aria-label="Source data table"><table><thead><tr>'+headers.map(x=>'<th scope="col">'+esc(x)+'</th>').join('')+'</tr></thead><tbody>'+rows.map(row=>'<tr>'+row.map(x=>'<td>'+esc(x)+'</td>').join('')+'</tr>').join('')+'</tbody></table></div>';}
function exactSum(values){
 const strings=values.map(String),scale=Math.max(0,...strings.map(s=>(s.split('.')[1]||'').length));
 const units=strings.reduce((total,s)=>{const neg=s.startsWith('-');const [a,b='']=s.replace(/^-/,'').split('.');return total+(neg?-1n:1n)*BigInt(a+b.padEnd(scale,'0'));},0n);
 const negative=units<0n;const digits=(negative?-units:units).toString().padStart(scale+1,'0');
 return (negative?'-':'')+(scale?(digits.slice(0,-scale)+'.'+digits.slice(-scale)).replace(/\.?0+$/,''):digits);
}
function eventTitle(e){return e.kind==='price_move'?percent(e.changePercent)+' in one closed hour':e.kind==='volume_spike'?Number(e.ratio).toFixed(2)+'× preceding median':money(e.volumeUsd)+' reported '+e.direction;}
function eventDetail(e){return e.kind==='price_move'?'Open → close · threshold ≥10%':e.kind==='volume_spike'?'12 consecutive prior hours · threshold ≥3×':'Returned swap sample · USD valuation unverified';}
function renderWorkspace(){
 const c=story.coverage,p=story.price;
 $('ws-symbol').textContent=(report.symbol||'Token')+' / USD';
 $('ws-mint-short').textContent=short(story.mint);$('ws-mint-short').parentElement.title=story.mint;
 $('ws-utc-end').textContent=stamp(story.startsAt)+' → '+stamp(story.endsAt);
 $('ws-hashes').textContent='Report '+story.reportHash+'\nObservations '+story.observationHash+'\nFetched '+stamp(story.collectedAt)+' · '+report.selection;
 const sel=$('ws-pool-select');sel.replaceChildren();
 for(const m of report.markets){const o=new Option((m.venue||'Pool')+' · '+short(m.address),m.address);o.selected=m.address===story.pool;o.title=m.address;sel.add(o);}
 sel.onchange=()=>{const p=paramsFor(story);p.set('pool',sel.value);location.href=withFocus('/stories?'+p,focus,story.mint);};
 for(const b of document.querySelectorAll('[data-hours]')){b.setAttribute('aria-pressed',Number(b.dataset.hours)===c.expectedHours?'true':'false');b.onclick=()=>{const p=paramsFor(story);p.set('hours',b.dataset.hours);location.href=withFocus('/stories?'+p,focus,story.mint);};}
 $('ws-coverage-bar').innerHTML='<span class="cov-item">'+badge(c.observedHours+'/'+c.expectedHours+'h candles',c.observedHours===c.expectedHours?'passed':'mismatch')+(c.missingHours.length?esc(c.missingHours.length+' gaps'):'No gaps')+'</span><span>'+badge(c.volumeEvaluatedHours+'/'+c.observedHours+'h baseline evaluated')+'</span><span>'+badge(c.returnedTrades+' trades · '+c.tradeCoverage,c.tradeCoverage==='partial'?'mismatch':'unverified')+'</span>';
 $('ws-coverage-bar').title='Missing hours: '+c.missingHours.map(stamp).join(', ')+'; volume baseline unavailable: '+c.baselineUnavailableHours.map(stamp).join(', ');
 const volume=story.candles.length?exactSum(story.candles.map(c=>c.volume)):null;
 const net=story.sampleActivity.length?exactSum(story.sampleActivity.map(a=>a.netBuyVolumeUsd)):null;
 const metric=(title,value,note,exact,cls='')=>'<div class="metric-box"><div class="metric-label">'+esc(title)+'</div><div class="metric-val '+cls+'" title="'+esc(exact??value)+'">'+esc(value)+'</div><div class="metric-sub">'+esc(note)+'</div></div>';
 $('ws-metrics').innerHTML=metric('Observed price span',percent(p?.changePercent),p?stamp(p.firstHour)+' → '+stamp(p.lastClosedAt):'No closed candles',p?.changePercent,p?.changePercent==null?'':Number(p.changePercent)>=0?'text-passed':'text-failed')+
 metric('Observed pool volume',money(volume),'Returned candle hours only',volume)+metric('Qualifying events',events.length,'Price / Volume / Swaps')+metric('Sample net buy',money(net),'Returned trades only · not market inflow',net);
 const sources=$('source-details');
 sources.insertAdjacentHTML('beforeend','<p><a target="_blank" rel="noopener noreferrer" href="'+esc(story.source)+'">View selected pool on GeckoTerminal ↗</a></p>'+definitions([['Mint',story.mint],['Pool',story.pool],['Fetched',stamp(story.collectedAt)],['Mode',story.mode],['Analysis version',story.schemaVersion],['Liquidity','Not requested'],['Missing candle hours',c.missingHours.map(stamp).join('; ')||'None'],['Baseline unavailable',c.baselineUnavailableHours.map(stamp).join('; ')||'None']])+
 '<h3>Hourly returned trade sample</h3><p>Buy/sell token direction and amounts describe the returned sample only. Token accounts do not identify traders.</p>'+table(['UTC hour','Trades','Buys','Sells','Buy USD','Sell USD','Net buy USD'],story.sampleActivity.map(a=>[stamp(a.at),a.tradeCount,a.buyCount,a.sellCount,a.buyVolumeUsd,a.sellVolumeUsd,a.netBuyVolumeUsd]))+
 '<details><summary>Exact visible candles · USD</summary>'+table(['UTC hour','Open','High','Low','Close','Volume'],story.candles.map(c=>[stamp(c.at),c.open,c.high,c.low,c.close,c.volume]))+'</details><details><summary>Pre-window baseline · not plotted</summary>'+table(['UTC hour','Volume USD'],story.baselineCandles.map(c=>[stamp(c.at),c.volume]))+'</details>');
 $('pb-slider').max=c.expectedHours;$('pb-slider').value=state.cursor;
 renderCursor();
}
function renderCursor(){
 if(!story)return;
 $('pb-slider').value=state.cursor;$('pb-label').textContent=state.cursor+' / '+story.coverage.expectedHours+' selected hours';
 $('pb-slider').setAttribute('aria-valuetext',stamp(story.startsAt+state.cursor*3600));
 renderChart();renderRail();updateFocusStatus();
}
function stop(){if(state.timer)clearInterval(state.timer);state.timer=null;$('pb-toggle').textContent='Play';$('pb-toggle').setAttribute('aria-pressed','false');}
$('pb-toggle').onclick=()=>{
 if(!story)return;if(state.timer){stop();return;}
 if(state.cursor>=story.coverage.expectedHours)state.cursor=1;
 $('pb-toggle').textContent='Pause';$('pb-toggle').setAttribute('aria-pressed','true');renderCursor();
 state.timer=setInterval(()=>{state.cursor++;renderCursor();if(state.cursor>=story.coverage.expectedHours)stop();},matchMedia('(prefers-reduced-motion: reduce)').matches?1800:800);
};
$('pb-reset').onclick=()=>{if(story){stop();state.cursor=story.coverage.expectedHours;renderCursor();}};
$('pb-slider').oninput=e=>{stop();state.cursor=Number(e.target.value);renderCursor();};
document.addEventListener('visibilitychange',()=>{if(document.hidden)stop();});window.addEventListener('pagehide',stop);
matchMedia('(prefers-reduced-motion: reduce)').addEventListener('change',stop);
for(const btn of document.querySelectorAll('[data-filter]'))btn.onclick=()=>{
 state.filter=btn.dataset.filter;for(const b of document.querySelectorAll('[data-filter]'))b.setAttribute('aria-pressed',b===btn?'true':'false');renderRail();
};
for(const [id,key,value] of [['mode-candle','mode','candle'],['mode-line','mode','line'],['scale-linear','scale','linear'],['scale-log','scale','log']])$(id).onclick=()=>{
 if(!story)return;
 if(value==='log'&&story.candles.some(c=>Number(c.low)<=0)){banner('Log scale requires positive observed prices. Linear scale remains available.');return;}
 state[key]=value;for(const other of key==='mode'?['mode-candle','mode-line']:['scale-linear','scale-log'])$(other).setAttribute('aria-pressed',other===id?'true':'false');renderChart();
};
function tooltip(c){
 const target=$('chart-tooltip');target.innerHTML='<strong>'+esc(stamp(c.at))+' · closed 1h</strong>'+definitions([['Open USD',c.open],['High USD',c.high],['Low USD',c.low],['Close USD',c.close],['Volume USD',c.volume]]);target.style.display='block';
}
function renderChart(){
 const svg=$('main-chart'),mobile=innerWidth<1024,W=mobile?Math.max(260,svg.clientWidth):820,H=mobile?280:330,L=mobile?66:78,R=18,T=22,PH=mobile?145:185,VT=mobile?205:240,VH=mobile?38:52;
 svg.setAttribute('viewBox','0 0 '+W+' '+H);
 const n=story.coverage.expectedHours,dx=(W-L-R)/n,visible=story.candles.filter(c=>c.at<story.startsAt+state.cursor*3600);
 if(!visible.length){svg.innerHTML=focusSvg(story,L,W-R,T,VT+VH,state.cursor)+'<text x="'+(W/2)+'" y="'+(H/2)+'" text-anchor="middle" fill="#A8B0B8" font-size="12">No observed candles up to this cursor</text>';return;}
 const tf=v=>state.scale==='log'?Math.log10(Number(v)):Number(v);
 let lo=Math.min(...visible.map(c=>tf(c.low))),hi=Math.max(...visible.map(c=>tf(c.high)));
 if(hi===lo){const d=Math.max(Math.abs(hi)*.05,Number.MIN_VALUE*100);hi+=d;lo-=d;}
 const py=v=>T+PH-(tf(v)-lo)/(hi-lo)*PH,x=i=>L+(i+.5)*dx;
 const vmax=Math.max(...visible.map(c=>Number(c.volume)));
 let out='<title>Observed hourly USD candles and volume. Missing hours remain gaps.</title>';
 for(let i=0;i<=4;i++){const y=T+i*PH/4,v=hi-(hi-lo)*i/4;out+='<line x1="'+L+'" x2="'+(W-R)+'" y1="'+y+'" y2="'+y+'" stroke="#2C3136"/><text x="'+(L-8)+'" y="'+(y+4)+'" text-anchor="end" fill="#A8B0B8" font-size="12">'+(state.scale==='log'?10**v:v).toPrecision(3)+'</text>';}
 let path='',pen=false;
 for(let i=0;i<n;i++){
  const c=candleMap.get(story.startsAt+i*3600);
  if(i%Math.max(1,Math.ceil(n/(mobile?4:6)))===0)out+='<text x="'+x(i)+'" y="'+(H-8)+'" text-anchor="middle" fill="#A8B0B8" font-size="12">'+hm(story.startsAt+i*3600)+'</text>';
  if(i>=state.cursor){pen=false;continue;}
  if(!c){pen=false;out+='<rect x="'+(L+i*dx+1)+'" y="'+T+'" width="'+Math.max(dx-2,1)+'" height="'+PH+'" fill="#16181A" stroke="#3E454C" stroke-dasharray="3 3"><title>'+esc(stamp(story.startsAt+i*3600))+' · missing candle</title></rect>';continue;}
  const cx=x(i),bw=Math.min(dx*.6,18),up=Number(c.close)>=Number(c.open),color=up?'#34D399':'#F87171';
  if(state.mode==='line'){path+=(pen?'L':'M')+cx+','+py(c.close)+' ';pen=true;out+='<circle cx="'+cx+'" cy="'+py(c.close)+'" r="2.3" fill="#7BD0FF"/>';}
  else out+='<line x1="'+cx+'" x2="'+cx+'" y1="'+py(c.high)+'" y2="'+py(c.low)+'" stroke="'+color+'"/><rect x="'+(cx-bw/2)+'" y="'+Math.min(py(c.open),py(c.close))+'" width="'+bw+'" height="'+Math.max(1.5,Math.abs(py(c.open)-py(c.close)))+'" fill="'+color+'"/>';
  if(vmax>0&&Number(c.volume)>0){const h=Number(c.volume)/vmax*VH;out+='<rect x="'+(cx-bw/2)+'" y="'+(VT+VH-h)+'" width="'+bw+'" height="'+h+'" fill="#526271"/>';}
  out+='<rect class="candle-hit" data-at="'+c.at+'" x="'+(L+i*dx)+'" y="'+T+'" width="'+dx+'" height="'+(VT+VH-T)+'" fill="transparent"><title>'+esc(stamp(c.at))+' · O '+esc(c.open)+' / H '+esc(c.high)+' / L '+esc(c.low)+' / C '+esc(c.close)+' / Volume '+esc(c.volume)+' USD</title></rect>';
 }
 if(state.mode==='line')out+='<path d="'+path+'" fill="none" stroke="#7BD0FF" stroke-width="2" pointer-events="none"/>';
 const stack=new Map();
 for(const e of events){
  if(e.idx>=state.cursor||e.idx<0||e.at>story.startsAt+state.cursor*3600)continue;
  const level=stack.get(e.idx)||0;stack.set(e.idx,level+1);
  const c=candleMap.get(story.startsAt+e.idx*3600),cx=x(e.idx),cy=Math.max(12,(c?py(c.high):T+PH/2)-12-level*16);
  if(state.selected===e.id)out+='<line x1="'+cx+'" x2="'+cx+'" y1="'+T+'" y2="'+(VT+VH)+'" stroke="#7BD0FF" stroke-dasharray="4 3"/>';
  const attrs=' class="chart-marker" tabindex="0" role="button" aria-label="'+esc(labels[e.kind]+' at '+stamp(e.at))+'" data-event="'+e.id+'" fill="'+colors[e.kind]+'" stroke="'+(state.selected===e.id?'white':'#0C0E0F')+'"';
  out+=e.kind==='price_move'?'<polygon'+attrs+' points="'+cx+','+(cy-6)+' '+(cx+6)+','+cy+' '+cx+','+(cy+6)+' '+(cx-6)+','+cy+'"/>':e.kind==='volume_spike'?'<polygon'+attrs+' points="'+cx+','+(cy-6)+' '+(cx+6)+','+(cy+5)+' '+(cx-6)+','+(cy+5)+'"/>':'<circle'+attrs+' cx="'+cx+'" cy="'+cy+'" r="6"/>';
 }
 out+='<text x="'+L+'" y="'+(VT-10)+'" fill="#A8B0B8" font-size="12">VOLUME · USD</text><text x="'+(W-R)+'" y="'+(VT-10)+'" text-anchor="end" fill="#A8B0B8" font-size="12">'+esc(money(vmax))+'</text>';
 out+=focusSvg(story,L,W-R,T,VT+VH,state.cursor);
 svg.innerHTML=out;
 for(const hit of svg.querySelectorAll('[data-at]')){const c=candleMap.get(Number(hit.dataset.at));hit.onpointerenter=()=>tooltip(c);hit.onpointerleave=()=>$('chart-tooltip').style.display='none';hit.onclick=()=>tooltip(c);}
 for(const el of svg.querySelectorAll('[data-event]')){el.onclick=()=>openEvidence(el.dataset.event);el.onkeydown=e=>{if(e.key==='Enter'||e.key===' '){e.preventDefault();openEvidence(el.dataset.event);}};}
}
function renderRail(){
 const rows=events.filter(e=>e.at<=story.startsAt+state.cursor*3600&&(state.filter==='all'||state.filter===e.kind));
 $('rail-count').textContent=rows.length+' events';
 $('event-list').innerHTML=rows.length?rows.map(e=>{
  const checked=state.checks.get(e.id),status=checked?.status;
  return '<button type="button" class="event-card '+(state.selected===e.id?'selected':'')+'" data-event="'+e.id+'"><span class="stitch-a41b933d67"><strong class="event-kind '+e.kind+'">'+shapes[e.kind]+' '+esc(labels[e.kind])+'</strong><span class="mono text-muted">'+hm(e.at)+' UTC</span></span><strong class="stitch-bde1313b93">'+esc(eventTitle(e))+'</strong><span class="text-muted">'+esc(eventDetail(e))+'</span><span class="stitch-3817cc6ebe">'+badge(status?statuses[status]:'Source observation · not checked',status==='context_checked'||status==='source_math_checked'?'passed':status==='context_mismatch'?'mismatch':'unverified')+'</span></button>';
 }).join(''):'<p class="text-muted">No qualifying events at this filter/cursor. Missing or partial observations do not imply no activity or token safety.</p>';
 for(const el of $('event-list').querySelectorAll('[data-event]'))el.onclick=()=>openEvidence(el.dataset.event);
}
function openEvidence(id){
 const e=events.find(e=>e.id===id);if(!e)return;
 stop();const markerTrigger=document.activeElement?.classList.contains('chart-marker');
 const overviewTrigger=document.activeElement?.hasAttribute('data-summary-event')?document.activeElement:null;
 const already=activeOverlay===$('evidence-backdrop');
 state.selected=id;renderChart();renderRail();
 $('ev-id').textContent=id;$('ev-title').textContent=labels[e.kind]+' · '+exactTime(e.at);
 let pairs=[['Pool',story.pool],['Mint',story.mint],['Observation time',exactTime(e.at)],['Report hash',story.reportHash]];
 if(e.bucketStart!=null)pairs.push(['Source candle hour',stamp(e.bucketStart)]);
 if(e.kind==='price_move')pairs.push(['Open USD',e.openUsd],['Close USD',e.closeUsd],['Signed change %',e.changePercent],['Rule','(close − open) / open × 100; absolute change ≥10%']);
 else if(e.kind==='volume_spike')pairs.push(['Volume USD',e.volumeUsd],['Prior median USD',e.priorMedianUsd],['Ratio',e.ratio],['Baseline starts',stamp(e.baselineStart)],['Rule','Volume ≥3× median of 12 preceding consecutive closed hours']);
 else pairs.push(['Trade ID',e.tradeId],['Reported USD',e.volumeUsd],['Direction',e.direction],['Signature',e.signature||'Unavailable'],['From token mint',e.fromMint],['To token mint',e.toMint]);
 let html='<div class="panel"><strong>Source observation</strong>'+definitions(pairs)+'</div><button type="button" class="btn" id="focus-selected-event">Investigate around this event</button>';
 if(e.kind==='volume_spike')html+='<details><summary>Exact 12-hour baseline volumes</summary>'+table(['UTC hour','Volume USD'],[...story.baselineCandles,...story.candles].filter(c=>c.at>=e.baselineStart&&c.at<e.bucketStart).map(c=>[stamp(c.at),c.volume]))+'</details>';
 if(e.signature&&/^[1-9A-HJ-NP-Za-km-z]{64,90}$/.test(e.signature))html+='<a href="https://solscan.io/tx/'+encodeURIComponent(e.signature)+'" target="_blank" rel="noopener noreferrer">Open transaction on Solscan ↗</a>';
 html+='<button type="button" class="btn btn-primary" id="run-event-check">'+(e.kind==='large_observed_trade'?'Check on-chain context':'Check this calculation')+'</button><div id="event-check-output" role="status" aria-live="polite"></div><p class="text-muted">Source calculations and transaction context are separate checks. USD valuation and program-specific swap/vault attribution remain unverified. Context or amount checks do not establish trader identity, cause, safety or fraud.</p>';
 $('ev-body').innerHTML=html;$('run-event-check').onclick=()=>checkEvent(e);$('focus-selected-event').onclick=()=>investigateEvent(e);
 if(state.checks.has(id))paintChecks(state.checks.get(id));
 if(!already){openOverlay('evidence-backdrop');returnFocus=overviewTrigger||document.querySelector((markerTrigger?'#main-chart ':'#event-list ')+'[data-event="'+id+'"]');}
}
function paintChecks(data){
 const el=$('event-check-output');if(!el)return;
 el.innerHTML='<h3>'+esc(statuses[data.status]||'Unknown check status')+'</h3><p class="mono text-muted">'+esc(stamp(data.checkedAt))+'</p>'+data.checks.map(c=>'<div class="check-row"><strong>'+esc(c.field.replaceAll('_',' '))+'</strong> '+badge(c.state,c.state==='passed'?'passed':c.state==='failed'?'failed':'unverified')+'<p>'+esc(c.detail)+'</p></div>').join('')+
 (data.transfers.length?'<details><summary>Decoded target-mint transfers</summary>'+data.transfers.map(t=>definitions([['Raw token units',t.rawAmount],['Decimals',t.decimals],['Source token account',t.source],['Destination token account',t.destination],['Mint',t.mint],['Token program',t.program]])).join('')+(data.transfersTruncated?'<p>Only first 16 decoded transfers displayed.</p>':'')+'</details>':'')+
 data.limitations.map(l=>'<p class="text-muted">'+esc(l)+'</p>').join('');
}
async function checkEvent(e){
 const button=$('run-event-check'),output=$('event-check-output');button.disabled=true;output.textContent='Checking this report-bound evidence…';
 const query=paramsFor(story);query.set('eventId',e.id);query.set('reportHash',story.reportHash);
 try{
  const response=await fetch('/v1/stories/verify?'+query,{credentials:'same-origin',signal:AbortSignal.timeout(30000)});const body=await response.json();
  if(!response.ok){output.textContent=body.error?.message||'The evidence check did not complete. The report is still available.';if(response.status===409){const reload=document.createElement('button');reload.className='btn';reload.textContent='Reload this report';reload.onclick=()=>location.reload();output.append(reload);}return;}
  if(body.data.eventId!==e.id||body.data.reportHash!==story.reportHash)throw Error('Evidence binding mismatch');
  state.checks.set(e.id,body.data);if(state.selected===e.id)paintChecks(body.data);renderRail();
 }catch{output.textContent='The evidence check did not complete. The report remains available; try again.';}
 finally{if(button.isConnected)button.disabled=false;}
}
function comparePicker(selectedPools=null){
 stop();const base=story||comparison?.rows.find(r=>r.story)?.story;
 if(!base&&!comparison&&boot.view!=='compare'){banner('Investigate a mint first to discover pools, then choose two or three.');return;}
 const q=base?Object.fromEntries(paramsFor(base)):comparison?{mint:comparison.mint,endUtc:new Date(comparison.endsAt*1000).toISOString().slice(0,16),hours:(comparison.endsAt-comparison.startsAt)/3600,network:'solana'}:boot.query;
 const available=pickerCatalog?.markets||report?.markets||[];
 const selected=(Array.isArray(selectedPools)?selectedPools:null)||comparison?.rows.map(r=>r.pool)||(base?[base.pool,...available.filter(m=>m.address!==base.pool).map(m=>m.address)].slice(0,3):[boot.query.poolA,boot.query.poolB,boot.query.poolC].filter(Boolean));
 const markets=[...available,...selected.filter(pool=>!available.some(m=>m.address===pool)).map(pool=>({address:pool,venue:'Unavailable · replace this pool'}))];
 let html='<p class="text-muted">Choose 2–3 distinct pools of the same mint. Each retains separate coverage and fetch time. Choices are from the current first page, not all historical pools.</p>';
 if(pickerCatalog)html+='<p class="text-muted">Pool choices fetched '+esc(stamp(pickerCatalog.fetchedAt))+' · '+esc(pickerCatalog.pagesExamined)+' page(s). Selected pools retain their own report times.</p>';
 html+='<button type="button" class="btn" id="reload-pool-choices">'+(available.length?'Refresh pool choices':'Load current pool choices')+'</button><p id="pool-load-status" role="status">Loading choices reads a default-pool report for this same UTC window under the shared quota.</p><form action="/compare" method="get" id="compare-picker"><input type="hidden" name="mint" value="'+esc(q.mint)+'"><input type="hidden" name="network" value="solana"><input type="hidden" name="endUtc" value="'+esc(q.endUtc)+'"><input type="hidden" name="hours" value="'+esc(q.hours)+'">';
 for(let i=0;i<3;i++)html+='<label class="field-group stitch-b56987dbcb">'+['First pool','Second pool','Optional third pool'][i]+'<select class="select mono" name="pool'+['A','B','C'][i]+'" '+(i<2?'required':'')+'>'+(i===2?'<option value="">No third pool</option>':'')+markets.map(m=>'<option value="'+esc(m.address)+'" '+(selected[i]===m.address?'selected':'')+'>'+esc((m.venue||'Pool')+' · '+short(m.address))+'</option>').join('')+'</select></label>';
 html+='<p id="compare-error" role="alert"></p><button type="submit" class="btn btn-primary" '+(available.length<2?'disabled':'')+'>Compare pools</button></form>';
 modal('Select pools to compare',html);
 const form=$('compare-picker');
 form.onsubmit=e=>{
  const f=new FormData(e.currentTarget),pools=['poolA','poolB','poolC'].map(k=>f.get(k)).filter(Boolean);
  if(pools.some(pool=>!available.some(m=>m.address===pool))){e.preventDefault();$('compare-error').textContent='Replace unavailable pools with choices from the current catalog.';}
  else if(new Set(pools).size!==pools.length){e.preventDefault();$('compare-error').textContent='Choose distinct pools; the same pool cannot be compared with itself.';}
  else{e.currentTarget.querySelector('[type=submit]').disabled=true;$('compare-error').textContent='Reading each selected pool…';}
 };
 $('reload-pool-choices').onclick=async()=>{
  const button=$('reload-pool-choices'),output=$('pool-load-status'),controller=new AbortController();catalogAbort=controller;button.disabled=true;output.textContent='Reading current choices for this mint and UTC window…';
  const timeout=setTimeout(()=>controller.abort(),90000);
  try{
   const response=await fetch('/v1/stories/window?'+new URLSearchParams({mint:q.mint,endUtc:q.endUtc,hours:q.hours,network:'solana'}),{credentials:'same-origin',signal:controller.signal});
   const body=await response.json();if(!response.ok)throw Error(body.error?.message||'Pool choices could not be loaded.');
   const data=body.data;
   if(data.story.mint!==q.mint||new Date(data.story.endsAt*1000).toISOString().slice(0,16)!==q.endUtc||data.story.coverage.expectedHours!==Number(q.hours)||!Array.isArray(data.markets)||data.markets.length>20||data.markets.some(m=>m.baseMint!==q.mint&&m.quoteMint!==q.mint))throw Error('The returned pool choices did not match this lookup.');
   if($('compare-picker')!==form)return;
   if(!Number.isInteger(data.catalogFetchedAt)||data.catalogPagesExamined!==1)throw Error('Pool catalog provenance is unavailable.');
   const values=['poolA','poolB','poolC'].map(k=>form.elements[k].value),previousReturn=returnFocus;
   pickerCatalog={markets:data.markets,fetchedAt:data.catalogFetchedAt,pagesExamined:data.catalogPagesExamined};
   comparePicker(values);returnFocus=previousReturn;
   for(let i=0;i<values.length;i++){const select=$('compare-picker').elements[['poolA','poolB','poolC'][i]];if([...select.options].some(o=>o.value===values[i]))select.value=values[i];}
   $('pool-load-status').textContent='Choices loaded. Replace unavailable pools, then compare.';
  }catch(error){if($('compare-picker')===form)output.textContent=controller.signal.aborted?'Pool choice loading stopped. You can try again.':String(error.message);}
  finally{clearTimeout(timeout);if(catalogAbort===controller)catalogAbort=null;if(button.isConnected)button.disabled=false;}
 };
}

$('btn-go-compare').onclick=comparePicker;$('btn-edit-compare').onclick=comparePicker;
$('btn-back-ws').onclick=()=>{if(story)setView('workspace');else{const s=comparison?.rows.find(r=>r.story)?.story;if(s)location.href=storyLink(s);else lookup();}};
$('btn-copy-mint').onclick=async()=>{try{await navigator.clipboard.writeText(story.mint);banner('Mint address copied.');}catch{modal('Copy mint address','<label class="field-group">Full Solana mint<input readonly class="input mono" id="copy-mint-value"></label>');$('copy-mint-value').value=story.mint;$('copy-mint-value').select();}};
$('btn-share').onclick=()=>{
 if(!story)return;
 modal('Share investigation lookup','<p class="text-muted">Opening this link refetches the source and compares report hashes. It is not a frozen snapshot.</p><label class="field-group">Lookup link<input class="input mono" readonly id="share-url"></label><p id="copy-status" role="status"></p><button class="btn btn-primary" id="copy-share">Copy link</button>');
 $('share-url').value=new URL(storyLink(story),location.origin).href;
 $('copy-share').onclick=async()=>{try{await navigator.clipboard.writeText($('share-url').value);$('copy-status').textContent='Lookup link copied.';}catch{$('share-url').focus();$('share-url').select();$('copy-status').textContent='Clipboard is unavailable. Select and copy the link manually.';}};
};
$('btn-export').onclick=()=>{if(!boot.export)return;const a=document.createElement('a');a.href=boot.export;a.download='memetrail-report.json';a.click();};
function renderComparison(){
 $('cmp-title').textContent='Multi-pool comparison · '+short(comparison.mint);
 $('cmp-subtitle').textContent=stamp(comparison.startsAt)+' → '+stamp(comparison.endsAt)+' · USD · each first observed open = 100';
 const rows=comparison.rows,styles=[['#7BD0FF',''],['#F59E0B','6 4'],['#5EEAD4','2 3']];
 const series=rows.map(r=>r.story&&r.story.candles.length&&Number(r.story.candles[0].open)>0?r.story.candles.map(c=>({at:c.at,v:Number(c.close)/Number(r.story.candles[0].open)*100})):[]);
 const values=series.flat().map(p=>p.v);let low=Math.min(100,...values),high=Math.max(100,...values);if(low===high){low-=1;high+=1;}
 const mobile=innerWidth<1024,W=mobile?Math.max(260,$('compare-chart').clientWidth):820,L=mobile?66:78,R=18,T=18,PH=200,H=260,x=at=>L+(at-comparison.startsAt+1800)/(comparison.endsAt-comparison.startsAt)*(W-L-R),y=v=>T+PH-(v-low)/(high-low)*PH;
 $('compare-chart').setAttribute('viewBox','0 0 '+W+' '+H);
 let svg='<title>Indexed selected-pool close prices. Lines break at missing hours. Each pool has its own first observed open baseline.</title>';
 for(let i=0;i<=4;i++){const v=high-(high-low)*i/4,yy=T+PH*i/4;svg+='<line x1="'+L+'" x2="'+(W-R)+'" y1="'+yy+'" y2="'+yy+'" stroke="#2C3136"/><text x="'+(L-8)+'" y="'+(yy+4)+'" text-anchor="end" fill="#A8B0B8" font-size="12">'+v.toPrecision(4)+'</text>';}
 series.forEach((points,i)=>{let path='',prev=null;for(const p of points){path+=(prev!==null&&p.at-prev===3600?'L':'M')+x(p.at)+','+y(p.v)+' ';prev=p.at;svg+='<circle cx="'+x(p.at)+'" cy="'+y(p.v)+'" r="2.5" fill="'+styles[i][0]+'"><title>'+esc(short(rows[i].pool)+' '+stamp(p.at)+' · index '+p.v)+'</title></circle>';}svg+='<path d="'+path+'" fill="none" stroke="'+styles[i][0]+'" stroke-width="2" stroke-dasharray="'+styles[i][1]+'"/>';});
 for(const at of [comparison.startsAt,(comparison.startsAt+comparison.endsAt)/2,comparison.endsAt])svg+='<text x="'+(L+(at-comparison.startsAt)/(comparison.endsAt-comparison.startsAt)*(W-L-R))+'" y="'+(H-8)+'" text-anchor="'+(at===comparison.startsAt?'start':at===comparison.endsAt?'end':'middle')+'" fill="#A8B0B8" font-size="12">'+hm(at)+' UTC</text>';
 if(!values.length)svg+='<text x="'+(W/2)+'" y="112" text-anchor="middle" fill="#A8B0B8" font-size="12"><tspan x="'+(W/2)+'">No observed price candles</tspan><tspan x="'+(W/2)+'" dy="20">in selected pools</tspan></text>';
 svg+=focusSvg(comparison,L,W-R,T,T+PH,(comparison.endsAt-comparison.startsAt)/3600);
 $('compare-chart').innerHTML=svg;
 $('compare-legend').innerHTML=rows.map((r,i)=>'<span><svg width="24" height="10" aria-hidden="true"><line x1="0" x2="24" y1="5" y2="5" stroke="'+styles[i][0]+'" stroke-width="2" stroke-dasharray="'+styles[i][1]+'"/></svg> '+(i+1)+' · '+esc(r.venue||'Pool')+' · '+esc(short(r.pool))+'</span>').join('');
 $('compare-tbody').innerHTML=rows.map((r,i)=>{
  const s=r.story,p=s?.price;
  return '<tr data-compared-pool="'+esc(r.pool)+'"><th scope="row">'+(i+1)+' · '+esc(r.venue||'Pool')+'<br><span class="mono text-muted" title="'+esc(r.pool)+'">'+esc(short(r.pool))+'</span></th>'+
  (s?'<td>'+badge(s.coverage.observedHours+'/'+s.coverage.expectedHours+' hours',s.coverage.observedHours===s.coverage.expectedHours?'passed':'mismatch')+'<br>'+esc(s.coverage.tradeCoverage)+' trades<br>'+s.coverage.volumeEvaluatedHours+'/'+s.coverage.observedHours+' hours evaluated against a 12-hour baseline'+(s.coverage.baselineUnavailableHours.length?' · '+s.coverage.baselineUnavailableHours.length+' hours lack a complete baseline':'')+'</td><td>'+esc(p?stamp(p.firstHour)+' → '+stamp(p.lastClosedAt):'Unavailable')+'</td><td title="'+esc(p?.changePercent)+'">'+esc(percent(p?.changePercent))+'</td><td title="'+esc(r.observedVolumeUsd)+'">'+esc(money(r.observedVolumeUsd))+'</td><td><a class="btn btn-sm" href="'+esc(storyLink(s))+'">Inspect pool</a><details><summary>Source evidence</summary>'+definitions([['Pool',r.pool],['Report hash',s.reportHash],['Observation hash',s.observationHash],['Fetched',stamp(s.collectedAt)],['Missing hours',s.coverage.missingHours.map(stamp).join('; ')||'None'],['Exact observed volume USD',r.observedVolumeUsd??'Unavailable']])+'</details></td>':'<td colspan="5"><span class="text-failed">'+esc(r.error||'Pool unavailable')+'</span><p>Other selected pools remain usable. Edit pools to retry or replace this pool.</p></td>')+'</tr>';
 }).join('');
 if(!$('comparison-scope'))$('view-compare').insertAdjacentHTML('beforeend','<p class="text-muted" id="comparison-scope"></p>');$('comparison-scope').textContent=comparison.sourceScope;renderComparisonOverview();
}
for(const b of document.querySelectorAll('[data-mobile-tab]'))b.onclick=()=>{
 const name=b.dataset.mobileTab;if(name==='compare'){comparePicker();return;}
 for(const t of document.querySelectorAll('[data-mobile-tab]'))t.setAttribute('aria-pressed',t===b?'true':'false');
 $('ws-metrics').classList.toggle('show-all',name==='summary');document.querySelector('.rail-panel').hidden=name==='summary';
};
function sharedHash(){
 if(!story)return;const hash=new URLSearchParams(location.hash.slice(1)).get('report');
 if(hash&&/^[a-f0-9]{64}$/.test(hash)&&hash!==story.reportHash)banner('This report differs from the shared hash. Observations or the analysis version may have changed; this is a lookup, not a frozen snapshot.');
}
$('app-shell').hidden=false;
if(story){renderWorkspace();renderOverview();setView('workspace');sharedHash();}
else if(comparison){renderComparison();setView('compare');}
else{setView('landing');if(boot.error)banner(boot.error+' Your lookup inputs are preserved; check them and try again.',true);}
window.addEventListener('hashchange',sharedHash);
initializeFocus();syncNavigation();
$('mobile-change-mint').onclick=lookup;
$('mobile-window').onclick=()=>{
 if(!story)return;
 modal('Change closed UTC window','<form action="/stories" method="get"><input type="hidden" name="mint" value="'+esc(story.mint)+'"><input type="hidden" name="pool" value="'+esc(story.pool)+'"><input type="hidden" name="network" value="solana"><label class="field-group">Window ends · UTC<input class="input mono" type="datetime-local" name="endUtc" step="3600" required id="mobile-end"></label><label class="field-group">Hours<select name="hours" class="select" id="mobile-hours">'+Array.from({length:24},(_,i)=>i+1).map(h=>'<option value="'+h+'">'+h+' hours</option>').join('')+'</select></label><button type="submit" class="btn btn-primary">Read window</button></form>');
 $('mobile-end').value=new Date(story.endsAt*1000).toISOString().slice(0,16);$('mobile-hours').value=story.coverage.expectedHours;
};

$('btn-window').onclick=$('mobile-window').onclick;

let resizeFrame=null;
window.addEventListener('resize',()=>{if(resizeFrame)cancelAnimationFrame(resizeFrame);resizeFrame=requestAnimationFrame(()=>{if(story)renderChart();if(comparison)renderComparison();});});

function overviewBrief(){
 const finding=report.summary.findings.find(f=>f.code==='largest_hourly_move')||report.summary.findings.find(f=>f.code==='largest_sample_swap')||report.summary.findings.find(f=>f.code==='largest_volume_spike');
 const e=finding?.evidence[0];const fact=e&&events.find(f=>f.id===e.eventId);
 return fact?eventTitle(fact):'No qualifying threshold events in returned observations';
}
function showSources(){
 const details=$('source-details');details.open=true;details.scrollIntoView({block:'start'});details.querySelector('summary').focus();
}
function renderOverview(){
 const sum=report.summary;if(!sum)return;
 const el=document.createElement('details');el.id='investigation-overview';el.className='disclosure investigation-overview';
 el.innerHTML='<summary><span>Investigation overview</span><span class="overview-brief">'+esc(overviewBrief())+'</span></summary><p class="text-muted">'+esc(sum.headline)+' · source-based observations, not causes.</p><div class="overview-findings">'+sum.findings.map(f=>'<article><h3>'+esc(f.heading)+'</h3><p>'+esc(f.text)+'</p>'+f.evidence.filter(ref=>ref.reportHash===story.reportHash&&events.some(e=>e.id===ref.eventId)).map(ref=>'<button type="button" class="btn btn-sm" data-summary-event="'+esc(ref.eventId)+'">Inspect this event</button>').join('')+(f.candleHours.length?'<button type="button" class="btn btn-sm" data-overview-source>Inspect candle / coverage source</button>':'')+'</article>').join('')+'</div><h3>What remains uncertain</h3><ul class="text-muted">'+sum.limitations.map(l=>'<li>'+esc(l)+'</li>').join('')+'</ul><p class="mono text-muted">'+esc(sum.schemaVersion)+' · report '+esc(sum.reportHash)+'</p>';
 const wrapper=document.createElement('div');wrapper.className='report-coverage-overview';const coverage=$('ws-coverage-bar');coverage.before(wrapper);wrapper.append(coverage,el);el.addEventListener('toggle',()=>wrapper.classList.toggle('summary-open',el.open));
 for(const btn of el.querySelectorAll('[data-summary-event]'))btn.onclick=()=>openEvidence(btn.dataset.summaryEvent);
 for(const btn of el.querySelectorAll('[data-overview-source]'))btn.onclick=showSources;
}
function renderComparisonOverview(){
 const sum=comparison.summary;if(!sum)return;
 let el=$('comparison-overview');if(!el){el=document.createElement('details');el.id='comparison-overview';el.className='disclosure investigation-overview';$('view-compare').querySelector('.chart-panel').before(el);}
 const d=sum.largestHourlyDifference;
 const poolLink=(pool,hash)=>{const s=comparison.rows.find(r=>r.pool===pool)?.story;return s&&s.reportHash===hash?storyLink(s):null;};
 let proof='';
 if(d){
  const a=poolLink(d.poolA,d.reportHashA),b=poolLink(d.poolB,d.reportHashB);
  proof='<article><h3>Largest same-hour return difference</h3><p>'+esc(stamp(d.at))+' → '+esc(stamp(d.at+3600))+': '+esc(d.differencePercentagePoints)+' percentage points between two selected pools. This compares reported open-to-close changes for the same hour.</p>'+definitions([['Pool A',d.poolA],['A open / close USD',d.openA+' / '+d.closeA],['A change %',d.changePercentA],['Pool B',d.poolB],['B open / close USD',d.openB+' / '+d.closeB],['B change %',d.changePercentB]])+(a?'<a class="btn" href="'+esc(a)+'">Open pool A report</a> ':'')+(b?'<a class="btn" href="'+esc(b)+'">Open pool B report</a>':'')+'</article>';
 }
 el.innerHTML='<summary><span>Comparison readout</span><span class="overview-brief">'+esc(sum.headline)+'</span></summary>'+proof+
 '<p class="text-muted">Common closed UTC hours: '+esc(sum.commonHours.map(stamp).join('; ')||'None')+'</p><h3>Comparison limits</h3><ul class="text-muted">'+sum.limitations.map(l=>'<li>'+esc(l)+'</li>').join('')+'</ul>';
}

document.addEventListener('submit',event=>{
 if(event.defaultPrevented)return;
 const target=event.target;if(!(target instanceof HTMLFormElement)||target.method.toLowerCase()!=='get')return;
 const path=new URL(target.action,location.origin).pathname;
 if(!['/stories','/compare'].includes(path))return;
 const mint=new FormData(target).get('mint');
 target.action=withFocus(path+'?'+new URLSearchParams({mint:String(mint||'')}),focus,mint);
});

function exactTime(at){return new Date(at*1000).toISOString().replace('T',' ').replace('.000Z',' UTC');}
function focusSvg(span,left,right,top,bottom,cursor){
 if(!focus||focus.at<span.startsAt||focus.at>span.endsAt||focus.at>span.startsAt+cursor*3600)return '';
 const x=left+(focus.at-span.startsAt)/(span.endsAt-span.startsAt)*(right-left);
 const tx=Math.max(left+3,Math.min(x+5,right-120));
 return '<g data-focus-mark data-at="'+focus.at+'" role="img" aria-label="Pinned investigation timestamp; reference only"><line x1="'+x+'" x2="'+x+'" y1="'+top+'" y2="'+bottom+'" stroke="#C4E7FF" stroke-width="1.5" stroke-dasharray="5 4"/><text x="'+tx+'" y="'+(top+12)+'" fill="#C4E7FF" font-size="12">Pinned '+hm(focus.at)+' UTC</text></g>';
}
function investigateEvent(e){
 const reference=validateFocus({version:1,mint:story.mint,at:e.at,hour:e.bucketStart??Math.floor(e.at/3600)*3600,sourcePool:story.pool,sourceEventId:e.id,sourceReportHash:story.reportHash,sourceEnd:story.endsAt,sourceHours:story.coverage.expectedHours,kind:e.kind,radius:1},story.mint);
 if(!reference){banner('This event cannot create a valid investigation reference.',true);return;}
 navigateAround(reference,1);
}
function navigateAround(reference,radius){
 const next=validateFocus({...reference,radius},focusMint),window=aroundWindow(next,radius,Date.now()/1000);
 if(!window){banner('The event hour is outside the available closed-hour history. The current report remains readable.',true);return;}
 const q=new URLSearchParams({mint:next.mint,endUtc:new Date(window.end*1000).toISOString().slice(0,16),hours:String(window.hours),network:'solana'});
 const compare=boot.view==='compare';
 if(compare){for(const key of ['poolA','poolB','poolC'])if(boot.query[key])q.set(key,boot.query[key]);}
 else{const pool=story?.pool||boot.query.pool;if(pool)q.set('pool',pool);}
 location.href=withFocus((compare?'/compare?':'/stories?')+q,next,next.mint);
}
function currentFocusText(){
 if(!focus)return '';
 if(comparison){
  if(focus.at<comparison.startsAt||focus.at>comparison.endsAt)return 'The pinned timestamp is outside this comparison window. Recenter to inspect its neighbourhood.';
  const count=comparison.rows.filter(r=>r.story?.candles.some(c=>c.at===focus.hour)).length;
  return count+' of '+comparison.rows.length+' selected pools have a candle for the source hour. The marker is a shared timestamp reference; source events and checks stay pool-specific.';
 }
 if(!story)return 'The lookup could not be loaded. The pinned timestamp and original source reference are preserved; retry this window or open the original event.';
 const status=focusStatus(focus,story,state.cursor);
 if(status.position==='outside')return 'The pinned timestamp is outside this window. Recenter to inspect its neighbourhood.';
 if(status.position==='ahead')return 'The pinned timestamp is beyond the playback cursor. Show marker to reveal that closed hour.';
 if(status.coverage==='outside_hour')return 'The timestamp touches this window boundary, but its source hour is outside the selected window.';
 const origin=originMatches(focus,story,events)?'The origin event matches this returned source report.':'This is a time reference from the original lookup; its source event is not validated by this report.';
 return origin+' '+(status.coverage==='observed'?'This pool has an observed candle for the source hour.':'This pool has no observed candle for the source hour. Missing observations stay unknown.');
}
function updateFocusStatus(){const node=document.querySelector('[data-focus-status]');if(node)node.textContent=currentFocusText();}
function renderFocusPanel(){
 $('event-focus')?.remove();
 if(!focus)return;
 const panel=document.createElement('details');panel.id='event-focus';panel.className='disclosure focus-context';
 const bounds=aroundWindow(focus,focus.radius,Date.now()/1000);
 const clipped=bounds&&(bounds.clippedAfter||bounds.clippedBefore);
 panel.innerHTML='<summary><span>Pinned investigation time</span><span class="mono">'+esc(exactTime(focus.at))+'</span></summary><p data-focus-status role="status">'+esc(currentFocusText())+'</p><div class="focus-actions">'+[1,3,6].map(radius=>'<button type="button" class="btn" data-focus-radius="'+radius+'">'+radius+'h before / after</button>').join('')+'<button type="button" class="btn" id="show-focus">Show marker</button><button type="button" class="btn" id="clear-focus">Clear marker</button></div><p class="text-muted">Each preset includes the source hour plus the hours before and after it (3, 7 or 13 hours). Only closed UTC hours are requested.'+(clipped?' The requested neighbourhood is clipped at the closed-hour or retention boundary.':'')+'</p>'+definitions([['Source event time',exactTime(focus.at)],['Source hour',stamp(focus.hour)],['Source pool',focus.sourcePool],['Source event ID',focus.sourceEventId],['Original report hash',focus.sourceReportHash]])+'<a class="btn" id="focus-original" href="'+esc(sourcePath(focus))+'">Open original event</a><p class="text-muted">This is a lookup reference, not a frozen snapshot or a verification result. Opening the original lookup can return changed source observations.</p>';
 const target=story?$('view-workspace'):comparison?$('view-compare'):$('view-landing');
 target.prepend(panel);
 for(const btn of panel.querySelectorAll('[data-focus-radius]'))btn.onclick=()=>navigateAround(focus,Number(btn.dataset.focusRadius));
 $('clear-focus').onclick=()=>{
  focus=null;
  history.replaceState(null,'',withFocus(location.pathname+location.search+location.hash,null,focusMint));
  renderFocusPanel();syncNavigation();saveCurrentHistory();paintHistory();
  if(story){renderChart();$('ws-symbol').focus?.();}
  if(comparison)renderComparison();
 };
 $('show-focus').onclick=()=>{
  if(!story){if(comparison){if(focus.at<comparison.startsAt||focus.at>comparison.endsAt){navigateAround(focus,focus.radius);return;}$('compare-chart').scrollIntoView({block:'center'});return;}navigateAround(focus,focus.radius);return;}
  if(focus.at<story.startsAt||focus.at>story.endsAt){navigateAround(focus,focus.radius);return;}
  stop();state.cursor=Math.min(story.coverage.expectedHours,Math.max(1,Math.ceil((focus.at-story.startsAt)/3600)));
  renderCursor();$('main-chart').scrollIntoView({block:'center'});$('pb-slider').focus({preventScroll:true});
 };
}
function initializeFocus(){
 if(initialFocus.invalid){
  banner('The investigation reference was invalid or belongs to another mint and was ignored. The returned report remains usable.',true);
  if(['/stories','/compare'].includes(location.pathname))history.replaceState(null,'',withFocus(location.pathname+location.search+location.hash,null,focusMint));
 }
 renderFocusPanel();
 const inspect=new URLSearchParams(location.hash.slice(1)).get('inspect');
 if(focus&&inspect===focus.sourceEventId&&originMatches(focus,story,events))openEvidence(focus.sourceEventId);
}
window.addEventListener('hashchange',()=>{
 const parsed=readFocus(location.hash,focusMint);focus=parsed.focus;
 if(parsed.invalid)banner('The investigation reference was invalid or belongs to another mint and was ignored.',true);
 renderFocusPanel();syncNavigation();saveCurrentHistory();paintHistory();if(story)renderChart();if(comparison)renderComparison();
});
