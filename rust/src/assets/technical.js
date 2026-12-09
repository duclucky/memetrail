const canvas=document.getElementById('signal-core'),art=canvas?.parentElement;
const motion=matchMedia('(prefers-reduced-motion: reduce)');
let started=false,controller=null,visible=false;
async function startCore(){
 if(started||!canvas)return;started=true;
 try{
  const T=await import('/assets/vendor/three-r187/three.module.js');
  const renderer=new T.WebGLRenderer({canvas,alpha:true,antialias:true,powerPreference:'low-power'});
  renderer.setPixelRatio(Math.min(devicePixelRatio||1,1.5));renderer.setClearColor(0x000000,0);
  const scene=new T.Scene(),camera=new T.PerspectiveCamera(40,1,.1,50);camera.position.set(0,.1,6.5);
  const group=new T.Group();scene.add(group);const resources=[],uniforms=[];
  const own=o=>(resources.push(o),o);
  const vertex='uniform float time;uniform float amplitude;uniform float phase;varying vec3 vn;varying vec3 vv;void main(){vec3 p=position;float f=sin(p.x*3.1+time*.3+phase)*sin(p.y*2.8-time*.2)+.45*sin(p.z*4.2+p.x*2.1+time*.23+phase);p+=normal*(f*amplitude);vec4 v=modelViewMatrix*vec4(p,1.);vn=normalize(normalMatrix*normal);vv=normalize(-v.xyz);gl_Position=projectionMatrix*v;}';
  const fragment='uniform float alpha;varying vec3 vn;varying vec3 vv;void main(){float r=pow(1.-abs(dot(normalize(vn),normalize(vv))),2.5);gl_FragColor=vec4(.55,.77,.95,alpha*(.035+r));}';
  for(let i=0;i<4;i++){
   const u={time:{value:0},amplitude:{value:.12+i*.035},phase:{value:i*1.8},alpha:{value:i===3?.065:.11}};
   uniforms.push(u);
   const shell=new T.Mesh(own(new T.SphereGeometry(1.35+i*.19,96,64)),own(new T.ShaderMaterial({uniforms:u,vertexShader:vertex,fragmentShader:fragment,transparent:true,depthWrite:false,blending:T.AdditiveBlending,side:T.DoubleSide})));group.add(shell);
  }
  const strands=[],dots=[];let seed=187;const rand=()=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/4294967296;};
  // Continuous folded strands, with tiny points on the same surface, form the organic volume.
  for(let j=0;j<92;j++){
   let previous=null;
   for(let k=0;k<=144;k++){
    const a=k/144*Math.PI*2,phase=j*.618,phi=.25+Math.PI*(j+.5)/94+.31*Math.sin(a*3+phase),radius=1.45+.12*Math.sin(a*5+phase)+.06*Math.cos(a*7-j);
    const p=[radius*Math.sin(phi)*Math.cos(a),radius*Math.cos(phi),radius*Math.sin(phi)*Math.sin(a)];
    if(previous)strands.push(...previous,...p);
    if(k%3===0)dots.push(...p);previous=p;
   }
  }
  const lineGeo=own(new T.BufferGeometry());lineGeo.setAttribute('position',new T.Float32BufferAttribute(strands,3));
  const lines=new T.LineSegments(lineGeo,own(new T.LineBasicMaterial({color:0xcdeaff,transparent:true,opacity:.18,blending:T.AdditiveBlending,depthWrite:false})));lines.rotation.z=.27;group.add(lines);
  const dotGeo=own(new T.BufferGeometry());dotGeo.setAttribute('position',new T.Float32BufferAttribute(dots,3));
  const points=new T.Points(dotGeo,own(new T.PointsMaterial({color:0xe5f4ff,size:.007,transparent:true,opacity:.48,blending:T.AdditiveBlending,depthWrite:false})));points.rotation.copy(lines.rotation);group.add(points);
  const core=new T.Group();group.add(core);
  for(let i=0;i<3;i++){const geo=own(new T.IcosahedronGeometry(.25+i*.045,1)),wire=own(new T.WireframeGeometry(geo));const node=new T.LineSegments(wire,own(new T.LineBasicMaterial({color:0xf2faff,transparent:true,opacity:i===0?.85:.48,blending:T.AdditiveBlending,depthWrite:false})));node.rotation.set(i*.6,i*.5,i*.8);core.add(node);}
  const glowCanvas=document.createElement('canvas');glowCanvas.width=64;glowCanvas.height=64;const g=glowCanvas.getContext('2d'),glow=g.createRadialGradient(32,32,0,32,32,32);glow.addColorStop(0,'#e9f8ffb0');glow.addColorStop(.15,'#b4dfff50');glow.addColorStop(.5,'#68b5ed10');glow.addColorStop(1,'#00000000');g.fillStyle=glow;g.fillRect(0,0,64,64);
  const texture=own(new T.CanvasTexture(glowCanvas)),sprite=new T.Sprite(own(new T.SpriteMaterial({map:texture,transparent:true,blending:T.AdditiveBlending,depthWrite:false})));sprite.scale.set(1.6,1.6,1);group.add(sprite);
  const tail=[];
  for(let j=0;j<34;j++){let previous=null;for(let k=0;k<70;k++){const t=k/69,p=[.7+t*4.6,.4-Math.pow(t,.8)*1.8+(j-17)*.025,.4+Math.sin(t*1.8+j*.08)*.4];if(previous)tail.push(...previous,...p);previous=p;}}
  const tailGeo=own(new T.BufferGeometry());tailGeo.setAttribute('position',new T.Float32BufferAttribute(tail,3));scene.add(new T.LineSegments(tailGeo,own(new T.LineBasicMaterial({color:0xa9d8fa,transparent:true,opacity:.07,blending:T.AdditiveBlending,depthWrite:false}))));
  const stars=[];for(let i=0;i<600;i++)stars.push((rand()-.5)*7,(rand()-.5)*6,(rand()-.5)*3);
  const starGeo=own(new T.BufferGeometry());starGeo.setAttribute('position',new T.Float32BufferAttribute(stars,3));scene.add(new T.Points(starGeo,own(new T.PointsMaterial({color:0xa2d4f5,size:.006,transparent:true,opacity:.4,depthWrite:false}))));
  let time=0,last=0,frames=0,hidden=false,lost=false,slowFrames=0,quality=renderer.getPixelRatio();
  function draw(){if(lost)return;for(const u of uniforms)u.time.value=time;group.rotation.set(.1+Math.sin(time*.12)*.04,time*.035+.22,.18);core.rotation.set(time*.045,-time*.06,.2);renderer.render(scene,camera);art.dataset.frame=String(++frames);art.dataset.phase=time.toFixed(6);}
  function loop(now){if(!visible||document.hidden||hidden||motion.matches||lost){last=now;art.dataset.motion='paused';return;}art.dataset.motion='running';if(now-last<33)return;const delta=(now-last)/1000;last=now;time+=Math.max(0,delta);slowFrames=delta>.09?slowFrames+1:0;if(slowFrames>=4&&quality>.55){quality=Math.max(.55,quality*.8);renderer.setPixelRatio(quality);art.dataset.quality=quality.toFixed(2);slowFrames=0;}draw();}
  function sync(){renderer.setAnimationLoop(null);if(!lost)draw();const playing=visible&&!document.hidden&&!hidden&&!motion.matches&&!lost;if(playing){last=performance.now();renderer.setAnimationLoop(loop);}art.dataset.motion=playing?'running':'paused';}
  const resize=new ResizeObserver(entries=>{const r=entries[0].contentRect;if(r.width<1||r.height<1)return;camera.aspect=r.width/r.height;camera.updateProjectionMatrix();renderer.setSize(r.width,r.height,false);draw();});resize.observe(art);
  canvas.addEventListener('webglcontextlost',event=>{event.preventDefault();lost=true;renderer.setAnimationLoop(null);art.dataset.engine='fallback';});canvas.addEventListener('webglcontextrestored',()=>{lost=false;art.dataset.engine='webgl';sync();});
  document.addEventListener('visibilitychange',sync);motion.addEventListener('change',sync);
  const pagehide=event=>{hidden=true;renderer.setAnimationLoop(null);if(!event.persisted){resize.disconnect();for(const resource of resources)resource.dispose();renderer.dispose();}};
  window.addEventListener('pagehide',pagehide);window.addEventListener('pageshow',()=>{hidden=false;sync();});
  art.dataset.engine='webgl';art.dataset.three=T.REVISION;controller={sync};sync();
 }catch{art.dataset.engine='fallback';}
}
function syncFallbackMotion(){if(art)art.style.setProperty('--fallback-play',visible&&!document.hidden&&!motion.matches?'running':'paused');}
if(art){document.addEventListener('visibilitychange',syncFallbackMotion);motion.addEventListener('change',syncFallbackMotion);const observer=new IntersectionObserver(entries=>{visible=entries[0].isIntersecting;if(visible&&!started)startCore();syncFallbackMotion();controller?.sync();},{threshold:.05});observer.observe(art);}
for(const link of document.querySelectorAll('a[href="#token-search"]'))link.addEventListener('click',event=>{if(event.ctrlKey||event.metaKey||event.shiftKey||event.altKey)return;const input=document.getElementById('discovery-query'),section=document.getElementById('token-search');if(input&&section){event.preventDefault();section.scrollIntoView({block:'start',behavior:'auto'});input.focus({preventScroll:true});}});
