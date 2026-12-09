const fs=require('fs'),assert=require('node:assert/strict'),pw=require('playwright');
const path=require('node:path');
const base=process.env.BASE_URL,output=process.env.TEST_OUTPUT;
if(!base||!output)throw new Error('BASE_URL and TEST_OUTPUT are required.');
const origin=new URL(base);if(!['http:','https:'].includes(origin.protocol)||origin.username||origin.password||origin.pathname!=='/'||origin.search||origin.hash)throw new Error('BASE_URL must be an origin without credentials.');
const out=path.resolve(output);fs.mkdirSync(path.join(out,'review'),{recursive:true});
(async()=>{
 const engine=process.env.ENGINE||'chromium',width=Number(process.env.WIDTH||1440),errors=[],requests=[],result={engine,width,pass:false};
 const b=await pw[engine].launch();
 const c=await b.newContext({viewport:{width,height:1000},reducedMotion:'no-preference'}),p=await c.newPage();p.on('pageerror',e=>errors.push(e.message));p.on('request',r=>requests.push(new URL(r.url()).pathname));p.setDefaultTimeout(15000);
 try{
  await p.goto(base+'/',{waitUntil:'networkidle'});assert.equal(await p.locator('h1').innerText(),'Trace the move.\nRead the trail.');
  const skip=p.locator('body > .skip');assert((await skip.boundingBox()).y<0);await p.keyboard.press('Tab');assert(await skip.evaluate(e=>e===document.activeElement));assert((await skip.boundingBox()).y>=0);await skip.evaluate(e=>e.blur());result.keyboardSkipLink=true;
  await p.locator('.signal-art').scrollIntoViewIfNeeded();await p.waitForTimeout(2200);
  const engineKind=await p.locator('.signal-art').getAttribute('data-engine');result.heroEngine=engineKind;
  if(engineKind==='webgl'){
   await p.waitForTimeout(4500);const before=Number(await p.locator('.signal-art').getAttribute('data-frame'));await p.waitForTimeout(1000);const after=Number(await p.locator('.signal-art').getAttribute('data-frame'));assert(after>before+1);result.animationFramesAdvanced=after-before;
   await p.emulateMedia({reducedMotion:'reduce'});await p.waitForTimeout(600);
   await p.waitForFunction(()=>document.querySelector('.signal-art').dataset.motion==='paused');const frozen=await p.locator('.signal-art').getAttribute('data-phase');await p.waitForTimeout(600);assert.equal(await p.locator('.signal-art').getAttribute('data-phase'),frozen);result.reducedMotionPaused=true;
   await p.emulateMedia({reducedMotion:'no-preference'});await p.waitForTimeout(300);
   await p.evaluate(()=>window.scrollTo(0,document.body.scrollHeight));await p.waitForTimeout(500);
   await p.waitForFunction(()=>document.querySelector('.signal-art').dataset.motion==='paused');const off=await p.locator('.signal-art').getAttribute('data-phase');await p.waitForTimeout(600);assert.equal(await p.locator('.signal-art').getAttribute('data-phase'),off);result.offscreenPaused=true;
  }else{assert.equal(await p.locator('.signal-fallback').count(),1);result.fallbackVisible=await p.locator('.signal-fallback').isVisible();const first=await p.locator('.signal-fallback').evaluate(e=>getComputedStyle(e).transform);await p.waitForTimeout(600);assert.notEqual(await p.locator('.signal-fallback').evaluate(e=>getComputedStyle(e).transform),first);result.fallbackMotion=true;await p.emulateMedia({reducedMotion:'reduce'});assert.equal(await p.locator('.signal-fallback').evaluate(e=>getComputedStyle(e).animationName),'none');}
  await p.emulateMedia({reducedMotion:'reduce'});await p.waitForTimeout(300);await p.evaluate(()=>window.scrollTo(0,0));await p.screenshot({path:out+'/review/home-'+engine+'-'+width+'.png'});
  const routes=[['/stories','Investigate a token'],['/compare','Compare pools'],['/history','Your investigations'],['/docs','MemeTrail documentation'],['/docs/getting-started','Your first investigation'],['/docs/methodology','How events are detected'],['/docs/data-quality','Read the limits'],['/docs/api','API and MCP']];
  result.pages=[];
  for(const [route,title] of routes){
   const index=requests.length;const r=await p.goto(base+route,{waitUntil:'networkidle'});assert.equal(r.status(),200);assert.equal(await p.locator('h1').innerText(),title);assert.equal(await p.locator('#signal-core').count(),0);
   assert(!requests.slice(index).some(x=>x.includes('/vendor/three')||x==='/assets/technical.js'));assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false,route+' overflows');result.pages.push(route);
  }
  await p.screenshot({path:out+'/review/docs-'+engine+'-'+width+'.png'});
  if(width<800){
   await p.locator('.site-mobile-menu summary').click();await p.locator('.site-mobile-menu nav').getByRole('link',{name:'History',exact:true}).click();await p.waitForURL('**/history');result.mobileMenuNavigation=true;
  }else{await p.getByRole('navigation',{name:'Main navigation',exact:true}).getByRole('link',{name:'History',exact:true}).click();await p.waitForURL('**/history');result.desktopNavigation=true;}
  await p.locator('#clear-page-history').click();assert((await p.locator('#history-page-status').innerText()).includes('cleared'));assert.equal(await p.locator('.history-entry').count(),0);
  const nojs=await b.newContext({javaScriptEnabled:false,viewport:{width,height:1000}}),np=await nojs.newPage();
  for(const [route,title] of routes.filter(x=>x[0]!='/history')){assert.equal((await np.goto(base+route)).status(),200);assert.equal(await np.locator('h1').innerText(),title);}
  await nojs.close();result.noJsDocsAndStartForms=true;assert.deepEqual(errors,[]);result.pass=true;
 }catch(e){result.failure=e.message;await p.emulateMedia({reducedMotion:'reduce'}).catch(()=>{});await p.screenshot({path:out+'/review/failure-'+engine+'-'+width+'.png',timeout:5000}).catch(()=>{});process.exitCode=1;}
 finally{result.pageErrors=errors;fs.writeFileSync(out+'/static-'+engine+'-'+width+'.json',JSON.stringify(result,null,2));console.log(JSON.stringify(result));await b.close();}
})();
