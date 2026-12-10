const fs=require('fs'),assert=require('node:assert/strict'),crypto=require('crypto'),pw=require('playwright');
const path=require('node:path');
const base=process.env.BASE_URL,output=process.env.TEST_OUTPUT;
if(!base||!output)throw new Error('BASE_URL and TEST_OUTPUT are required.');
const origin=new URL(base);if(!['http:','https:'].includes(origin.protocol)||origin.username||origin.password||origin.pathname!=='/'||origin.search||origin.hash)throw new Error('BASE_URL must be an origin without credentials.');
const out=path.resolve(output);fs.mkdirSync(path.join(out,'review'),{recursive:true});
if(!process.env.LIVE_CASES_FILE)throw new Error('LIVE_CASES_FILE is required; never substitute fixtures in live mode.');
const cases=JSON.parse(fs.readFileSync(process.env.LIVE_CASES_FILE));
const width=Number(process.env.WIDTH||1440),isMobile=width<800;
const query=cases[isMobile?'mobile':'desktop'].query;
(async()=>{
 const b=await pw[isMobile?'webkit':'chromium'].launch(),c=await b.newContext({viewport:{width,height:1000},reducedMotion:'reduce',acceptDownloads:true}),p=await c.newPage(),errors=[],statuses=[],result={width,engine:isMobile?'webkit':'chromium',pass:false};let lastData=0;
 p.setDefaultTimeout(25000);p.on('pageerror',e=>errors.push(e.message));p.on('response',r=>{const u=new URL(r.url());if(['/stories','/compare','/discover'].includes(u.pathname))statuses.push({path:u.pathname,status:r.status()});});
 async function space(){const wait=lastData+13000-Date.now();if(wait>0)await p.waitForTimeout(wait);lastData=Date.now();}
 async function loaded(){await p.waitForLoadState('networkidle');}
 async function navigation(label){
  if(isMobile)await p.locator('.site-mobile-menu summary').click();
  await p.locator(isMobile?'.site-mobile-menu nav a:visible':'header a:visible').filter({hasText:new RegExp('^'+label+'$')}).first().click();await loaded();
 }
 async function fill(form,q){
  await form.locator('[name=mint]').fill(q.mint);await form.locator('[name=endUtc]').fill(q.endUtc);await form.locator('[name=hours]').selectOption(String(q.hours));
 }
 function pin(){return JSON.parse(new URLSearchParams(new URL(p.url()).hash.slice(1)).get('focus'));}
 async function boot(){return JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;}
 try{
  if(!isMobile){
   assert.equal((await p.goto(base+'/discover?'+new URLSearchParams({network:'solana',query:query.mint}),{waitUntil:'networkidle'})).status(),200);
   assert.equal(await p.getByRole('heading',{name:'Discover Solana tokens',exact:true}).innerText(),'Discover Solana tokens');
   let discovery=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).discovery;
   assert(discovery.items.some(x=>x.mint===query.mint));
   await p.locator('#discovery-query').fill(query.mint);
   await Promise.all([p.waitForNavigation({waitUntil:'networkidle'}),p.getByRole('button',{name:'Search tokens',exact:true}).click()]);
   discovery=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).discovery;
   assert(discovery.items.some(x=>x.mint===query.mint));result.discoveryExactMint=true;
  }
  assert.equal((await p.goto(base+'/docs/getting-started',{waitUntil:'networkidle'})).status(),200);await navigation('Investigate');assert.equal(new URL(p.url()).pathname,'/stories');
  await fill(p.locator('.tool-form'),query);await space();await Promise.all([p.waitForURL(u=>u.searchParams.get('mint')===query.mint),p.getByRole('button',{name:'Read this window',exact:false}).click()]);await loaded();await p.locator('#view-workspace:visible').waitFor();
  let data=await boot();assert.equal(data.story.mint,query.mint);result.mint=data.story.mint;result.initialHash=data.story.reportHash;
  await p.locator('#btn-share').click();const share=new URL(await p.locator('#share-url').inputValue());assert.equal(share.searchParams.get('mint'),query.mint);assert(share.hash.includes(data.story.reportHash));await p.keyboard.press('Escape');
  const dp=p.waitForEvent('download');await p.locator('#btn-export').click();const download=await dp,chunks=[];for await(const x of await download.createReadStream())chunks.push(x);
  const receipt=JSON.parse(Buffer.concat(chunks));assert.equal(receipt.reportHash,data.story.reportHash);assert(!receipt.candles&&!receipt.trades&&!receipt.baselineCandles);
  const receiptHash=receipt.receiptHash;delete receipt.receiptHash;const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
  assert.equal(crypto.createHash('sha256').update(JSON.stringify(canonical(receipt))).digest('hex'),receiptHash);result.shareAndExportBinding=true;
  await navigation('History');assert((await p.locator('.history-entry').count())>=1);await space();await p.locator('.history-entry').first().click();await loaded();assert.equal((await boot()).story.mint,query.mint);result.historyReopen=true;
  if(!isMobile){
   const e=data.eventIndex.find(e=>e.kind==='volume_spike')||data.eventIndex[0];assert(e);
   await p.locator('#event-list [data-event="'+e.eventId+'"]').click();await p.locator('#run-event-check').click();await p.locator('#event-check-output h3').waitFor();
   assert((await p.locator('#event-check-output').innerText()).includes('Calculation checked'));
   await space();await Promise.all([p.waitForURL(u=>u.searchParams.get('hours')==='3'),p.locator('#focus-selected-event').click()]);await loaded();const focus=pin();assert(focus);result.pinnedAt=focus.at;
   data=await boot();await navigation('Compare');assert.equal(new URL(p.url()).pathname,'/compare');assert.equal(new URL(p.url()).searchParams.get('mint'),query.mint);assert.equal(pin().at,focus.at);
   const form=p.locator('.tool-form');assert((await form.locator('[name=poolB] option').count())>=2);
   await form.locator('[name=poolB]').selectOption(data.markets.find(m=>m.address!==data.story.pool).address);
   const selectedSecond=await form.locator('[name=poolB]').inputValue();const third=data.markets.find(m=>![data.story.pool,selectedSecond].includes(m.address));
   assert(third);await form.locator('[name=poolC]').selectOption(third.address);
   await space();await Promise.all([p.waitForURL(u=>u.searchParams.has('poolA')),p.getByRole('button',{name:'Compare selected pools',exact:false}).click()]);await loaded();
   assert.equal(pin().at,focus.at);assert.equal((await boot()).rows.length,3);await space();await p.getByRole('link',{name:'Inspect pool',exact:true}).nth(1).click();await loaded();assert.equal(pin().at,focus.at);result.threePoolAndSwitchPreservesFocus=true;
  }else{
   const single=cases.mobile.singlePoolQuery;await navigation('Compare');
   // Contextual navigation retains the current token. Use the real change-token action.
   if(await p.locator('.tool-form input[name=mint][type=hidden]').count()){
    await p.getByRole('link',{name:'Choose a different token',exact:true}).click();await loaded();
   }
   await fill(p.locator('.tool-form'),single);await space();
   await Promise.all([p.waitForURL(u=>u.searchParams.get('mint')===single.mint),p.getByRole('button',{name:'Find pools',exact:false}).click()]);await loaded();
   assert((await p.locator('main').innerText()).includes('Only one pool was returned'));assert.equal(await p.getByRole('button',{name:'Compare selected pools',exact:false}).count(),0);
   await space();await p.getByRole('link',{name:'Inspect the available pool',exact:false}).click();await loaded();assert.equal((await boot()).story.coverage.observedHours,0);result.singlePoolAndEmptyCoverage=true;
  }
  assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
  await p.screenshot({path:out+'/review/live-'+width+'.png'});
  await navigation('Docs');assert.equal(await p.locator('h1').innerText(),'MemeTrail documentation');assert.equal(await p.locator('#signal-core').count(),0);
  assert.deepEqual(errors,[]);assert(statuses.every(x=>x.status===200));result.pass=true;
 }catch(e){result.failure=e.message;await p.screenshot({path:out+'/review/live-failure-'+width+'.png',timeout:5000}).catch(()=>{});process.exitCode=1;}
 finally{result.pageErrors=errors;result.responses=statuses;fs.writeFileSync(out+'/live-'+width+'.json',JSON.stringify(result,null,2));console.log(JSON.stringify(result));await b.close();}
})();
