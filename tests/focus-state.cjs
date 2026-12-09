const fs=require('fs'),{test}=require('node:test'),assert=require('node:assert/strict');
const modulePromise=import('data:text/javascript;base64,'+fs.readFileSync(process.env.FOCUS_MODULE||'/focus.mjs').toString('base64'));
const mint='wjtfbqJa2fGybxjmL7gqft2fW8S7mBRnx6aXDNTpump',pool='EqPDoXhYAgtupSPYUXnGxWyiGNKH1ZiFCVqCDJvQjH9k';
const base={version:1,mint,at:1800003600,hour:1800000000,sourcePool:pool,sourceEventId:'a'.repeat(64),sourceReportHash:'b'.repeat(64),sourceEnd:1800007200,sourceHours:2,kind:'price_move',radius:1};
test('valid reference round-trips without carrying observations or checks',async()=>{
 const m=await modulePromise;assert.deepEqual(m.validateFocus(base,mint),base);assert.deepEqual(m.validateFocus({...base,kind:'volume_spike'},mint),{...base,kind:'volume_spike'});
 const path=m.withFocus('/stories?'+new URLSearchParams({mint,pool,hours:'3',endUtc:'2027-01-15T12:00',network:'solana'})+'#report='+'c'.repeat(64),base,mint);
 const u=new URL(path,'https://example.invalid');assert.equal(u.searchParams.get('pool'),pool);assert.equal(u.hash.includes('report='),true);
 assert.deepEqual(m.readFocus(u.hash,mint),{focus:base,invalid:false});
 assert.deepEqual(m.readFocus('#fo%63us='+encodeURIComponent(JSON.stringify(base)),mint),{focus:base,invalid:false});assert(!path.includes('passed'));
});
test('foreign mint, unknown fields, malformed identity and event-hour mismatch are rejected',async()=>{
 const m=await modulePromise;
 for(const value of [{...base,mint:pool},{...base,signature:'private'},{...base,sourcePool:'https://evil.invalid'},{...base,sourcePool:[pool]},{...base,sourceEventId:'oops'},{...base,hour:base.hour+3600},{...base,at:base.at+1},{...base,radius:12},{...base,sourceEnd:base.sourceEnd+1}]){
  assert.equal(m.validateFocus(value,mint),null);
 }
});
test('bounded fragment parsing fails safely for malformed and duplicate references',async()=>{
 const m=await modulePromise;
 for(const hash of ['#focus=%7Bbad','#focus='+encodeURIComponent(JSON.stringify(base))+'&focus=again','#focus='+'a'.repeat(2200)]){
  assert.deepEqual(m.readFocus(hash,mint),{focus:null,invalid:true});
 }
 assert.deepEqual(m.readFocus('#report='+'c'.repeat(64),mint),{focus:null,invalid:false});
});
test('closed-candle event keeps its source hour rather than the hour after close',async()=>{
 const m=await modulePromise,w=m.aroundWindow(base,1,1800108000);
 assert.deepEqual(w,{start:1799996400,end:1800007200,hours:3,clippedBefore:false,clippedAfter:false});
});
test('reported swap seconds survive a symmetric closed-hour window',async()=>{
 const m=await modulePromise,f={...base,at:1800002661,kind:'large_observed_trade'};
 assert.deepEqual(m.validateFocus(f,mint),f);assert.equal(m.aroundWindow(f,3,1800108000).hours,7);
 assert.equal(m.readFocus(new URL(m.withFocus('/stories?mint='+mint,f,mint),'https://example.invalid').hash,mint).focus.at,1800002661);
});
test('latest and retention boundaries clip without requesting future or too-old hours',async()=>{
 const m=await modulePromise,now=1800007201;
 const latest=m.aroundWindow(base,3,now);assert.equal(latest.end,1800007200);assert.equal(latest.clippedAfter,true);
 const earliest=1800007200-180*24*3600;
 const old={...base,hour:earliest,at:earliest+3600,sourceEnd:earliest+7200};
 const clipped=m.aroundWindow(old,1,now);assert.equal(clipped.start,earliest);assert.equal(clipped.clippedBefore,true);
 assert.equal(m.aroundWindow({...old,hour:earliest-3600,at:earliest},1,now),null);
 assert.equal(m.aroundWindow({...base,hour:1800007200,at:1800010800,sourceEnd:1800014400},1,now),null);
});
test('source link points to original report and never moves source identity to another pool',async()=>{
 const m=await modulePromise,path=m.sourcePath(base),u=new URL(path,'https://example.invalid');
 assert.equal(u.pathname,'/stories');assert.equal(u.searchParams.get('pool'),pool);assert.equal(u.searchParams.get('hours'),'2');
 assert.equal(new URLSearchParams(u.hash.slice(1)).get('report'),base.sourceReportHash);
 assert.equal(new URLSearchParams(u.hash.slice(1)).get('inspect'),base.sourceEventId);
 assert.throws(()=>m.withFocus('https://evil.invalid/stories?mint='+mint,base,mint));
});
test('an origin match requires current report, source window and actual event fields',async()=>{
 const m=await modulePromise,s={mint,pool,reportHash:base.sourceReportHash,startsAt:base.sourceEnd-7200,endsAt:base.sourceEnd};
 const events=[{id:base.sourceEventId,kind:'price_move',at:base.at,bucketStart:base.hour}];
 assert.equal(m.originMatches(base,s,events),true);
 assert.equal(m.originMatches(base,{...s,pool:mint},events),false);
 assert.equal(m.originMatches(base,{...s,reportHash:'c'.repeat(64)},events),false);
 assert.equal(m.originMatches(base,s,[{...events[0],at:base.at+1}]),false);
});
test('missing candles, out-of-window source hours and playback cursor remain explicit',async()=>{
 const m=await modulePromise,s={startsAt:1799996400,endsAt:1800007200,candles:[]};
 assert.deepEqual(m.focusStatus(base,s,3),{position:'visible',coverage:'missing'});
 assert.equal(m.focusStatus(base,s,1).position,'ahead');
 assert.equal(m.focusStatus(base,{...s,startsAt:1800007200,endsAt:1800018000},3).position,'outside');
 assert.equal(m.focusStatus(base,{...s,candles:[{at:base.hour}]},3).coverage,'observed');
});
