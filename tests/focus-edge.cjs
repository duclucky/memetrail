const fs=require('fs'),assert=require('node:assert/strict'),pw=require('/deps/node_modules/playwright');
const cases=JSON.parse(fs.readFileSync('/cases.json')),reference=JSON.parse(fs.readFileSync('/reference.json'));
const base=process.env.BASE_URL||'http://memetrail-focus-app:3000',mode=process.env.MODE||'origin';
const pin=url=>JSON.parse(new URLSearchParams(new URL(url).hash.slice(1)).get('focus'));
(async()=>{
 const b=await pw.chromium.launch(),c=await b.newContext({baseURL:base,viewport:{width:Number(process.env.WIDTH||390),height:844},reducedMotion:'reduce'}),p=await c.newPage(),errors=[],requests=[],result={mode,pass:false};
 p.setDefaultTimeout(25000);p.on('pageerror',e=>errors.push(String(e)));p.on('request',r=>requests.push(r.url()));
 async function loaded(){await p.waitForLoadState('networkidle');await p.locator('#view-workspace:visible').waitFor();}
 try{
  if(mode==='origin'){
   assert.equal((await p.goto(reference.originalPath,{waitUntil:'networkidle',timeout:60000})).status(),200);
   await p.locator('#evidence-backdrop.open').waitFor();assert.equal(await p.locator('#ev-id').innerText(),reference.focus.sourceEventId);
   await p.keyboard.press('Escape');await p.locator('#event-focus>summary').click();
   assert((await p.locator('[data-focus-status]').innerText()).includes('matches this returned source report'));
   await p.reload({waitUntil:'networkidle'});await p.locator('#evidence-backdrop.open').waitFor();await p.keyboard.press('Escape');
   assert.equal(pin(p.url()).at,reference.focus.at);result.originalReload=true;
   await p.locator('#btn-share').click();assert.equal(pin(await p.locator('#share-url').inputValue()).at,reference.focus.at);await p.keyboard.press('Escape');
   await p.locator('#mobile-change-mint').click();await p.locator('#landing-mint').fill(cases.spcx.query.mint);await p.locator('#landing-hours').selectOption('6');
   await Promise.all([p.waitForURL(u=>u.searchParams.get('mint')===cases.spcx.query.mint),p.getByRole('button',{name:'Investigate mint',exact:true}).click()]);await loaded();
   assert.equal(new URLSearchParams(new URL(p.url()).hash.slice(1)).has('focus'),false);assert.equal(await p.locator('#event-focus').count(),0);result.newMintClears=true;
   assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false,'pinned reference fits viewport');
   const before=requests.length;await p.evaluate(f=>{location.hash='focus='+encodeURIComponent(JSON.stringify(f));},reference.focus);
   await p.locator('#status-banner').getByText(/another mint/).waitFor();assert.equal(await p.locator('[data-focus-mark]').count(),0);assert.equal(requests.length,before);result.foreignReferenceIgnored=true;
   const nojs=await b.newContext({baseURL:base,javaScriptEnabled:false}),np=await nojs.newPage();
   const q=reference.windows[0].query;assert.equal((await np.goto('/stories?'+new URLSearchParams(q),{waitUntil:'networkidle'})).status(),200);
   assert.equal(await np.locator('[data-story-result]').count(),1);await np.locator('.story-lookup-options>summary').click();assert.equal(await np.locator('#story-hours').inputValue(),'3');
   assert((await np.locator('body').innerText()).includes('Event-time markers require JavaScript'));await nojs.close();result.noJsCustomHours=true;
   const cmp={mint:reference.focus.mint,poolA:reference.focus.sourcePool,poolB:reference.secondary,endUtc:'2026-12-07T01:00',hours:'1',network:'solana'};
   await p.goto('/compare?'+new URLSearchParams(cmp)+'#focus='+encodeURIComponent(JSON.stringify(reference.focus)),{waitUntil:'networkidle',timeout:60000});
   await p.locator('#event-focus>summary').click();assert((await p.locator('[data-focus-status]').innerText()).includes('outside this comparison window'));assert.equal(await p.locator('[data-focus-mark]').count(),0);
   await p.locator('#show-focus').click();await p.waitForURL(u=>u.searchParams.get('hours')==='3');await p.waitForLoadState('networkidle');
   assert.equal(pin(p.url()).at,reference.focus.at);assert.equal(await p.locator('[data-focus-mark]').getAttribute('data-at'),String(reference.focus.at));result.outsideComparisonRecenters=true;
  }else if(mode==='swap'){
   await p.goto('/stories?'+new URLSearchParams(cases.spcx.query),{waitUntil:'networkidle',timeout:60000});
   const data=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
   const pointer=data.eventIndex.find(e=>e.kind==='large_observed_trade'),event=data.story.facts[pointer.factIndex];assert(pointer);
   await p.locator('#event-list [data-event="'+pointer.eventId+'"]').click();await p.locator('#focus-selected-event').click();await p.waitForURL(u=>u.searchParams.get('hours')==='3');await loaded();
   const focused=pin(p.url());assert.equal(focused.at,event.at);assert.equal(focused.hour,Math.floor(event.at/3600)*3600);
   assert.equal(await p.locator('[data-focus-mark]').getAttribute('data-at'),String(event.at));result.tradeSeconds=event.at;
   await p.locator('#mobile-window').click();assert.equal(await p.locator('#mobile-hours').inputValue(),'3');assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false,'custom window modal fits viewport');
   await Promise.all([p.waitForNavigation({waitUntil:'networkidle'}),p.getByRole('button',{name:'Read window',exact:true}).click()]);await loaded();assert.equal(pin(p.url()).at,event.at);result.customWindowSubmit=true;
   await p.locator('#event-focus>summary').click();
   await p.locator('#pb-slider').evaluate(el=>{el.value=1;el.dispatchEvent(new Event('input',{bubbles:true}));});
   assert((await p.locator('[data-focus-status]').innerText()).includes('beyond the playback cursor'));assert.equal(await p.locator('[data-focus-mark]').count(),0);
   await p.locator('#show-focus').click();assert.equal(await p.locator('[data-focus-mark]').getAttribute('data-at'),String(event.at));result.playbackReference=true;
   await p.locator('#focus-original').click();await loaded();await p.locator('#evidence-backdrop.open').waitFor();assert.equal(await p.locator('#ev-id').innerText(),pointer.eventId);
   await p.keyboard.press('Escape');await p.locator('#btn-history').click();
   const previous=p.locator('#modal-body a.event-card').filter({hasText:'3h'}).first();const href=await previous.getAttribute('href');assert.equal(pin(new URL(href,base).href).at,event.at);
   await Promise.all([p.waitForURL(u=>u.searchParams.get('hours')==='3'),previous.click()]);await loaded();assert.equal(pin(p.url()).at,event.at);result.historyRestores=true;
   await p.locator('#event-focus>summary').click();await p.locator('[data-focus-radius="6"]').click();await p.waitForURL(u=>u.searchParams.get('hours')==='13');await loaded();
   assert.equal(pin(p.url()).at,event.at);const s=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report.story;
   assert.equal(s.startsAt,focused.hour-6*3600);assert.equal(s.endsAt,focused.hour+7*3600);result.thirteenHours=true;
  }else{
   await p.goto('/stories?'+new URLSearchParams(cases.spcx.calculationQuery),{waitUntil:'networkidle',timeout:60000});
   const data=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
   const pointer=data.eventIndex.find(e=>e.kind==='volume_spike');assert(pointer);
   const event=data.story.facts[pointer.factIndex];
   await p.locator('#event-list [data-event="'+pointer.eventId+'"]').click();await p.locator('#focus-selected-event').click();
   await p.waitForURL(u=>u.searchParams.get('hours')==='3');await loaded();
   assert.equal(pin(p.url()).kind,'volume_spike');assert.equal(pin(p.url()).hour,event.bucketStart);assert.equal(pin(p.url()).at,event.at);
   const d=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report.story;
   assert.equal(d.startsAt,event.bucketStart-3600);assert.equal(d.endsAt,event.bucketStart+7200);
   await p.locator('#event-focus>summary').click();await p.locator('#focus-original').click();await loaded();
   await p.locator('#evidence-backdrop.open').waitFor();assert.equal(await p.locator('#ev-id').innerText(),pointer.eventId);
   result.volumeSourceHour=true;result.at=event.at;result.hour=event.bucketStart;
  }
  assert(!requests.some(u=>u.includes('/v1/stories/verify')),'a lookup marker never runs RPC verification');
  assert.deepEqual(errors,[]);result.pass=true;
 }catch(e){result.failure=e.stack;result.pageErrors=errors;process.exitCode=1;await p.screenshot({path:'/out/'+mode+'-failure.png'}).catch(()=>{});}
 finally{fs.writeFileSync('/out/'+mode+'.json',JSON.stringify(result,null,2));console.log(JSON.stringify(result));await b.close();}
})();
