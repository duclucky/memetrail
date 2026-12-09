const fs=require('fs'),assert=require('node:assert/strict'),pw=require('/deps/node_modules/playwright');
const base=process.env.BASE_URL,engine=process.env.ENGINE||'chromium',width=Number(process.env.WIDTH||1440),axe=fs.readFileSync('/deps/node_modules/axe-core/axe.min.js','utf8');
(async()=>{
 const b=await pw[engine].launch(),c=await b.newContext({baseURL:base,viewport:{width,height:1080},reducedMotion:'reduce'}),p=await c.newPage();p.setDefaultTimeout(15000);
 const out={engine,width,pass:false},errors=[],requests=[],csp=[],capture=[];let capturing=false;
 p.on('pageerror',e=>errors.push(String(e)));p.on('request',r=>requests.push(r.url()));p.on('console',m=>{if(m.type()==='error'&&/Content Security Policy|violates.*directive|Refused to apply a stylesheet/.test(m.text()))(capturing?capture:csp).push(m.text());});
 async function audit(label){await p.evaluate(axe);const r=await p.evaluate(async()=>{const a=await axe.run({runOnly:['wcag2a','wcag2aa','wcag21a','wcag21aa','wcag22aa']});return{overflow:document.documentElement.scrollWidth>innerWidth,violations:a.violations.map(x=>({id:x.id,nodes:x.nodes.map(n=>n.target)}))};});out[label]=r;assert(!r.overflow);assert.deepEqual(r.violations,[]);}
 async function shot(name,fullPage=false){capturing=true;try{await p.screenshot({path:'/out/'+engine+'-'+width+'-'+name+'.png',fullPage});}finally{capturing=false;}}
 try{
  assert.equal((await p.goto('/',{waitUntil:'networkidle'})).status(),200);await p.locator('#view-landing:visible').waitFor();await p.evaluate(()=>document.fonts.ready);
  const styles=await p.evaluate(()=>({background:getComputedStyle(document.body).backgroundColor,font:getComputedStyle(document.querySelector('.landing-title')).fontFamily,titleSize:parseFloat(getComputedStyle(document.querySelector('.landing-title')).fontSize),accent:getComputedStyle(document.querySelector('.landing-actions .btn-primary')).backgroundColor,heroColumns:getComputedStyle(document.querySelector('.landing-stage')).gridTemplateColumns}));
  assert.equal(styles.background,'rgb(0, 0, 0)');assert.equal(styles.accent,'rgb(180, 223, 255)');assert(styles.font.includes('Geist'));assert(styles.titleSize>=42);out.referenceStyles=styles;
  await audit('home');await shot('home');await shot('full-home',true);
  await p.locator('.landing-actions a[href="#token-search"]').click();await p.waitForFunction(()=>document.activeElement?.id==='discovery-query');out.startFocus=true;
  const art=p.locator('.signal-art');await art.scrollIntoViewIfNeeded();await p.waitForFunction(()=>['webgl','fallback'].includes(document.querySelector('.signal-art').dataset.engine));const activeEngine=await art.getAttribute('data-engine');if(activeEngine==='fallback'){out.webglUnavailable=await p.evaluate(()=>!document.createElement('canvas').getContext('webgl2'));assert(out.webglUnavailable,'fallback requires an actual unavailable WebGL2 context');assert.equal(await p.locator('.signal-fallback').evaluate(el=>getComputedStyle(el).opacity),'1');out.staticFallbackVisible=true;}if(activeEngine==='webgl'){assert.equal(await art.getAttribute('data-three'),'187');out.webglRevision=187;await p.evaluate(()=>window.scrollTo(0,0));await shot('home');await art.scrollIntoViewIfNeeded();
  await p.waitForTimeout(120);const before=await art.getAttribute('data-frame');await p.waitForTimeout(120);assert.equal(await art.getAttribute('data-frame'),before,'reduced motion keeps core still');out.reducedMotionStill=true;
  await p.emulateMedia({reducedMotion:'no-preference'});await p.waitForTimeout(200);const moving=await art.getAttribute('data-frame');await p.waitForTimeout(200);assert.notEqual(await art.getAttribute('data-frame'),moving);out.motionRuns=true;
  await p.locator('#method').scrollIntoViewIfNeeded();await p.waitForFunction(()=>{const r=document.querySelector('.signal-art').getBoundingClientRect();return r.bottom<=0||r.top>=innerHeight;});await p.waitForTimeout(150);const off=await art.getAttribute('data-frame');await p.waitForTimeout(120);assert.equal(await art.getAttribute('data-frame'),off);out.offscreenStops=true;
  }
  await p.emulateMedia({reducedMotion:'reduce'});await p.locator('#how-it-works').scrollIntoViewIfNeeded();await audit('method');await shot('method');
  assert(requests.every(u=>new URL(u).origin===new URL(base).origin));assert.deepEqual(errors,[]);assert.deepEqual(csp,[]);out.noExternalRuntimeRequests=true;out.captureOnlyCspBlocks=capture.length;out.pass=true;
 }catch(e){out.failure=e.stack;out.errors=errors;out.csp=csp;await shot('failure').catch(()=>{});process.exitCode=1;}
 finally{fs.writeFileSync('/out/'+engine+'-'+width+'.json',JSON.stringify(out,null,2));console.log(JSON.stringify(out));await b.close();}
})();
