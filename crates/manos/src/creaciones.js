(()=>{
const n=v=>Number.isFinite(+v)?+v:0,p=v=>Math.max(0,n(v)),C=CanvasRenderingContext2D.prototype,G=CanvasGradient.prototype;
const s=G.addColorStop,a=C.arc,e=C.ellipse,q=C.createRadialGradient,l=C.createLinearGradient;
G.addColorStop=function(o,c){o=Math.min(1,p(o));try{s.call(this,o,c)}catch{s.call(this,o,'transparent')}};
C.arc=function(x,y,r,...z){return a.call(this,x,y,p(r),...z)};
C.ellipse=function(x,y,r,t,...z){return e.call(this,x,y,p(r),p(t),...z)};
C.createRadialGradient=function(x,y,r,u,v,t){return q.call(this,n(x),n(y),p(r),n(u),n(v),p(t))};
C.createLinearGradient=function(...z){return l.apply(this,z.map(n))};
addEventListener('error',v=>{if(v.message)document.title='⚠ flexDive: '+v.message.slice(0,300)+(v.lineno>1?' ('+(v.lineno-1)+')':'')});
/* Al recargarse porque pediste un cambio: lo de antes se queda a la vista y se funde con lo nuevo, y la cámara no se mueve. */
let antes_=null;
try{if(performance.getEntriesByType('navigation')[0]?.type==='reload')antes_=JSON.parse(sessionStorage.getItem('flexDive'));sessionStorage.removeItem('flexDive')}catch{}
if(antes_?.foto){const f=document.createElement('img');f.src=antes_.foto;f.style.cssText='position:fixed;inset:0;width:100vw;height:100vh;z-index:-1;pointer-events:none;transition:opacity 1.2s ease,transform 20s linear';setTimeout(()=>f.style.transform='scale(1.06)',50);
document.documentElement.append(f);antes_.f=f;antes_.fundir=()=>{f.style.opacity=0;setTimeout(()=>f.remove(),1300)};setTimeout(antes_.fundir,6e4)}
const VERTICE='#version 300 es\nin vec2 p;void main(){gl_Position=vec4(p,0,1);}';
const BASE=`#version 300 es
precision highp float;precision highp int;
uniform vec3 iResolution;uniform float iTime;uniform float iTimeDelta;uniform int iFrame;uniform vec4 iMouse;uniform vec2 giro;uniform float zoom;out vec4 _s;
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float hash(vec2 p){vec3 q=fract(vec3(p.xyx)*.1031);q+=dot(q,q.yzx+33.33);return fract((q.x+q.y)*q.z);}
float hash(vec3 p){p=fract(p*.1031);p+=dot(p,p.zyx+31.32);return fract((p.x+p.y)*p.z);}
float ruido(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),f.x),f.y);}
float ruido(vec3 p){vec3 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(mix(hash(i),hash(i+vec3(1,0,0)),f.x),mix(hash(i+vec3(0,1,0)),hash(i+vec3(1,1,0)),f.x),f.y),mix(mix(hash(i+vec3(0,0,1)),hash(i+vec3(1,0,1)),f.x),mix(hash(i+vec3(0,1,1)),hash(i+vec3(1,1,1)),f.x),f.y),f.z);}
float fbm(vec2 p){float v=0.,a=.5;for(int i=0;i<5;i++){v+=a*ruido(p);p=mat2(1.6,1.2,-1.2,1.6)*p;a*=.5;}return v;}
float fbm(vec3 p){float v=0.,a=.5;for(int i=0;i<4;i++){v+=a*ruido(p);p=p*2.02+vec3(17.1,3.7,9.2);a*=.5;}return v;}
#line 1
`;
const CIERRE='\nvoid main(){vec4 c=vec4(0,0,0,1);mainImage(c,gl_FragCoord.xy);vec3 k=c.rgb;if(any(isnan(k))||any(isinf(k)))k=vec3(0);_s=vec4(clamp(k,0.,60.),1);}';
const REVELADO=`#version 300 es
precision highp float;uniform sampler2D e;uniform vec2 t;out vec4 s;
vec3 b(vec2 u,float l){vec2 d=exp2(l)/vec2(textureSize(e,0))*.75;return(textureLod(e,u+d,l).rgb+textureLod(e,u-d,l).rgb+textureLod(e,u+vec2(d.x,-d.y),l).rgb+textureLod(e,u+vec2(-d.x,d.y),l).rgb)*.25;}
void main(){vec2 u=gl_FragCoord.xy/t;vec3 c=textureLod(e,u,0.).rgb;
vec3 h=vec3(0);for(float l=2.;l<7.;l++){vec3 k=b(u,l);h+=k*smoothstep(.5,2.2,max(k.r,max(k.g,k.b)))/(1.+l*.25);}
c+=h*.16;vec2 v=u-.5;c*=1.-dot(v,v)*.55;c*=.85*clamp(.42/(.12+dot(textureLod(e,vec2(.5),12.).rgb,vec3(.33))),.3,1.);
c=(c*(2.51*c+.03))/(c*(2.43*c+.59)+.14);c=pow(clamp(c,0.,1.),vec3(1./2.2));
s=vec4(c+(fract(sin(dot(gl_FragCoord.xy,vec2(12.9898,78.233)))*43758.5453)-.5)/255.,1);}
`;
window.shader=(codigo,cada)=>{
const c=document.createElement('canvas');
c.style.cssText='position:fixed;inset:0;width:100vw;height:100vh;z-index:-1;touch-action:none';
const y=document.createElement('style');y.textContent='html{background:#000!important}body{background:none!important}';document.documentElement.append(y);
(document.body||document.documentElement).prepend(c);if(antes_?.f)c.after(antes_.f);
const g=c.getContext('webgl2',{alpha:false,antialias:false,powerPreference:'high-performance'});
if(!g)throw Error('sin WebGL2: hazlo con canvas 2D');
const alta=g.getExtension('EXT_color_buffer_float')||g.getExtension('EXT_color_buffer_half_float');
const arma=x=>{const o=g.createProgram(),pon=(t,f)=>{const h=g.createShader(t);g.shaderSource(h,f);g.compileShader(h);g.attachShader(o,h);return h};
pon(g.VERTEX_SHADER,VERTICE);const f=pon(g.FRAGMENT_SHADER,x);g.bindAttribLocation(o,0,'p');g.linkProgram(o);o.f=f;return o};
const bien=o=>{if(!g.getProgramParameter(o,g.LINK_STATUS))throw Error('GLSL '+(g.getShaderInfoLog(o.f)||g.getProgramInfoLog(o)||'').replace(/\s+/g,' '))};
const o=arma(BASE+codigo.replace(/^\s*#version.*$/m,'').replace(/^\s*precision .*$/gm,'').replace(/^\s*uniform\s+\w+\s+(iResolution|iTime|iTimeDelta|iFrame|iMouse|giro|zoom)\s*;/gm,'')+CIERRE);
const rev=arma(REVELADO),aparte=g.getExtension('KHR_parallel_shader_compile');
/* La tarjeta compila aparte: mientras tanto la página responde, se sigue viendo lo de antes y el título acaba en «⋯», que es como lo sabe la app. */
setTimeout(()=>{if(!an&&!document.title.startsWith('⚠'))document.title+=' ⋯'},0);
let an=0;/* Si esta versión falla y se vuelve a la anterior, se pasa la foto que había. */
addEventListener('pagehide',()=>{try{if(!an&&antes_)sessionStorage.setItem('flexDive',JSON.stringify({...antes_,f:0}))}catch{}});
const espera=()=>{if(aparte&&!(g.getProgramParameter(o,aparte.COMPLETION_STATUS_KHR)&&g.getProgramParameter(rev,aparte.COMPLETION_STATUS_KHR)))return setTimeout(espera,16);bien(o);bien(rev);empieza()};
const empieza=()=>{
const tam=g.getUniformLocation(rev,'t'),tex=g.createTexture(),marco=g.createFramebuffer();
g.bindTexture(g.TEXTURE_2D,tex);
for(const[k,x]of[[g.TEXTURE_MIN_FILTER,g.LINEAR_MIPMAP_LINEAR],[g.TEXTURE_MAG_FILTER,g.LINEAR],[g.TEXTURE_WRAP_S,g.CLAMP_TO_EDGE],[g.TEXTURE_WRAP_T,g.CLAMP_TO_EDGE]])g.texParameteri(g.TEXTURE_2D,k,x);
g.bindBuffer(g.ARRAY_BUFFER,g.createBuffer());
g.bufferData(g.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),g.STATIC_DRAW);
g.enableVertexAttribArray(0);g.vertexAttribPointer(0,2,g.FLOAT,false,0,0);
const sitio={},u=k=>k in sitio?sitio[k]:(sitio[k]=g.getUniformLocation(o,k)),m=[0,0,0,0],giro=[0,0],v=[0,0];
let zoom=1,escala=.6,t0=0,t=0,al=0,antes=0,cuadros=0,suma=0,medidos=0;
if(antes_?.giro){giro[0]=antes_.giro[0];giro[1]=antes_.giro[1];zoom=antes_.zoom}
const enteros=new Set();
for(let i=0,k=g.getProgramParameter(o,g.ACTIVE_UNIFORMS);i<k;i++){const d=g.getActiveUniform(o,i);if([g.INT,g.BOOL,g.SAMPLER_2D].includes(d.type))enteros.add(d.name)}
const da=(k,x)=>{const w=u(k);if(!w)return;if(Array.isArray(x)||ArrayBuffer.isView(x)){if(Array.isArray(x[0])){g['uniform'+x[0].length+'fv'](u(k+'[0]')||w,x.flat());return}
const z=tamano(k);z>1?g['uniform'+Math.max(1,x.length/z|0)+'fv'](w,x):g['uniform'+x.length+'fv'](w,x)}else enteros.has(k)?g.uniform1i(w,+x):g.uniform1f(w,+x)};
const tamanos={};
for(let i=0,k=g.getProgramParameter(o,g.ACTIVE_UNIFORMS);i<k;i++){const d=g.getActiveUniform(o,i);tamanos[d.name.replace('[0]','')]=d.size}
const tamano=k=>tamanos[k]||1;
addEventListener('pointermove',d=>{const r=an/innerWidth;m[0]=d.clientX*r;m[1]=(innerHeight-d.clientY)*r;if(d.buttons&1){v[0]=d.movementX*.005;v[1]=d.movementY*.005;giro[0]+=v[0];giro[1]+=v[1];m[2]=1}else m[2]=0});
addEventListener('wheel',d=>{zoom=Math.min(4,Math.max(.25,zoom*Math.exp(-d.deltaY*.001)))},{passive:true});
const cuadro=ms=>{
requestAnimationFrame(cuadro);
t0=t0||ms-(cada?0:(antes_?.t||0)*1e3);if(cuadros===3){/* Se espera al primer cuadro de verdad: algunas tarjetas terminan de compilar al dibujarlo. */g.readPixels(0,0,1,1,g.RGBA,g.UNSIGNED_BYTE,new Uint8Array(4));document.title=document.title.replace(/ ⋯$/,'');antes_?.fundir?.()}const dt=Math.min(.1,(ms-antes)/1e3||.016);antes=ms;
if(++cuadros>5&&dt<.1){suma+=dt;if(++medidos===20){const d=suma/20;if(d>.024)escala=Math.max(.25,escala*Math.max(.6,Math.sqrt(.018/d)));else if(d<.0175&&cuadros<400)escala=Math.min(1,escala*1.12);suma=medidos=0}}
const z=Math.min(1,1920/innerWidth)*escala,w=Math.max(2,Math.round(innerWidth*z)),h=Math.max(2,Math.round(innerHeight*z)),d=Math.min(devicePixelRatio||1,2),W=Math.round(innerWidth*d),H=Math.round(innerHeight*d);
if(c.width!==W||c.height!==H){c.width=W;c.height=H}
if(an!==w||al!==h){an=w;al=h;g.texImage2D(g.TEXTURE_2D,0,alta?g.RGBA16F:g.RGBA8,an,al,0,g.RGBA,alta?g.HALF_FLOAT:g.UNSIGNED_BYTE,null);g.bindFramebuffer(g.FRAMEBUFFER,marco);g.framebufferTexture2D(g.FRAMEBUFFER,g.COLOR_ATTACHMENT0,g.TEXTURE_2D,tex,0)}
g.useProgram(o);g.bindFramebuffer(g.FRAMEBUFFER,marco);g.viewport(0,0,an,al);
if(!m[2]){giro[0]+=v[0]*=.94;giro[1]+=v[1]*=.94}
giro[1]=Math.max(-1.4,Math.min(1.4,giro[1]));
t=(ms-t0)/1e3;
g.uniform3f(u('iResolution'),an,al,1);g.uniform1f(u('iTime'),t);g.uniform1f(u('iTimeDelta'),dt);g.uniform1i(u('iFrame'),cuadros);g.uniform4fv(u('iMouse'),m);g.uniform2fv(u('giro'),giro);g.uniform1f(u('zoom'),zoom);
if(cada)cada(da,t,dt);
g.drawArrays(g.TRIANGLES,0,3);revela(W,H)};
const revela=(W,H)=>{g.bindFramebuffer(g.FRAMEBUFFER,null);g.generateMipmap(g.TEXTURE_2D);g.useProgram(rev);g.viewport(0,0,W,H);g.uniform2f(tam,W,H);g.drawArrays(g.TRIANGLES,0,3)};
addEventListener('pagehide',()=>{try{if(!an)return;revela(c.width,c.height);sessionStorage.setItem('flexDive',JSON.stringify({giro,zoom,t,foto:c.toDataURL('image/jpeg',.85)}))}catch{}});
requestAnimationFrame(cuadro)};
espera();
return c};
})()
