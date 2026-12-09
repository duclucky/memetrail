const fs=require("fs"),assert=require("node:assert/strict");
const pw=require(process.env.PLAYWRIGHT_MODULE_PATH||"playwright");
const axe=fs.readFileSync(process.env.AXE_SOURCE||require.resolve("axe-core/axe.min.js"),"utf8");
const engine=process.env.ENGINE||"chromium",width=Number(process.env.WIDTH||1440),base=process.env.BASE_URL;
(async()=>{
 const browser=await pw[engine].launch();
 try{
  const context=await browser.newContext({baseURL:base,viewport:{width,height:1080},reducedMotion:"reduce",hasTouch:width<720});
  const page=await context.newPage(),errors=[],requests=[];
  page.on("pageerror",e=>errors.push(String(e)));
  page.on("request",r=>requests.push(r.url()));
  await page.goto("/",{waitUntil:"networkidle"});
  await page.evaluate(()=>document.fonts.ready);
  assert.equal(await page.locator("[data-lab-reveal]").count(),4);
  const geometry=await page.evaluate(()=>{
   const box=e=>{const b=e.getBoundingClientRect();return{x:b.x,y:b.y,w:b.width,h:b.height}};
   return [...document.querySelectorAll(".lab-card")].map(c=>({card:box(c),panel:box(c.querySelector(".lab-panel")),copy:box(c.querySelector(".lab-copy"))}));
  });
  if(width>=1244){
   assert(geometry[0].panel.x<geometry[0].copy.x);
   assert(Math.abs(geometry[0].panel.y-geometry[0].copy.y)<110);
   assert(Math.abs(geometry[1].card.y-geometry[2].card.y)<2);
   assert(geometry[1].card.x<geometry[2].card.x);
   assert(geometry[3].panel.x>geometry[3].copy.x);
  }else{
   for(const g of geometry)assert(g.copy.y>=g.panel.y+g.panel.h-1);
  }
  await page.evaluate(axe);
  const audit=await page.evaluate(async()=>{
   const result=await axe.run({runOnly:["wcag2a","wcag2aa","wcag21a","wcag21aa","wcag22aa"]});
   return{violations:result.violations.map(v=>({id:v.id,targets:v.nodes.map(n=>n.target)})),overflow:document.documentElement.scrollWidth>innerWidth,
    background:getComputedStyle(document.body).backgroundColor,
    fonts:["News","InterV","Mono"].map(f=>({family:f,loaded:document.fonts.check("16px "+f)})),
    animations:document.getAnimations().filter(a=>a.playState==="running").length};
  });
  assert.deepEqual(audit.violations,[]);assert.equal(audit.overflow,false);
  assert.equal(audit.background,"rgb(15, 17, 18)");assert.equal(audit.animations,0);
  assert(audit.fonts.every(x=>x.loaded));
  assert(requests.every(u=>new URL(u).origin===new URL(base).origin),"fonts and assets must stay self hosted");
  for(const href of await page.locator(".lab-button").evaluateAll(nodes=>nodes.map(n=>n.getAttribute("href")))){
   assert.equal(await page.locator(href).count(),1,"CTA target exists: "+href);
  }
  await page.locator(".lab-hero-actions").getByRole("link",{name:"EXPLORE A TOKEN",exact:true}).click();
  await page.locator("#story-mint").focus();assert.equal(await page.locator("#story-mint").evaluate(n=>n===document.activeElement),true);
  await page.evaluate(()=>{document.activeElement?.blur();scrollTo(0,0)});
  await page.screenshot({path:"/out/"+engine+"-"+width+"-landing.png",fullPage:true});
  if(width===1440)await page.screenshot({path:"/out/"+engine+"-1440-1080.png"});
  await context.close();
  const motion=await browser.newContext({baseURL:base,viewport:{width,height:1080},reducedMotion:"no-preference"});
  const m=await motion.newPage();await m.goto("/",{waitUntil:"networkidle"});
  for(const c of await m.locator(".lab-card").all()){await c.scrollIntoViewIfNeeded();await m.waitForTimeout(150)}
  await m.evaluate(()=>{window.__labMotionChanged=new Promise(resolve=>matchMedia("(prefers-reduced-motion: reduce)").addEventListener("change",e=>{if(e.matches)resolve(true)},{once:true}));});
  await m.emulateMedia({reducedMotion:"reduce"});
  assert.equal(await m.evaluate(()=>window.__labMotionChanged),true);
  await m.waitForFunction(()=>document.getAnimations().every(a=>a.playState!=="running"),{},{timeout:500});
  const active=await m.evaluate(()=>document.getAnimations().filter(a=>a.playState==="running").map(a=>({type:a.constructor.name,name:a.animationName,target:a.effect?.target?.getAttribute("class"),reduce:matchMedia("(prefers-reduced-motion: reduce)").matches})));
  assert.equal(active.length,0,JSON.stringify(active));
  assert.equal(await m.locator(".lab-card.is-in-view").count(),4);
  await motion.close();
  const nojs=await browser.newContext({baseURL:base,javaScriptEnabled:false,viewport:{width,height:1080}});
  const n=await nojs.newPage();await n.goto("/");assert.equal(await n.locator(".lab-card:visible").count(),4);
  assert.equal(await n.locator("#story-mint").isVisible(),true);await nojs.close();
  assert.deepEqual(errors,[]);
  const out={pass:true,engine,width,height:1080,geometry,...audit,selfHostedAssets:true,ctaTargets:true,reducedMotion:true,dynamicReducedMotion:true,noJs:true};
  fs.writeFileSync("/out/"+engine+"-"+width+"-visual.json",JSON.stringify(out,null,2));console.log(JSON.stringify(out));
 }finally{await browser.close()}
})().catch(e=>{console.error(e.stack||String(e));process.exitCode=1});
