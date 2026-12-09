const fs=require('fs'),assert=require('node:assert/strict'),pw=require('/deps/node_modules/playwright');
const cases=JSON.parse(fs.readFileSync('/cases.json')),base=process.env.BASE_URL,engine=process.env.ENGINE||'chromium',width=Number(process.env.WIDTH||1440),baseline=process.env.BASELINE==='1';
(async()=>{
 const b=await pw[engine].launch(),c=await b.newContext({baseURL:base,viewport:{width,height:900},reducedMotion:'reduce',acceptDownloads:true}),p=await c.newPage();
 p.setDefaultTimeout(15000);let out={engine,width,pass:false},errors=[];p.on('pageerror',e=>errors.push(String(e)));
 async function go(path){assert.equal((await p.goto(path,{waitUntil:'networkidle',timeout:60000})).status(),200);}
 async function boot(){return JSON.parse(await p.locator('#memetrail-bootstrap').textContent());}
 try{
  await go('/stories?'+new URLSearchParams(cases.spcx.query));
  const data=await boot(),ix=data.report.eventIndex.find(e=>e.kind==='large_observed_trade'),fact=data.report.story.facts[ix.factIndex];
  const exact=new Date(fact.at*1000).toISOString().replace('T',' ').replace('.000Z',' UTC');
  await p.locator('[data-event="'+ix.eventId+'"]').first().click();await p.locator('#evidence-backdrop.open').waitFor();
  out.swap={at:fact.at,expected:exact,displayed:await p.locator('#ev-title').innerText(),exactShown:(await p.locator('#ev-body').innerText()).includes(exact)};
  await p.keyboard.press('Escape');
  out.desktopWindow=width<1024?true:await p.getByRole('button',{name:'Window · UTC',exact:true}).isVisible().catch(()=>false);
  if(!baseline){
   const guide=p.locator('.reading-guide');assert.equal(await guide.getByText('Exact visible candles · USD',{exact:true}).count(),0,'reading guide must not absorb source evidence');assert.equal(await p.locator('#source-details').getByText('Exact visible candles · USD',{exact:true}).count(),1);await guide.locator(':scope > summary').click();
   assert((await guide.innerText()).includes('Missing hours stay unknown'));
   await p.evaluate(fs.readFileSync('/deps/node_modules/axe-core/axe.min.js','utf8'));
   const ax=await p.evaluate(async()=>{const r=await axe.run({runOnly:['wcag2a','wcag2aa','wcag21a','wcag21aa','wcag22aa']});return r.violations.map(v=>v.id);});assert.deepEqual(ax,[]);
   assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
   await guide.locator(':scope > summary').click();
   await p.getByRole('button',{name:'Window · UTC',exact:true}).click();
   assert.equal(await p.locator('#mobile-end').inputValue(),cases.spcx.query.endUtc);
   assert.equal(await p.locator('#mobile-hours').inputValue(),String(cases.spcx.query.hours));
   await Promise.all([p.waitForNavigation({waitUntil:'networkidle'}),p.getByRole('button',{name:'Read window',exact:true}).click()]);
   const next=(await boot()).report.story;assert.equal(next.pool,data.report.story.pool);assert.equal(next.endsAt,data.report.story.endsAt);
   out.windowFormPreservesPool=true;out.guideAxe=ax;
   await p.locator('#btn-copy-mint').click();
   if(await p.locator('#copy-mint-value').count()){
    assert.equal(await p.locator('#copy-mint-value').inputValue(),data.report.story.mint);await p.keyboard.press('Escape');out.mintCopy='manual fallback';
   }else{assert((await p.locator('#status-banner').innerText()).includes('Mint address copied'));out.mintCopy='clipboard accepted';}
   await p.locator('#btn-history').click();assert(await p.locator('#modal-body a').count()>0);
   await p.locator('#modal-clear-history').click();
   assert.equal(await p.evaluate(()=>localStorage.getItem('memetrail.queries.v1')),null);out.clearOwnLocalHistory=true;
  }
  const cq={...cases.comparison.query,poolA:'Cgzbv6g16oVgnX96y9bqUhdFBSUXM9quTuQCqhnCNmNQ',poolB:'6CLghepiRFVaKofphLyTcme7bhneQGot869S5CXGy4vL',endUtc:'2026-12-07T06:00',hours:'3'};delete cq.poolC;
  await go('/compare?'+new URLSearchParams(cq));
  const comp=(await boot()).report;assert(comp.rows.every(r=>r.story&&r.story.candles.length===0));
  out.emptyChart=await p.locator('#compare-chart').evaluate(el=>{
   const t=[...el.querySelectorAll('text')].find(t=>t.textContent.includes('No observed price'));
   if(!t)return{present:false,inside:false};
   const r=t.getBoundingClientRect(),box=el.getBoundingClientRect();
   return{present:true,inside:r.left>=box.left&&r.right<=box.right,text:t.textContent,boxWidth:box.width,textLeft:r.left-box.left,textRight:r.right-box.left};
  });
  await p.screenshot({path:'/out/'+engine+'-'+width+'-empty.png'});
  out.errors=errors;
  if(!baseline){assert(out.swap.exactShown,'swap inspector must show source seconds');assert(out.desktopWindow,'desktop needs a direct UTC date control');assert(out.emptyChart.inside,'empty comparison message must fit on mobile');assert.deepEqual(errors,[]);}
  out.pass=true;
 }catch(e){out.failure=e.stack;process.exitCode=1;}
 finally{fs.writeFileSync('/out/'+engine+'-'+width+'.json',JSON.stringify(out,null,2));console.log(JSON.stringify(out));await b.close();}
})();
