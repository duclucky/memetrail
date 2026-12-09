const pw=require('/deps/node_modules/playwright'),fs=require('fs'),assert=require('node:assert/strict'),crypto=require('node:crypto');
const base=process.env.BASE_URL||'http://memetrail-stitch-app:3000',cases=JSON.parse(fs.readFileSync('/cases.json','utf8')),axe=fs.readFileSync('/deps/node_modules/axe-core/axe.min.js','utf8');
const q=cases.spcx.query,path='/stories?'+new URLSearchParams(q);
const canonical=v=>Array.isArray(v)?v.map(canonical):v&&typeof v==='object'?Object.fromEntries(Object.keys(v).sort().map(k=>[k,canonical(v[k])])):v;
(async()=>{
 const b=await pw.chromium.launch(),result={pass:false},errors=[];let p;
 try{
  // Narrowest supported width; reduced motion and every major disclosure.
  const c=await b.newContext({baseURL:base,viewport:{width:320,height:844},reducedMotion:'reduce'});
  p=await c.newPage();p.on('pageerror',e=>errors.push(String(e)));
  await p.goto(path,{waitUntil:'networkidle',timeout:60000});await p.locator('#view-workspace:visible').waitFor();
  await p.locator('[data-mobile-tab=summary]').click();assert.equal(await p.locator('#ws-metrics .metric-box:visible').count(),4);
  await p.locator('[data-mobile-tab=timeline]').click();assert.equal(await p.locator('#ws-metrics .metric-box:visible').count(),1);
  await p.locator('#source-details>summary').click();
  await p.getByText('Exact visible candles · USD',{exact:true}).click();
  const data=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).report.story;
  assert((await p.locator('#source-details').innerText()).includes(data.candles[0].open));
  await p.evaluate(axe);const audit=await p.evaluate(async()=>{const r=await axe.run({runOnly:['wcag2a','wcag2aa','wcag21a','wcag21aa','wcag22aa']});return {overflow:document.documentElement.scrollWidth>innerWidth,violations:r.violations.map(v=>({id:v.id,nodes:v.nodes.map(n=>n.target)}))};});
  assert.equal(audit.overflow,false);assert.deepEqual(audit.violations,[]);result.narrow320=audit;
  await p.screenshot({path:'/out/narrow320.png'});
  // Actual downloaded receipt retains backend's canonical hash.
  const dl=p.waitForEvent('download');await p.locator('#btn-export').click();const d=await dl,chunks=[];for await(const chunk of await d.createReadStream())chunks.push(chunk);
  const receipt=JSON.parse(Buffer.concat(chunks)),hash=receipt.receiptHash;delete receipt.receiptHash;
  assert.equal(crypto.createHash('sha256').update(JSON.stringify(canonical(receipt))).digest('hex'),hash);result.exactExportHash=true;
  // Source metadata/hash warnings, not fictitious frozen snapshots.
  await p.evaluate(()=>{location.hash='report='+'0'.repeat(64);});await p.locator('#status-banner').getByText(/analysis version/).waitFor();result.changedHashWarning=true;
  // HTTP409 is a deliberately injected transport test; never a fake live PASS.
  await p.route('**/v1/stories/verify?**',r=>r.fulfill({status:409,contentType:'application/json',body:JSON.stringify({error:{message:'Report binding expired; reload the report.'}})}));
  await p.locator('#event-list [data-event]').first().click();await p.locator('#run-event-check').click();
  await p.getByRole('button',{name:'Reload this report',exact:true}).waitFor();
  assert.equal(await p.locator('#event-check-output h3').count(),0);await p.keyboard.press('Escape');
  await p.unroute('**/v1/stories/verify?**');result.injected409Recovery=true;
  // Offline transport retains report and retry action.
  await p.route('**/v1/stories/verify?**',r=>r.abort());
  await p.locator('#event-list [data-event]').first().click();await p.locator('#run-event-check').click();
  await p.locator('#event-check-output').getByText(/did not complete/).waitFor();assert.equal(await p.locator('#run-event-check').isEnabled(),true);
  await p.keyboard.press('Escape');await p.unroute('**/v1/stories/verify?**');result.injectedNetworkRecovery=true;
  // Real invalid-network server response; preserve query and avoid a provider call.
  const bad='/stories?'+new URLSearchParams({...q,network:'ethereum'});
  const r=await p.goto(bad,{waitUntil:'networkidle'});assert.equal(r.status(),400);
  assert.equal(await p.locator('#landing-mint').inputValue(),q.mint);assert.equal(await p.locator('#landing-pool').inputValue(),q.pool);
  assert.equal(await p.locator('#landing-end').inputValue(),q.endUtc);result.real400InputPreservation=true;
  await c.close();
  // Storage unavailable: still read/share/export, no substituted observations.
  const denied=await b.newContext({baseURL:base,viewport:{width:390,height:844}});
  await denied.addInitScript(()=>{Object.defineProperty(Storage.prototype,'getItem',{value(){throw new Error('denied')}});Object.defineProperty(Storage.prototype,'setItem',{value(){throw new Error('denied')}});});
  p=await denied.newPage();await p.goto(path,{waitUntil:'networkidle'});await p.locator('#view-workspace:visible').waitFor();
  await p.locator('#btn-history').click();assert((await p.locator('#modal-body').innerText()).includes('unavailable'));
  await p.keyboard.press('Escape');await p.locator('#btn-share').click();assert((await p.locator('#share-url').inputValue()).includes(q.pool));result.storageDenied=true;
  await denied.close();
  // JavaScript-off reports and forms remain server-rendered and usable.
  const nojs=await b.newContext({baseURL:base,javaScriptEnabled:false,viewport:{width:390,height:844}});
  p=await nojs.newPage();assert.equal((await p.goto(path,{waitUntil:'networkidle'})).status(),200);
  assert.equal(await p.locator('[data-story-result]:visible').count(),1);
  assert.equal(await p.getByRole('link',{name:'Download sourced report',exact:true}).count(),1);
  await p.locator('.story-lookup-options>summary').click();assert.equal(await p.locator('#story-mint').inputValue(),q.mint);result.noJavaScript=true;
  await nojs.close();
  const partial=await b.newContext({baseURL:base,viewport:{width:390,height:844}});p=await partial.newPage();
  const good=cases.comparison.rows.filter(r=>r.observedHours>0);
  const cq={...cases.comparison.query,poolA:good[0].pool,poolB:good[1].pool,poolC:'EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v'};
  assert.equal((await p.goto('/compare?'+new URLSearchParams(cq),{waitUntil:'networkidle'})).status(),200);
  assert.equal(await p.locator('#compare-tbody tr').count(),3);
  assert.equal(await p.getByRole('link',{name:'Inspect pool',exact:true}).count(),2);
  assert((await p.locator('#compare-tbody').innerText()).includes('Other selected pools remain usable'));
  result.realPartialComparison=true;await partial.close();
  const limited=await b.newContext({baseURL:base,viewport:{width:390,height:844}});p=await limited.newPage();
  const invalid='/stories?'+new URLSearchParams({...q,network:'ethereum'});
  let last;for(let i=0;i<7;i++)last=await p.request.get(invalid);
  assert.equal(last.status(),429);
  const html=await last.text();assert(html.includes('memetrail-bootstrap'));
  assert.equal((await p.goto(invalid,{waitUntil:'networkidle'})).status(),429);
  await p.locator('#view-landing:visible').waitFor();assert.equal(await p.locator('#landing-pool').inputValue(),q.pool);assert((await p.locator('#status-banner').innerText()).includes('one minute'));result.real429ServerPreservesPool=true;
  await limited.close();assert.deepEqual(errors,[]);result.pass=true;
 }catch(e){result.failure=e.stack;result.errors=errors;process.exitCode=1;if(p)await p.screenshot({path:'/out/edge-failure.png'}).catch(()=>{});}
 finally{fs.writeFileSync('/out/edge.json',JSON.stringify(result,null,2));console.log(JSON.stringify(result));await b.close();}
})();
