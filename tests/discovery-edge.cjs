const fs=require('fs'),assert=require('node:assert/strict'),pw=require('/deps/node_modules/playwright');
const base=process.env.BASE_URL||'http://memetrail-discovery-app:3000';
(async()=>{
 const b=await pw.chromium.launch(),result={pass:false},c=await b.newContext({baseURL:base,viewport:{width:320,height:844}});let p=await c.newPage();
 try{
  // Actual empty search, not an injected example response.
  const empty='MemeTrailNoMatch1796710000';
  const response=await p.goto('/discover?'+new URLSearchParams({query:empty,network:'solana'}),{waitUntil:'networkidle',timeout:60000});assert.equal(response.status(),200);
  const data=JSON.parse(await p.locator('#memetrail-bootstrap').textContent()).discovery;assert.equal(data.items.length,0);
  await p.getByRole('heading',{name:'No tokens returned',exact:true}).waitFor();assert.equal(await p.locator('.discovery-token').count(),0);
  assert.equal(await p.locator('#discovery-query').inputValue(),empty);result.realEmptySearch=true;
  // Real unsupported-network response preserves search; no provider request required.
  assert.equal((await p.goto('/discover?query=BONK&network=eth',{waitUntil:'networkidle'})).status(),400);
  assert.equal(await p.locator('#discovery-query').inputValue(),'BONK');assert.equal(await p.locator('.discovery-token').count(),0);result.real400=true;
  const nojs=await b.newContext({baseURL:base,javaScriptEnabled:false,viewport:{width:390,height:844}}),np=await nojs.newPage();
  assert.equal((await np.goto('/discover?query=BONK&network=solana',{waitUntil:'networkidle',timeout:60000})).status(),200);
  assert(await np.getByRole('link',{name:'Investigate last 24 closed hours',exact:true}).count()>0);
  assert((await np.locator('body').innerText()).includes('Bonk'));result.noJsRealSearch=true;await nojs.close();
  // Same dedicated search budget applies to API and HTML requests.
  for(let i=0;i<7;i++)await p.request.get('/v1/discovery?query=BONK&network=eth');
  assert.equal((await p.goto('/discover?query=BONK&network=solana',{waitUntil:'networkidle'})).status(),429);
  assert.equal(await p.locator('#discovery-query').inputValue(),'BONK');assert((await p.locator('#status-banner').innerText()).includes('Wait one minute'));result.real429=true;
  await c.close();
  result.pass=true;
 }catch(e){result.failure=e.stack;process.exitCode=1;}
 finally{fs.writeFileSync('/out/discovery-edge.json',JSON.stringify(result,null,2));console.log(JSON.stringify(result));await b.close();}
})();
