// Verkleinern in linearem Licht mit Flaechenmittel: scharf, ohne Treppen und dunkle Saeume.
export const lade=u=>new Promise((k,f)=>{const i=new Image;i.onload=()=>k(i);i.onerror=()=>f(new Error('fehlt: '+u));i.src=u});
addEventListener('unhandledrejection',e=>fetch('/log',{method:'POST',body:'FEHLER '+(e.reason?.stack||e.reason)}));
const flaeche=(w,h)=>{const c=document.createElement('canvas');c.width=w;c.height=h;return c};
export function ausschnitt(b,min=12){const c=flaeche(b.width,b.height),g=c.getContext('2d');g.drawImage(b,0,0);const a=g.getImageData(0,0,c.width,c.height).data;let x0=1e9,y0=1e9,x1=-1,y1=-1;
  for(let y=0;y<c.height;y++)for(let x=0;x<c.width;x++)if(a[(y*c.width+x)*4+3]>min){x0=Math.min(x0,x);x1=Math.max(x1,x);y0=Math.min(y0,y);y1=Math.max(y1,y)}return[x0,y0,x1-x0+1,y1-y0+1]}
const LIN=Float32Array.from({length:256},(_,i)=>{const v=i/255;return v<=.04045?v/12.92:((v+.055)/1.055)**2.4}),SRGB=v=>255*(v<=.0031308?v*12.92:1.055*v**(1/2.4)-.055);
export function kleiner(b,sx,sy,sw,sh,w,h){const q=flaeche(sw,sh),qg=q.getContext('2d');qg.drawImage(b,-sx,-sy);const A=qg.getImageData(0,0,sw,sh).data;
  const gew=(n,m)=>[...Array(m)].map((_,i)=>{const a=i*n/m,e=(i+1)*n/m,r=[];for(let k=Math.floor(a);k<Math.min(n,Math.ceil(e));k++)r.push([k,(Math.min(k+1,e)-Math.max(k,a))/(e-a)]);return r});
  const gx=gew(sw,w),gy=gew(sh,h),T=new Float32Array(w*sh*4);
  for(let y=0;y<sh;y++)for(let x=0;x<w;x++){let r=0,g=0,l=0,a=0;for(const[k,f]of gx[x]){const i=(y*sw+k)*4,p=A[i+3]/255*f;r+=LIN[A[i]]*p;g+=LIN[A[i+1]]*p;l+=LIN[A[i+2]]*p;a+=p}T.set([r,g,l,a],(y*w+x)*4)}
  const o=flaeche(w,h),og=o.getContext('2d'),D=og.createImageData(w,h);
  for(let y=0;y<h;y++)for(let x=0;x<w;x++){let r=0,g=0,l=0,a=0;for(const[k,f]of gy[y]){const i=(k*w+x)*4;r+=T[i]*f;g+=T[i+1]*f;l+=T[i+2]*f;a+=T[i+3]*f}const i=(y*w+x)*4;if(a>.002){D.data[i]=SRGB(r/a);D.data[i+1]=SRGB(g/a);D.data[i+2]=SRGB(l/a);D.data[i+3]=a*255}}
  og.putImageData(D,0,0);return o}
export async function save(name,c,art='png'){const b=await new Promise(k=>c.toBlob(k,art=='jpg'?'image/jpeg':'image/png',.93));await fetch('/'+name+'.'+art,{method:'POST',body:b})}
export const finish=()=>fetch('/done',{method:'POST',body:''});
