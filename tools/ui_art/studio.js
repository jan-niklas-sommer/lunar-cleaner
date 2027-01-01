// Gemeinsames Fotostudio: Licht, Schneeauflage, Malstruktur, Freistellung.
import * as T from 'three';
import {RoomEnvironment} from 'three/addons/environments/RoomEnvironment.js';
export {T};
export const say=m=>fetch('/log',{method:'POST',body:String(m)});
addEventListener('error',e=>say('FEHLER '+e.message));addEventListener('unhandledrejection',e=>say('FEHLER '+(e.reason?.stack||e.reason)));
const NOISE=`
float h31(vec3 p){p=fract(p*.1031);p+=dot(p,p.zyx+31.32);return fract((p.x+p.y)*p.z);}
float vn(vec3 p){vec3 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
 return mix(mix(mix(h31(i),h31(i+vec3(1,0,0)),f.x),mix(h31(i+vec3(0,1,0)),h31(i+vec3(1,1,0)),f.x),f.y),
 mix(mix(h31(i+vec3(0,0,1)),h31(i+vec3(1,0,1)),f.x),mix(h31(i+vec3(0,1,1)),h31(i+vec3(1,1,1)),f.x),f.y),f.z);}
float fbm(vec3 p){return vn(p)*.55+vn(p*2.1+7.)*.28+vn(p*4.3+3.)*.17;}`;
export const SIZE=1024,SS=2;
const r=new T.WebGLRenderer({antialias:true,alpha:true,preserveDrawingBuffer:true});
r.setSize(SIZE*SS,SIZE*SS,false);r.setClearColor(0,0);r.shadowMap.enabled=true;r.shadowMap.type=T.PCFSoftShadowMap;
r.toneMapping=T.NeutralToneMapping;r.toneMappingExposure=.9;
const env=new T.PMREMGenerator(r).fromScene(new RoomEnvironment(),.03).texture;
// Farben leicht saettigen und warm/kalt trennen wie im freigegebenen Logo.
function paint(m,u,o){
  m=m.clone();const old=m.onBeforeCompile;
  m.onBeforeCompile=s=>{old?.(s);Object.assign(s.uniforms,u);
    s.vertexShader=s.vertexShader.replace('#include <common>','#include <common>\nvarying vec3 vW;').replace('#include <project_vertex>','#include <project_vertex>\nvW=(modelMatrix*vec4(transformed,1.)).xyz;');
    s.fragmentShader=s.fragmentShader.replace('#include <common>','#include <common>\nvarying vec3 vW;uniform float uK;'+NOISE)
     .replace('#include <color_fragment>',`#include <color_fragment>
      {float g=dot(diffuseColor.rgb,vec3(.3,.59,.11));diffuseColor.rgb=max(vec3(0.),mix(vec3(g),diffuseColor.rgb,${(o.sat??1.3).toFixed(2)}));
       vec3 q=vW*uK;float b=fbm(vec3(q.x*9.+q.y*5.,q.y*38.-q.x*16.,q.z*12.))*.6+fbm(q*13.)*.4;
       diffuseColor.rgb*=.80+.42*b;}`)
     .replace('#include <opaque_fragment>',`{float f=pow(1.-clamp(dot(normalize(normal),normalize(vViewPosition)),0.,1.),3.);
       outgoingLight+=mix(vec3(.02,.07,.10),vec3(.30,.20,.10),smoothstep(-.6,.6,normal.x))*f*.9;}
      #include <opaque_fragment>`);};
  m.customProgramCacheKey=()=>'paint'+(o.sat??1.3);return m;}
const snowMat=(u,o)=>{const m=new T.MeshStandardMaterial({color:'#f3f8ff',roughness:.86,side:T.DoubleSide});
  m.onBeforeCompile=s=>{Object.assign(s.uniforms,u);
   const F=NOISE+`uniform float uK,uT,uTop,uBot,uAmt;uniform sampler2D uD;uniform mat4 uM;varying vec3 vP,vN;varying float vH;
    float sky(vec3 p){float a=0.;for(int i=0;i<9;i++){vec2 o=vec2(float(i%3)-1.,float(i/3)-1.)*.012;vec4 c=uM*vec4(p,1.);vec2 t=c.xy*.5+.5+o;float d=texture2D(uD,t).r;a+=step(c.z*.5+.5,d+.012);}return a/9.;}
    float cover(vec3 p,vec3 n){return smoothstep(.45,.9,n.y)-1.+uAmt+(fbm(p*uK*4.2+11.)-.5)*2.6;}`;
   s.vertexShader=s.vertexShader.replace('#include <common>','#include <common>\n'+F)
    .replace('#include <begin_vertex>',`vec3 transformed=position;vec3 wn=normalize(mat3(modelMatrix)*normal);vec3 wp=(modelMatrix*vec4(position,1.)).xyz;
      vH=smoothstep(0.,.35,cover(wp,wn))*sky(wp+vec3(0,.01/uK,0));
      vec3 up=normalize(wn+vec3(0,1.2,0));float lump=.55+.75*fbm(wp*uK*9.);vec3 w2=wp+up*(uT*vH*lump-.004/uK*step(vH,.001));vP=wp;vN=wn;`)
    .replace('#include <project_vertex>','vec4 mvPosition=viewMatrix*vec4(w2,1.);gl_Position=projectionMatrix*mvPosition;')
    .replace('#include <worldpos_vertex>','vec4 worldPosition=vec4(w2,1.);');
   s.fragmentShader=s.fragmentShader.replace('#include <common>','#include <common>\n'+F)
    .replace('#include <color_fragment>',`#include <color_fragment>
      float cv=cover(vP,normalize(vN));if(vH<.02||cv<.0)discard;float ed=smoothstep(0.,.22,cv);
      diffuseColor.rgb=mix(vec3(.50,.70,.86),vec3(.95,.975,1.),ed)*(.86+.2*fbm(vP*uK*30.));
      diffuseColor.rgb+=step(.965,h31(floor(vP*uK*95.)))*.35;`)
    .replace('#include <normal_fragment_maps>',`#include <normal_fragment_maps>
      {float e=.004/uK;vec3 p=vP;float a=fbm(p*uK*26.);vec3 g=vec3(fbm((p+vec3(e,0,0))*uK*26.)-a,0.,fbm((p+vec3(0,0,e))*uK*26.)-a);
       normal=normalize(normal-(viewMatrix*vec4(g*1.6,0.)).xyz);}`);};
  m.customProgramCacheKey=()=>'snow';return m;};
// root: Modell, o: {dir:[x,y,z], snow:0..1, sat, roll, fit}
export async function shoot(name,root,o={}){
  const s=new T.Scene();s.add(root);root.updateMatrixWorld(true);
  const box=new T.Box3().setFromObject(root),c=box.getCenter(new T.Vector3()),R=box.getSize(new T.Vector3()).length()/2;
  const u={uK:{value:1/R}};
  const meshes=[];root.traverse(m=>{if(m.isMesh&&m.visible)meshes.push(m)});
  // Himmelssicht: nur was von oben frei liegt, traegt Schnee.
  const top=new T.OrthographicCamera(-R,R,R,-R,0,R*4);top.position.set(c.x,c.y+R*2,c.z);top.up.set(0,0,-1);top.lookAt(c);top.updateMatrixWorld(true);
  const rt=new T.WebGLRenderTarget(1024,1024,{depthTexture:new T.DepthTexture(1024,1024,T.FloatType)});
  r.setRenderTarget(rt);r.clear();r.render(s,top);r.setRenderTarget(null);
  const su={...u,uT:{value:R*(o.thick??.035)},uAmt:{value:o.snow??.36},uD:{value:rt.depthTexture},uM:{value:new T.Matrix4().multiplyMatrices(top.projectionMatrix,top.matrixWorldInverse)}};
  const sm=snowMat(su,o);
  for(const m of meshes){const ms=Array.isArray(m.material)?m.material:[m.material];
    const glow=ms.some(x=>x.isMeshBasicMaterial||x.userData.glow||x.transparent&&x.opacity<.6);
    m.castShadow=!glow;m.receiveShadow=true;
    if(!ms.some(x=>x.isMeshBasicMaterial||x.isMeshPhysicalMaterial&&x.transmission>0||x.userData.raw)){const p=ms.map(x=>paint(x,u,o));m.material=Array.isArray(m.material)?p:p[0];}
    if(((o.snow??.36)>0||o.snowy)&&!glow&&!m.userData.nosnow){const q=new T.Mesh(m.geometry,sm);q.castShadow=q.receiveShadow=true;q.frustumCulled=false;m.add(q);}}
  s.environment=env;s.environmentIntensity=.45;s.add(new T.HemisphereLight('#cdeaff','#d08a50',.9));
  const d=new T.Vector3(...(o.dir??[-.62,.5,-.75])).normalize(),right=new T.Vector3().crossVectors(new T.Vector3(0,1,0),d).normalize();
  const L=(col,i,x,y,z,sh)=>{const l=new T.DirectionalLight(col,i);l.position.copy(c).addScaledVector(right,x*R*3).addScaledVector(d,z*R*3);l.position.y+=y*R*3;l.target.position.copy(c);s.add(l,l.target);
    if(sh){l.castShadow=true;l.shadow.mapSize.set(4096,4096);l.shadow.radius=6;l.shadow.normalBias=R*.006;Object.assign(l.shadow.camera,{left:-R*1.3,right:R*1.3,top:R*1.3,bottom:-R*1.3,near:.01,far:R*9});}};
  L('#fff0d6',2.9,-.6,1,.7,true);L('#7fd0ff',1.5,1,.2,-.5);L('#ffb066',1.1,.9,-.35,.5);L('#dff4ff',1.1,-.5,.6,-1);
  const cam=new T.PerspectiveCamera(24,1,R*.1,R*30);cam.position.copy(c).addScaledVector(d,R*5.4);cam.lookAt(c);if(o.roll)cam.rotateZ(o.roll);
  const cv=document.createElement('canvas');cv.width=cv.height=SIZE;const g=cv.getContext('2d',{willReadFrequently:true});g.imageSmoothingQuality='high';
  const bounds=()=>{g.clearRect(0,0,SIZE,SIZE);g.drawImage(r.domElement,0,0,SIZE,SIZE);const a=g.getImageData(0,0,SIZE,SIZE).data;let x0=SIZE,y0=SIZE,x1=0,y1=0;
    for(let y=0;y<SIZE;y++)for(let x=0;x<SIZE;x++)if(a[(y*SIZE+x)*4+3]>20){x0=Math.min(x0,x);x1=Math.max(x1,x);y0=Math.min(y0,y);y1=Math.max(y1,y)}return[x0,y0,x1,y1]};
  r.render(s,cam);let[x0,y0,x1,y1]=bounds();
  const w=Math.max(x1-x0,y1-y0)/(o.fit??.9);cam.setViewOffset(SIZE,SIZE,(x0+x1)/2-w/2,(y0+y1)/2-w/2,w,w);r.render(s,cam);bounds();
  await save(name,cv);rt.dispose();}
export async function save(name,cv){const b=await new Promise(k=>cv.toBlob(k,'image/png'));await fetch('/'+name+'.png',{method:'POST',body:b});}
export const finish=()=>fetch('/done',{method:'POST',body:''});
