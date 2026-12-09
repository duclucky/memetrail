// Explicit server-side discovery: no requests on keystrokes and no client provider credentials.
const bootstrap=JSON.parse(document.getElementById('memetrail-bootstrap').textContent);
const escapeText=value=>String(value??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const input=document.getElementById('discovery-query');
input.value=bootstrap.discoveryQuery?.query||'';
const direct=document.getElementById('direct-lookup');
if(bootstrap.report||bootstrap.error&&bootstrap.view!=='discovery')direct.open=true;
const result=bootstrap.discovery,target=document.getElementById('discovery-results');
if(result){
 const end=new Date(Math.floor(Date.now()/3600000)*3600000).toISOString().slice(0,16);
 target.innerHTML='<div class="discovery-result-heading"><h2>'+(result.kind==='search'?'Search results':'Trending Solana pools')+'</h2><p class="text-muted">'+result.items.length+' tokens from '+result.poolsReturned+' returned pools · first page only · fetched '+new Date(result.fetchedAt*1000).toISOString().slice(0,16).replace('T',' ')+' UTC</p></div><p class="text-muted">'+escapeText(result.scope)+'</p>'+
 (result.items.length?'<ul class="discovery-grid">'+result.items.map(item=>{
  const url='/stories?'+new URLSearchParams({mint:item.mint,endUtc:end,hours:'24',network:'solana'});
  return '<li class="discovery-token"><div><h3>'+escapeText(item.name||'Token name unavailable')+'</h3><span class="mono text-muted">'+escapeText(item.symbol||'Symbol unavailable')+'</span></div><code>'+escapeText(item.mint)+'</code><p class="text-muted">'+item.pools.length+' '+(result.kind==='search'?'matching':'returned')+' pool'+(item.pools.length===1?'':'s')+' · '+escapeText([...new Set(item.pools.map(p=>p.venue||'Unknown venue'))].join(', '))+'</p><a class="btn btn-primary" href="'+escapeText(url)+'">Investigate '+escapeText(item.symbol||'this mint')+'</a><details><summary>Discovery pool references</summary>'+item.pools.map(p=>'<code>'+escapeText(p.address)+'</code>').join('')+'</details></li>';
 }).join('')+'</ul><p class="text-muted">Investigate opens the latest 24 closed UTC hours using the token’s selected active pool. Change the window or compare pools in the report. Discovery rankings are current context, not historical rankings.</p>':'<div class="panel"><h3>No tokens returned</h3><p>Try another name, ticker or full mint. No example data has been substituted.</p><a href="/discover" class="btn">Explore Solana pools</a></div>');
}
document.getElementById('discovery-form').addEventListener('submit',e=>{
 const query=input.value.trim();input.value=query;
 if(query&&(query.length<2||query.length>64||/[<>:/\\\u0000-\u001f]/.test(query))){
  e.preventDefault();input.setCustomValidity('Use 2–64 characters: a token name, symbol or mint, without a URL.');input.reportValidity();return;
 }
 const button=e.currentTarget.querySelector('button');button.disabled=true;button.textContent='Searching CoinGecko…';e.currentTarget.setAttribute('aria-busy','true');
});
input.addEventListener('input',()=>input.setCustomValidity(''));
window.addEventListener('pageshow',()=>{const f=document.getElementById('discovery-form');f.removeAttribute('aria-busy');f.querySelector('button').disabled=false;f.querySelector('button').textContent='Search tokens';});
