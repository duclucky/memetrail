const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict'),pw=require('playwright');
const base=process.env.BASE_URL,output=process.env.TEST_OUTPUT;
if(!base||!output)throw Error('BASE_URL and TEST_OUTPUT required');
const origin=new URL(base);if(origin.pathname!=='/'||origin.search||origin.hash||origin.username||origin.password)throw Error('Use an origin without credentials');
const engine=process.env.ENGINE||'chromium',width=Number(process.env.WIDTH||1258),phase=process.env.PHASE||'candidate';
fs.mkdirSync(output,{recursive:true});
(async()=>{
 const browser=await pw[engine].launch(),context=await browser.newContext({viewport:{width,height:900},reducedMotion:'reduce'}),page=await context.newPage(),errors=[];
 page.on('pageerror',e=>errors.push(e.message));page.setDefaultTimeout(20000);
 const replay=process.env.HEADER_REPLAY?JSON.parse(fs.readFileSync(process.env.HEADER_REPLAY)):null;
 async function replayDocuments(ctx){if(replay)await ctx.route('**/*',async route=>{const request=route.request(),url=new URL(request.url()),key=url.pathname+url.search;
  if(request.isNavigationRequest()&&url.origin===origin.origin&&replay[key])return route.fulfill({status:200,contentType:'text/html',body:fs.readFileSync(replay[key],'utf8')});
  return route.continue();
 });}
 await replayDocuments(context);
 const result={engine,width,phase,pass:false,documentMode:replay?'captured-source-replay':'live-serving',pages:[]},labels=['Home','Discover','Investigate','Compare','History','Docs'];
 try{
  const routes=[['/','Home'],['/discover','Discover'],['/stories','Investigate'],['/compare','Compare'],['/history','History'],['/docs','Docs']];
  if(process.env.HEADER_CASES){const cases=JSON.parse(fs.readFileSync(process.env.HEADER_CASES));for(const key of ['story','compare'])if(cases[key])routes.push([cases[key],key==='story'?'Investigate':'Compare']);}
  let reference;
  for(const [route,active]of routes){
   const response=await page.goto(base+route,{waitUntil:'networkidle',timeout:60000});assert.equal(response.status(),200,route);
   const header=page.locator('header.site-header');assert.equal(await header.count(),1,route+' must use shared header');
   const geometry=await header.evaluate(el=>{const r=el.getBoundingClientRect(),brand=el.querySelector('.site-brand').getBoundingClientRect();return{x:r.x,y:r.y,width:r.width,height:r.height,brandX:brand.x,brandY:brand.y,brandWidth:brand.width}});
   if(!reference)reference=geometry;else for(const k of Object.keys(reference))assert(Math.abs(geometry[k]-reference[k])<1,route+' header '+k+' shifted');
   assert.equal((await header.locator('.site-brand').innerText()).replace(/\s+/g,' '),'MEME // TRAIL');
   const nav=header.locator(width>800?'.site-navigation':'.site-mobile-menu nav');
   if(width<=800)await header.locator('summary').click();
   assert.deepEqual(await nav.locator('a').allTextContents(),labels);
   assert.deepEqual(await nav.locator('[aria-current=page]').allTextContents(),[active],route+' active link');
   if(width>800){const box=await nav.boundingBox();assert(Math.abs(width-box.x-box.width-geometry.brandX)<1,'Nav must align to right padding');}
   else{await nav.getByRole('link',{name:'Docs',exact:true}).click();await page.waitForURL('**/docs');await page.goto(base+route,{waitUntil:'networkidle'});}
   assert.equal(await page.locator('.site-header #btn-share,.site-header #btn-export').count(),0);
   assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false,route+' overflow');
   result.pages.push({route,active,geometry});
   if(active==='Investigate'&&route.includes('?')){
    const event=page.locator('#event-list [data-event]').first();
    if(await event.count()){await event.click();await page.locator('#ev-close').click();}

    const links=await page.locator('.site-header [data-nav=compare]').evaluateAll(els=>els.map(e=>e.getAttribute('href')));
    assert.equal(links.length,2);assert.equal(links[0],links[1]);assert(new URL(links[0],base).searchParams.has('endUtc'),'Contextual comparison UTC window');
    await page.locator('#btn-share').click();assert.equal(await header.evaluate(e=>e.inert),true);
    assert.equal(await page.locator('#modal-backdrop').evaluate(e=>e.inert),false);
    await page.keyboard.press('Escape');assert.equal(await header.evaluate(e=>e.inert),false);assert(await page.locator('#btn-share').evaluate(e=>e===document.activeElement));
    const download=page.waitForEvent('download');await page.locator('#btn-export').click();await download;result.reportActions=true;
    await page.screenshot({path:path.join(output,'header-'+engine+'-'+width+'.png')});
   }
  }
  const nojs=await browser.newContext({viewport:{width,height:900},javaScriptEnabled:false});await replayDocuments(nojs);const np=await nojs.newPage();
  for(const [route,active]of routes){
   await np.goto(base+route,{waitUntil:'networkidle',timeout:60000});
   const header=np.locator('header.site-header:visible');assert.equal(await header.count(),1,'No-JS '+route);
   assert.equal(await header.locator('.site-navigation a').count(),6);
   if(route.includes('?'))assert.equal(await np.locator('main.story-page:visible').count(),1);
  }
  await nojs.close();assert.deepEqual(errors,[]);result.nojs=true;result.pass=true;
 }catch(e){result.error=String(e);process.exitCode=1;}
 finally{result.pageErrors=errors;fs.writeFileSync(path.join(output,phase+'-'+engine+'-'+width+'.json'),JSON.stringify(result,null,2));console.log(JSON.stringify({pass:result.pass,error:result.error,pages:result.pages.length}));await browser.close();}
})();
