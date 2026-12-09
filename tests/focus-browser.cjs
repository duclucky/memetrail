const fs=require('fs'),assert=require('node:assert/strict'),pw=require('/deps/node_modules/playwright');
const cases=JSON.parse(fs.readFileSync('/cases.json')),axe=fs.readFileSync('/deps/node_modules/axe-core/axe.min.js','utf8');
const base=process.env.BASE_URL||'http://memetrail-focus-app:3000',engine=process.env.ENGINE||'chromium',width=Number(process.env.WIDTH||1440);
const pinned=url=>JSON.parse(new URLSearchParams(new URL(url).hash.slice(1)).get('focus'));
(async()=>{
 const b=await pw[engine].launch(),c=await b.newContext({baseURL:base,viewport:{width,height:width<500?844:1080},reducedMotion:'reduce'}),p=await c.newPage();p.setDefaultTimeout(25000);
 const out={engine,width,pass:false},errors=[],requests=[],csp=[],captureBlocks=[];let capturing=false;
 p.on('pageerror',e=>errors.push(String(e)));p.on('request',r=>requests.push(r.url()));p.on('console',m=>{if(m.type()==='error'&&/Content Security Policy|Refused to apply a stylesheet|violates.*directive/.test(m.text()))(capturing?captureBlocks:csp).push(m.text());});
 async function loaded(){await p.waitForLoadState('networkidle');await p.locator('#view-workspace:visible').waitFor();}
 async function audit(label){await p.evaluate(axe);const a=await p.evaluate(async()=>{const r=await axe.run({runOnly:['wcag2a','wcag2aa','wcag21a','wcag21aa','wcag22aa']});return{overflow:document.documentElement.scrollWidth>innerWidth,violations:r.violations.map(v=>({id:v.id,nodes:v.nodes.map(n=>n.target)}))};});assert(!a.overflow,label);assert.deepEqual(a.violations,[],label);out[label]=a;}
 async function shot(name){capturing=true;try{await p.screenshot({path:'/out/'+engine+'-'+width+'-'+name+'.png'});}finally{capturing=false;}}
 try{
  assert.equal((await p.goto('/stories?'+new URLSearchParams(cases.spcx.calculationQuery),{waitUntil:'networkidle',timeout:60000})).status(),200);
  const source=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
  const index=source.eventIndex.find(e=>e.kind==='price_move'),fact=source.story.facts[index.factIndex];
  const secondary=cases.comparison.rows.find(r=>r.observedHours>0&&r.observedHours<20).pool;
  await p.locator('#event-list [data-event="'+index.eventId+'"]').click();await p.getByRole('button',{name:'Investigate around this event',exact:true}).click();
  await p.waitForURL(u=>u.searchParams.get('hours')==='3');await loaded();
  const focus=pinned(p.url()),current=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
  assert.equal(focus.at,fact.at);assert.equal(focus.hour,fact.bucketStart);assert.equal(focus.sourceReportHash,source.story.reportHash);
  assert.equal(current.story.startsAt,fact.bucketStart-3600);assert.equal(current.story.endsAt,fact.bucketStart+7200);
  assert.equal(new URLSearchParams(new URL(p.url()).hash.slice(1)).get('report'),null,'new window must not inherit a stale current-report hash');
  await p.locator('#event-focus>summary').click();assert.equal(await p.locator('[data-focus-mark]').getAttribute('data-at'),String(fact.at));
  await audit('sourceNeighbourhood');
  await Promise.all([p.waitForURL(u=>u.searchParams.get('pool')===secondary),p.locator('#ws-pool-select').selectOption(secondary)]);await loaded();
  assert.equal(new URL(p.url()).searchParams.get('pool'),secondary);assert.equal(pinned(p.url()).at,fact.at);
  let report=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
  assert.equal(report.story.startsAt,current.story.startsAt);assert.equal(report.story.endsAt,current.story.endsAt);
  assert.equal(report.story.coverage.observedHours,0,'this real case exercises missing secondary observations');
  assert(!report.eventIndex.some(e=>e.eventId===index.eventId));assert.equal(await p.locator('[data-focus-mark]').getAttribute('data-at'),String(fact.at));
  await p.locator('#event-focus>summary').click();assert((await p.locator('[data-focus-status]').innerText()).includes('no observed candle'));
  await audit('missingPool');await shot('missing-pool');
  await p.locator('[data-focus-radius="3"]').click();await p.waitForURL(u=>u.searchParams.get('hours')==='7');await loaded();
  report=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
  assert.equal(report.story.startsAt,fact.bucketStart-3*3600);assert.equal(report.story.endsAt,fact.bucketStart+4*3600);
  assert.equal(pinned(p.url()).at,fact.at);assert.equal(pinned(p.url()).sourcePool,source.story.pool);assert.equal(pinned(p.url()).radius,3);
  await p.locator(width<1024?'[data-mobile-tab=compare]':'#btn-go-compare').click();
  await p.locator('#compare-picker select[name=poolA]').selectOption(source.story.pool);await p.locator('#compare-picker select[name=poolB]').selectOption(secondary);await p.locator('#compare-picker select[name=poolC]').selectOption('');
  await Promise.all([p.waitForURL(/\/compare\?/),p.locator('#compare-picker button[type=submit]').click()]);await p.waitForLoadState('networkidle');
  assert.equal(pinned(p.url()).at,fact.at);assert.equal(new URL(p.url()).searchParams.get('hours'),'7');
  assert.equal(await p.locator('[data-focus-mark]').getAttribute('data-at'),String(fact.at));
  const href=await p.locator('[data-compared-pool="'+secondary+'"]').getByRole('link',{name:'Inspect pool',exact:true}).getAttribute('href');
  assert.equal(pinned(new URL(href,base).href).at,fact.at);await audit('comparison');await shot('comparison');
  await Promise.all([p.waitForURL(u=>u.pathname==='/stories'&&u.searchParams.get('pool')===secondary),p.locator('[data-compared-pool="'+secondary+'"]').getByRole('link',{name:'Inspect pool',exact:true}).click()]);await loaded();
  assert.equal(pinned(p.url()).at,fact.at);assert.equal(new URL(p.url()).searchParams.get('pool'),secondary);
  await p.locator('#btn-share').click();const shared=await p.locator('#share-url').inputValue();assert.equal(pinned(shared).at,fact.at);await p.keyboard.press('Escape');
  const saved=await p.evaluate(()=>JSON.parse(localStorage.getItem('memetrail.queries.v1'))[0]);assert.equal(saved.focus.at,fact.at);assert.equal(saved.focus.sourceReportHash,source.story.reportHash);
  await p.locator('#event-focus>summary').click();
  const original=new URL(await p.locator('#focus-original').getAttribute('href'),base);
  assert.equal(original.searchParams.get('pool'),source.story.pool);assert.equal(original.searchParams.get('hours'),'24');
  assert.equal(new URLSearchParams(original.hash.slice(1)).get('report'),source.story.reportHash);
  const before=requests.length;await p.locator('#clear-focus').click();assert.equal(await p.locator('#event-focus').count(),0);
  assert.equal(new URLSearchParams(new URL(p.url()).hash.slice(1)).has('focus'),false);
  assert.equal(await p.locator('[data-focus-mark]').count(),0);assert.equal(requests.length,before,'clearing is local only');
  assert.equal(await p.evaluate(()=>JSON.parse(localStorage.getItem('memetrail.queries.v1'))[0].focus),undefined);
  assert(!requests.some(u=>u.includes('/v1/stories/verify')),'pinning never verifies or carries results automatically');
  assert(requests.every(u=>new URL(u).origin===new URL(base).origin));assert.deepEqual(errors,[]);assert.deepEqual(csp,[]);
  out.pass=true;out.at=focus.at;out.sourceHour=focus.hour;out.originalHash=focus.sourceReportHash;out.emptySecondaryPool=secondary;out.clearLocalOnly=true;out.shareHistoryComparison=true;out.captureOnlyCspBlocks=captureBlocks.length;
 }catch(e){out.failure=e.stack;out.pageErrors=errors;out.csp=csp;await shot('failure').catch(()=>{});process.exitCode=1;}
 finally{fs.writeFileSync('/out/'+engine+'-'+width+'.json',JSON.stringify(out,null,2));console.log(JSON.stringify(out));await b.close();}
})();
