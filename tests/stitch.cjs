const fs=require('fs'),assert=require('node:assert/strict'),pw=require('/deps/node_modules/playwright');
const axe=fs.readFileSync('/deps/node_modules/axe-core/axe.min.js','utf8');
const cases=JSON.parse(fs.readFileSync('/cases.json','utf8'));
const base=process.env.BASE_URL||'http://memetrail-stitch-app:3000',engine=process.env.ENGINE||'chromium',width=Number(process.env.WIDTH||1440);
const path=q=>'/stories?'+new URLSearchParams(q);
(async()=>{
 const browser=await pw[engine].launch(),context=await browser.newContext({baseURL:base,viewport:{width,height:width<500?844:1080},reducedMotion:'reduce',acceptDownloads:true});
 await context.addInitScript(()=>{window.__csp=[];document.addEventListener('securitypolicyviolation',e=>window.__csp.push({directive:e.violatedDirective,blocked:e.blockedURI,source:e.sourceFile,line:e.lineNumber,sample:e.sample}));});
 const p=await context.newPage();p.setDefaultTimeout(20000);
 const result={engine,width,pass:false},errors=[],requests=[],violations=[],screenshotStyleBlocks=[];let capturing=false;
 p.on('pageerror',e=>errors.push(String(e)));p.on('request',r=>requests.push(r.url()));
 p.on('console',m=>{if(m.type()==='error'&&/Content Security Policy|violates.*directive/i.test(m.text()))(capturing?screenshotStyleBlocks:violations).push(m.text());});
 async function snapshot(options){capturing=true;try{await p.screenshot(options);}finally{capturing=false;}}
 async function audit(label){
  await p.evaluate(axe);
  const d=await p.evaluate(async()=>{const r=await axe.run({runOnly:['wcag2a','wcag2aa','wcag21a','wcag21aa','wcag22aa']});return{overflow:document.documentElement.scrollWidth>innerWidth,violations:r.violations.map(v=>({id:v.id,targets:v.nodes.map(n=>n.target)}))};});
  assert.equal(d.overflow,false,label+' overflow');assert.deepEqual(d.violations,[],label+' accessibility');result[label]=d;
 }
 async function checkEvidence(eventId,heading){
  await p.locator('#run-event-check').click();
  await p.locator('#event-check-output h3, #event-check-output button').first().waitFor();
  const reload=p.getByRole('button',{name:'Reload this report',exact:true});
  if(await reload.count()){
   await Promise.all([p.waitForNavigation({waitUntil:'networkidle'}),reload.click()]);
   await p.locator('#event-list [data-event="'+eventId+'"]').click();await p.locator('#run-event-check').click();
   result.expiredReportReloads=(result.expiredReportReloads||0)+1;
  }
  await p.locator('#event-check-output').getByRole('heading',{name:heading,exact:true}).waitFor();
 }
 async function navigate(q){const response=await p.goto(path(q),{waitUntil:'networkidle',timeout:60000});assert.equal(response.status(),200);await p.locator('#view-workspace:visible').waitFor();}
 try{
  await p.goto('/',{waitUntil:'networkidle'});await p.locator('#view-landing:visible').waitFor();await audit('landing');
  const spcx=cases.spcx.query;await navigate(spcx);
  const data=await p.locator('#memetrail-bootstrap').textContent().then(JSON.parse);
  assert.equal(data.report.story.mint,spcx.mint);assert.match(data.report.story.reportHash,/^[a-f0-9]{64}$/);
  const chart=await p.locator('#main-chart').boundingBox();result.chartTop=chart.y;
  assert(chart.y<(width>=1024?380:650),'chart enters first viewport');
  assert.equal(await p.locator('#event-list [data-event]').count(),data.report.eventIndex.length);
  assert.equal(requests.some(u=>u.includes('/v1/stories/window')),false,'server bootstrap must avoid second lookup');
  await p.locator('[data-filter=price_move]').click();assert.equal(await p.locator('#event-list [data-event]').count(),0);
  await p.locator('[data-filter=all]').click();await p.locator('#mode-line').click();await p.locator('#scale-log').click();
  assert.equal(await p.locator('#scale-log').getAttribute('aria-pressed'),'true');assert((await p.locator('#main-chart').innerHTML()).includes('<path'));
  await p.locator('#mode-candle').click();await p.locator('#scale-linear').click();
  await p.locator('#pb-slider').evaluate(el=>{el.value=1;el.dispatchEvent(new Event('input',{bubbles:true}));});
  assert.equal(await p.locator('#event-list [data-event]').count(),0);
  await p.locator('#pb-reset').click();
  await p.locator('#pb-toggle').click();assert.equal(await p.locator('#pb-toggle').getAttribute('aria-pressed'),'true');
  await p.locator('#pb-toggle').click();await p.locator('#pb-reset').click();
  const marker=p.locator('.chart-marker').first();await marker.focus();await p.keyboard.press('Enter');
  await p.locator('#evidence-backdrop.open').waitFor();
  assert(await p.locator('#app-main').evaluate(el=>el.inert));
  await p.keyboard.press('Shift+Tab');assert(await p.locator('#evidence-backdrop').evaluate(el=>el.contains(document.activeElement)));
  await checkEvidence(await p.locator('#ev-id').innerText(),'Transaction context checked');
  const check=await p.locator('#event-check-output').innerText();
  assert(check.includes('usd valuation unverified'));assert(check.includes('reported token amount passed'));assert(check.includes('swap instruction unverified'));
  await audit('evidence');await snapshot({path:'/out/'+engine+'-'+width+'-evidence.png'});
  await p.keyboard.press('Escape');assert.equal(await p.locator('#evidence-backdrop.open').count(),0);
  assert(await p.locator('.chart-marker').first().evaluate(el=>el===document.activeElement),'inspector restores keyboard focus');result.realRpc=true;
  const downloadPromise=p.waitForEvent('download');await p.locator('#btn-export').click();const download=await downloadPromise;assert.equal(await download.failure(),null);
  const chunks=[];for await(const chunk of await download.createReadStream())chunks.push(chunk);
  const receipt=JSON.parse(Buffer.concat(chunks));assert.equal(receipt.reportHash,data.report.story.reportHash);assert(!receipt.candles&&!receipt.baselineCandles&&!receipt.trades);assert(receipt.receiptHash.match(/^[a-f0-9]{64}$/));result.actualDownload=true;
  await p.locator('#btn-share').click();const shared=await p.locator('#share-url').inputValue();assert.equal(new URL(shared).searchParams.get('pool'),spcx.pool);assert.equal(new URL(shared).hash,'#report='+data.report.story.reportHash);
  await p.locator('#copy-share').click();assert((await p.locator('#copy-status').innerText()).length>0);await p.keyboard.press('Escape');
  assert.equal(await p.evaluate(()=>JSON.parse(localStorage.getItem('memetrail.queries.v1'))[0].pool),spcx.pool);
  await p.locator('#btn-history').click();assert((await p.locator('#modal-body').innerText()).includes('SPCX'));await p.keyboard.press('Escape');
  await audit('workspace');await snapshot({path:'/out/'+engine+'-'+width+'-workspace.png'});
  // Changing only the time window must keep this exact pool.
  if(width<1024){
   await p.locator('#mobile-window').click();await p.locator('#mobile-hours').selectOption('12');
   await Promise.all([p.waitForURL(u=>u.searchParams.get('hours')==='12'),p.getByRole('button',{name:'Read window',exact:true}).click()]);
  }else{
   await Promise.all([p.waitForURL(u=>u.searchParams.get('hours')==='12'),p.locator('[data-hours="12"]').click()]);
  }
  await p.waitForLoadState('networkidle');assert.equal(new URL(p.url()).searchParams.get('pool'),spcx.pool);
  assert((await p.locator('#ws-coverage-bar').innerText()).includes('12/12h baseline'));
  await p.locator(width<1024?'#mobile-change-mint':'#btn-change-mint').click();
  await p.locator('#landing-mint').fill(cases.spcx.calculationQuery.mint);assert.equal(await p.locator('#landing-pool').inputValue(),'');
  await p.locator('#landing-hours').selectOption('24');
  await Promise.all([p.waitForURL(u=>u.searchParams.get('mint')===cases.spcx.calculationQuery.mint),p.getByRole('button',{name:'Investigate mint',exact:true}).click()]);
  await p.waitForLoadState('networkidle');await p.locator('#view-workspace:visible').waitFor();
  const satData=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
  const fact=satData.eventIndex.find(e=>e.kind==='price_move');assert(fact);
  await p.locator('#event-list [data-event="'+fact.eventId+'"]').click();await checkEvidence(fact.eventId,'Calculation checked · source observations');
  await p.keyboard.press('Escape');result.sourceCalculation=true;
  await p.locator(width<1024?'[data-mobile-tab=compare]':'#btn-go-compare').click();
  await p.locator('#compare-picker select[name=poolA]').selectOption(satData.markets[0].address);
  await p.locator('#compare-picker select[name=poolB]').selectOption(satData.markets[1].address);
  await p.locator('#compare-picker select[name=poolC]').selectOption(satData.markets[2].address);
  await Promise.all([p.waitForURL(/\/compare\?/),p.locator('#compare-picker').getByRole('button',{name:'Compare pools',exact:true}).click()]);
  await p.waitForLoadState('networkidle');assert.equal(await p.locator('#compare-tbody tr').count(),3);
  const comp=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
  for(const row of comp.rows)if(row.story&&!row.story.candles.length)assert((await p.locator('[data-compared-pool="'+row.pool+'"]').innerText()).includes('Unavailable'));
  await audit('comparison');await snapshot({path:'/out/'+engine+'-'+width+'-comparison.png'});
  await p.locator('#btn-edit-compare').click();await p.locator('#compare-picker select[name=poolC]').selectOption('');
  await Promise.all([p.waitForURL(u=>!u.searchParams.get('poolC')),p.locator('#compare-picker').getByRole('button',{name:'Compare pools',exact:true}).click()]);
  await p.waitForLoadState('networkidle');assert.equal(await p.locator('#compare-tbody tr').count(),2);
  await p.getByRole('link',{name:'Inspect pool',exact:true}).first().click();await p.waitForLoadState('networkidle');await p.locator('#view-workspace:visible').waitFor();
  assert(new URL(p.url()).searchParams.get('pool'));result.twoAndThreePools=true;
  assert.deepEqual(errors,[]);assert.deepEqual(violations,[]);
  assert(requests.every(u=>new URL(u).origin===new URL(base).origin),'no external asset requests');
  result.pass=true;result.noExternalAssets=true;result.noAppCspViolations=true;result.automationScreenshotStyleBlocks=screenshotStyleBlocks.length;
 }catch(e){result.failure=e.stack;result.errors=errors;result.csp=violations;result.cspEvents=await p.evaluate(()=>window.__csp);await snapshot({path:'/out/'+engine+'-'+width+'-failure.png'}).catch(()=>{});process.exitCode=1;}
 finally{fs.writeFileSync('/out/'+engine+'-'+width+'.json',JSON.stringify(result,null,2));console.log(JSON.stringify(result));await browser.close();}
})();
