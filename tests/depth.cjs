const fs=require('fs'),assert=require('node:assert/strict'),pw=require('/deps/node_modules/playwright');
const axe=fs.readFileSync('/deps/node_modules/axe-core/axe.min.js','utf8'),cases=JSON.parse(fs.readFileSync('/cases.json','utf8'));
const base=process.env.BASE_URL||'http://memetrail-discovery-app:3000',engine=process.env.ENGINE||'chromium',width=Number(process.env.WIDTH||1440);
(async()=>{
 const b=await pw[engine].launch(),c=await b.newContext({baseURL:base,viewport:{width,height:width<500?844:1080},reducedMotion:'reduce'}),p=await c.newPage();
 p.setDefaultTimeout(25000);const result={engine,width,pass:false},errors=[],requests=[],csp=[],captureBlocks=[];let capturing=false;
 p.on('pageerror',e=>errors.push(String(e)));p.on('request',r=>requests.push(r.url()));p.on('console',m=>{if(m.type()==='error'&&/Content Security Policy|violates.*directive|Refused to apply a stylesheet/.test(m.text()))(capturing?captureBlocks:csp).push(m.text());});
 async function shot(name){capturing=true;try{await p.screenshot({path:'/out/'+engine+'-'+width+'-'+name+'.png'});}finally{capturing=false;}}
 async function audit(label){
  await p.evaluate(axe);const a=await p.evaluate(async()=>{const r=await axe.run({runOnly:['wcag2a','wcag2aa','wcag21a','wcag21aa','wcag22aa']});return{overflow:document.documentElement.scrollWidth>innerWidth,violations:r.violations.map(v=>({id:v.id,nodes:v.nodes.map(n=>n.target)}))};});
  assert.equal(a.overflow,false,label);assert.deepEqual(a.violations,[],label);result[label]=a;
 }
 try{
  assert.equal((await p.goto('/discover?query=BONK&network=solana',{waitUntil:'networkidle',timeout:60000})).status(),200);
  await p.locator('.discovery-token').first().waitFor();
  const found=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).discovery;
  assert.equal(found.network,'solana');assert.equal(found.mode,'live');assert(found.items.length>0);assert(found.poolsReturned<=20);
  assert.equal(new Set(found.items.map(i=>i.mint)).size,found.items.length);
  const firstLink=await p.locator('.discovery-token .btn').first().getAttribute('href');
  const before=requests.length;await p.locator('#discovery-query').fill('dogwifhat');await p.waitForTimeout(150);
  assert.equal(requests.length,before,'typing never sends a provider search');
  await Promise.all([p.waitForURL(u=>u.searchParams.get('query')==='dogwifhat'),p.getByRole('button',{name:'Search tokens',exact:true}).click()]);
  await p.waitForLoadState('networkidle');await p.locator('.discovery-token').first().waitFor();
  const named=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).discovery;
  assert(named.items.some(i=>/dogwifhat/i.test(i.name||'')));assert.equal(await p.locator('#discovery-query').inputValue(),'dogwifhat');
  await audit('discovery');await shot('search');
  await p.goto(firstLink,{waitUntil:'networkidle',timeout:60000});await p.locator('#view-workspace:visible').waitFor();
  const chosen=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
  assert.equal(chosen.story.mint,found.items[0].mint);assert(chosen.story.candles.length>0);result.searchToRealReport={mint:chosen.story.mint,observedHours:chosen.story.coverage.observedHours};
  // Stable historical swap case exercises source links even if the newly chosen token has no threshold event.
  await p.goto('/stories?'+new URLSearchParams(cases.spcx.query),{waitUntil:'networkidle',timeout:60000});await p.locator('#view-workspace:visible').waitFor();
  const report=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
  assert.equal(report.summary.reportHash,report.story.reportHash);
  const validIds=new Set(report.eventIndex.map(e=>e.eventId));
  for(const f of report.summary.findings)for(const ref of f.evidence){assert(validIds.has(ref.eventId));assert.equal(ref.reportHash,report.story.reportHash);assert.equal(ref.pool,report.story.pool);}
  await p.locator('#investigation-overview>summary').click();
  assert((await p.locator('#investigation-overview').innerText()).includes('USD valuation'));
  const sourceButton=p.locator('[data-summary-event]').first();const eventId=await sourceButton.getAttribute('data-summary-event');
  await sourceButton.click();await p.locator('#evidence-backdrop.open').waitFor();assert.equal(await p.locator('#ev-id').innerText(),eventId);
  await p.keyboard.press('Escape');assert(await sourceButton.evaluate(el=>el===document.activeElement));
  await audit('overview');await shot('overview');result.sourceEventBinding=true;
  // Same-hour summary on selected pools, with distinct per-pool hashes and partial spans.
  await p.goto('/compare?'+new URLSearchParams(cases.comparison.query),{waitUntil:'networkidle',timeout:60000});
  await p.locator('#view-compare:visible').waitFor();
  const comp=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report;
  assert.equal(comp.summary.selectedPools,comp.rows.length);
  assert.equal(comp.summary.observedPools,comp.rows.filter(r=>r.story?.candles.length>0).length);
  await p.locator('#comparison-overview>summary').click();
  if(comp.summary.largestHourlyDifference){assert((await p.locator('#comparison-overview').innerText()).includes(comp.summary.largestHourlyDifference.differencePercentagePoints));assert.equal(await p.locator('#comparison-overview a').count(),2);}
  assert((await p.locator('#comparison-overview').innerText()).includes('not an executable spread'));
  await audit('poolReadout');await shot('comparison');result.comparisonEvidence=true;
  assert.deepEqual(errors,[]);assert.deepEqual(csp,[]);
  assert(requests.every(u=>new URL(u).origin===new URL(base).origin));result.noExternalRequests=true;result.captureOnlyCspBlocks=captureBlocks.length;result.pass=true;
 }catch(e){result.failure=e.stack;result.pageErrors=errors;result.csp=csp;await shot('failure').catch(()=>{});process.exitCode=1;}
 finally{fs.writeFileSync('/out/'+engine+'-'+width+'.json',JSON.stringify(result,null,2));console.log(JSON.stringify(result));await b.close();}
})();
