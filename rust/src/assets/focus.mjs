// Lookup references only. No source observations, claims or verification state are stored here.
const HOUR=3600,RETENTION=180*24*HOUR;
const keys=['version','mint','at','hour','sourcePool','sourceEventId','sourceReportHash','sourceEnd','sourceHours','kind','radius'];
const address=/^[1-9A-HJ-NP-Za-km-z]{32,44}$/,hash=/^[a-f0-9]{64}$/;
const kinds=new Set(['price_move','volume_spike','large_observed_trade']);
const second=n=>Number.isSafeInteger(n)&&n>0&&n<=253402300799;
export function validateFocus(value,mint){
 if(!value||typeof value!=='object'||Array.isArray(value)||Object.keys(value).length!==keys.length||!keys.every(k=>Object.hasOwn(value,k)))return null;
 const f=value;
 if(!['mint','sourcePool','sourceEventId','sourceReportHash','kind'].every(k=>typeof f[k]==='string'))return null;
 if(f.version!==1||f.mint!==mint||!address.test(f.mint)||!address.test(f.sourcePool)||!hash.test(f.sourceEventId)||!hash.test(f.sourceReportHash)||!kinds.has(f.kind)||![1,3,6].includes(f.radius))return null;
 if(!second(f.at)||!second(f.hour)||!second(f.sourceEnd)||f.hour%HOUR||f.sourceEnd%HOUR||!Number.isInteger(f.sourceHours)||f.sourceHours<1||f.sourceHours>24)return null;
 const start=f.sourceEnd-f.sourceHours*HOUR;
 if(start<=0||f.hour<start||f.hour>=f.sourceEnd)return null;
 if(f.kind==='large_observed_trade'?(f.at<f.hour||f.at>=f.hour+HOUR):f.at!==f.hour+HOUR)return null;
 return Object.fromEntries(keys.map(k=>[k,f[k]]));
}
export function readFocus(fragment,mint){
 if(fragment.length>2048)return {focus:null,invalid:true};
 try{
  const params=new URLSearchParams(fragment.replace(/^#/,''));
  if(!params.has('focus'))return {focus:null,invalid:false};
  if(params.getAll('focus').length!==1)return {focus:null,invalid:true};
  const focus=validateFocus(JSON.parse(params.get('focus')),mint);
  return {focus,invalid:!focus};
 }catch{return {focus:null,invalid:true};}
}
export function aroundWindow(focus,radius,nowSeconds){
 const f=validateFocus({...focus,radius},focus?.mint);
 if(!f||!Number.isFinite(nowSeconds)||nowSeconds<=0)return null;
 const lastClose=Math.floor(nowSeconds/HOUR)*HOUR,earliest=lastClose-RETENTION;
 if(f.hour<earliest||f.hour>=lastClose)return null;
 const wantedStart=f.hour-radius*HOUR,wantedEnd=f.hour+(radius+1)*HOUR;
 const start=Math.max(wantedStart,earliest),end=Math.min(wantedEnd,lastClose),hours=(end-start)/HOUR;
 if(hours<1||hours>24||f.at<start||f.at>end)return null;
 return {start,end,hours,clippedBefore:start!==wantedStart,clippedAfter:end!==wantedEnd};
}
function localUrl(path){
 if(typeof path!=='string'||!path.startsWith('/')||path.startsWith('//'))throw new TypeError('Local investigation path required');
 const url=new URL(path,'https://memetrail.invalid');
 if(url.origin!=='https://memetrail.invalid'||!['/stories','/compare'].includes(url.pathname))throw new TypeError('Local investigation path required');
 return url;
}
export function withFocus(path,focus,mint){
 const url=localUrl(path),params=new URLSearchParams(url.hash.slice(1)),fragment=new URLSearchParams();
 const report=params.get('report');if(hash.test(report||''))fragment.set('report',report);
 const f=validateFocus(focus,mint);
 if(f&&url.searchParams.get('mint')===mint)fragment.set('focus',JSON.stringify(f));
 return url.pathname+url.search+(fragment.size?'#'+fragment:'');
}
export function sourcePath(focus){
 const f=validateFocus(focus,focus?.mint);if(!f)return null;
 const params=new URLSearchParams({mint:f.mint,pool:f.sourcePool,endUtc:new Date(f.sourceEnd*1000).toISOString().slice(0,16),hours:String(f.sourceHours),network:'solana'});
 return withFocus('/stories?'+params+'#report='+f.sourceReportHash,f,f.mint)+'&inspect='+f.sourceEventId;
}
export function originMatches(f,story,events){
 if(!f||!story||f.mint!==story.mint||f.sourcePool!==story.pool||f.sourceReportHash!==story.reportHash||f.sourceEnd!==story.endsAt||f.sourceHours!==(story.endsAt-story.startsAt)/HOUR)return false;
 return events.some(e=>e.id===f.sourceEventId&&e.kind===f.kind&&e.at===f.at&&(e.bucketStart??Math.floor(e.at/HOUR)*HOUR)===f.hour);
}
export function focusStatus(f,story,cursor){
 if(!f||!story)return {position:'none',coverage:'none'};
 const position=f.at<story.startsAt||f.at>story.endsAt?'outside':f.at>story.startsAt+cursor*HOUR?'ahead':'visible';
 const coverage=f.hour<story.startsAt||f.hour>=story.endsAt?'outside_hour':story.candles.some(c=>c.at===f.hour)?'observed':'missing';
 return {position,coverage};
}
