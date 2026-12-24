struct G {
  vp: mat4x4f, ivp: mat4x4f, sh: array<mat4x4f,3>,
  eye: vec4f, sun: vec4f, sunc: vec4f, res: vec4f, // res: w,h,time,env yaw
  sph: array<vec4f,9>, csz: vec4f, misc: vec4f,
};
@group(0) @binding(0) var<uniform> g: G;
@group(0) @binding(1) var rep: sampler;
@group(0) @binding(2) var cla: sampler;
@group(0) @binding(3) var env: texture_2d<f32>;
@group(0) @binding(4) var hn: texture_2d<f32>;
@group(0) @binding(5) var hf: texture_2d<f32>;
@group(0) @binding(6) var ma: texture_2d<f32>;
@group(0) @binding(7) var mb: texture_2d<f32>;
@group(0) @binding(8) var mf: texture_2d<f32>;
@group(0) @binding(9) var ta: texture_2d_array<f32>;
@group(0) @binding(10) var tn: texture_2d_array<f32>;
@group(0) @binding(11) var aa: texture_2d_array<f32>;
@group(0) @binding(12) var an: texture_2d_array<f32>;
@group(0) @binding(13) var xa: texture_2d_array<f32>;
@group(0) @binding(14) var xn: texture_2d_array<f32>;
@group(1) @binding(0) var shm: texture_depth_2d_array;
@group(1) @binding(1) var shs: sampler_comparison;
const NEAR=1024.0; const FAR=10240.0; const PI=3.14159265;

fn h2(p: vec2f)->f32{ let q=vec2u(vec2i(floor(p))+vec2i(32768)); var h=(q.x*0x8da6b343u)^(q.y*0xd8163841u); h=(h^(h>>13u))*0x2c1b3c6du; h=(h^(h>>12u))*0x297a2d39u; return f32((h^(h>>15u))>>8u)/16777216.0; }
fn vn(p: vec2f)->f32{ let i=floor(p); let f=p-i; let u=f*f*(3.0-2.0*f); return mix(mix(h2(i),h2(i+vec2f(1,0)),u.x),mix(h2(i+vec2f(0,1)),h2(i+vec2f(1,1)),u.x),u.y); }
fn fb(p0: vec2f)->f32{ var p=p0; var a=0.5; var t=0.0; for(var i=0;i<4;i++){ t+=a*vn(p); p=vec2f(p.x*1.6-p.y*1.2,p.x*1.2+p.y*1.6)+7.3; a*=0.5; } return t/0.9375; }

fn height(p: vec2f)->f32{
  let n=textureSampleLevel(hn,cla,p/NEAR+0.5,0.0).r; let f=textureSampleLevel(hf,cla,p/FAR+0.5,0.0).r;
  let e=max(abs(p.x),abs(p.y)); return mix(n,f,smoothstep(NEAR*0.5-30.0,NEAR*0.5-4.0,e));
}
fn lnormal(p: vec2f, dist: f32)->vec3f{
  let near=max(abs(p.x),abs(p.y))<NEAR*0.5-4.0; let e=select(10.0,clamp(dist*0.0012,0.35,4.0),near);
  return normalize(vec3f(height(p-vec2f(e,0))-height(p+vec2f(e,0)),2.0*e,height(p-vec2f(0,e))-height(p+vec2f(0,e))));
}
// ---- light
fn dirs(d: vec3f)->vec2f{ let a=atan2(d.z,d.x)+g.res.w; return vec2f(a/(2.0*PI)+0.5,acos(clamp(d.y,-1.0,1.0))/PI); }
fn sky(d: vec3f, lod: f32)->vec3f{ return textureSampleLevel(env,rep,dirs(normalize(vec3f(d.x,max(d.y,0.004),d.z))),lod).rgb; }
fn amb(n: vec3f)->vec3f{
  let c=g.sph; return max(c[0].rgb*0.282095+0.488603*(c[1].rgb*n.y*0.6667+c[2].rgb*n.z*0.6667+c[3].rgb*n.x*0.6667)
   +0.25*(1.092548*(c[4].rgb*n.x*n.y+c[5].rgb*n.y*n.z+c[7].rgb*n.x*n.z)+c[6].rgb*0.315392*(3.0*n.z*n.z-1.0)+c[8].rgb*0.546274*(n.x*n.x-n.y*n.y)),vec3f(0.0));
}
fn clouds(p: vec3f)->f32{ let q=p.xz-g.sun.xz/g.sun.y*(p.y-300.0)*1.0; let n=smoothstep(0.40,0.54,fb(q/420.0+vec2f(3.7,1.9))); let e=(p.xz-vec2f(15.0,-5.0))/vec2f(125.0,85.0); let field=1.0-smoothstep(0.75,1.25,length(e)+0.35*(fb(p.xz/40.0)-0.5)); return mix(0.16,1.0,max(n*smoothstep(-20.0,60.0,abs(p.z-120.0)-10.0),field)); }
fn shadow1(p: vec3f, i: i32, r: f32, seed: f32)->f32{
  let q=g.sh[i]*vec4f(p,1.0); let uv=q.xy*vec2f(0.5,-0.5)+0.5; var s=0.0; let a=seed*6.283; let ca=cos(a); let sa=sin(a);
  for(var k=0;k<12;k++){ let t=(f32(k)+0.5)/12.0; let b=f32(k)*2.39996; let o=vec2f(cos(b),sin(b))*sqrt(t)*r; let w=vec2f(o.x*ca-o.y*sa,o.x*sa+o.y*ca);
    s+=textureSampleCompareLevel(shm,shs,uv+w/4096.0,i,q.z+0.00005); } return s/12.0;
}
fn shadow(p: vec3f, n: vec3f, fc: vec2f)->f32{ return shade(p,n,fc)*clouds(p); }
fn shade(p: vec3f, n: vec3f, fc: vec2f)->f32{
  let seed=fract(52.9829189*fract(dot(floor(fc),vec2f(0.06711056,0.00583715))));
  for(var i=0;i<3;i++){ let sz=g.csz[i]; let pp=p+n*(sz/4096.0*2.5)+g.sun.xyz*(sz/4096.0*1.5); let q=(g.sh[i]*vec4f(pp,1.0)).xyz; if(max(abs(q.x),abs(q.y))<0.96){ return shadow1(pp,i,select(1.6,2.6,i==0),seed); } }
  return 1.0;
}
fn haze(c: vec3f, p: vec3f)->vec3f{
  let v=p-g.eye.xyz; let d=length(v); let dir=v/d; let H=95.0; let k=g.misc.x;
  let y0=g.eye.y; let dy=v.y; var od=k*exp(-max(y0,-20.0)/H)*d; if(abs(dy)>0.01){ od*=(1.0-exp(-dy/H))/(dy/H); }
  od+=max(d-120.0,0.0)*0.00015; let mu=max(dot(dir,g.sun.xyz),0.0);
  let t=exp(-od*vec3f(0.80,1.0,1.28)); let col=mix(sky(normalize(vec3f(dir.x,0.10,dir.z)),6.0),amb(vec3f(0,1,0)),0.25)*0.92+g.sunc.rgb*0.05*pow(mu,6.0);
  return c*t+col*(1.0-t);
}
struct Surf{ alb: vec3f, n: vec3f, ro: f32, ao: f32, tr: f32, me: f32 };
fn lit(s: Surf, p: vec3f, sh: f32)->vec4f{
  let v=normalize(g.eye.xyz-p); let l=g.sun.xyz; let h=normalize(v+l); let nl=max(dot(s.n,l),0.0); let nv=max(dot(s.n,v),0.02); let nh=max(dot(s.n,h),0.0);
  let a=s.ro*s.ro; let a2=a*a; let d=a2/(PI*pow(nh*nh*(a2-1.0)+1.0,2.0)); let k=(s.ro+1.0)*(s.ro+1.0)/8.0; let vis=0.25/((nl*(1.0-k)+k)*(nv*(1.0-k)+k));
  let f0=mix(vec3f(0.04),s.alb,s.me); let dif=s.alb*(1.0-s.me); let f=f0+(1.0-f0)*pow(1.0-max(dot(v,h),0.0),5.0);
  let wrap=mix(nl,max((dot(s.n,l)+0.35)/1.35,0.0),s.tr); let back=s.tr*pow(max(dot(-v,l),0.0),3.0)*0.55;
  let sun=g.sunc.rgb*sh*(dif/PI*(wrap+back*vec3f(1.1,1.15,0.6))+d*vis*f*nl*select(1.0,0.35,s.tr>0.0));
  let bounce=vec3f(0.10,0.095,0.05)*g.sunc.rgb*0.10*(0.5-0.5*s.n.y);
  let rr=reflect(-v,s.n); let fe=f0+(max(vec3f(1.0-s.ro),f0)-f0)*pow(1.0-nv,5.0); let refl=mix(sky(rr,2.0+s.ro*5.0),amb(rr),clamp(s.ro*1.4-0.4,0.0,1.0))*mix(0.35,1.0,smoothstep(-0.4,0.2,rr.y));
  let am=(amb(s.n)+bounce/PI)*dif*s.ao+refl*fe*s.ao*(1.0-0.6*s.ro)*select(1.0,0.0,s.tr>0.0);
  let c=sun+am; return vec4f(c,clamp(dot(am,vec3f(0.33))/max(dot(c,vec3f(0.33)),1e-5),0.0,1.0));
}
// ---- ground
struct L{ a: vec4f, n: vec4f };
fn lay(i: i32, p: vec2f, sz: f32, dx: vec2f, dy: vec2f)->L{
  // Two offsets of the same scan, swapped by noise, hide the repeat.
  let k=vn(p/(sz*1.7)+f32(i)*3.1)*6.0; let i0=floor(k); let f=smoothstep(0.25,0.75,k-i0); let uv=p/sz;
  let o0=vec2f(h2(vec2f(i0,3.0)),h2(vec2f(i0,9.0))); let o1=vec2f(h2(vec2f(i0+1.0,3.0)),h2(vec2f(i0+1.0,9.0)));
  var r: L; r.a=mix(textureSampleGrad(ta,rep,uv+o0,i,dx/sz,dy/sz),textureSampleGrad(ta,rep,uv+o1,i,dx/sz,dy/sz),f);
  r.n=mix(textureSampleGrad(tn,rep,uv+o0,i,dx/sz,dy/sz),textureSampleGrad(tn,rep,uv+o1,i,dx/sz,dy/sz),f); return r;
}
fn avg(i: i32)->vec3f{ return textureSampleLevel(ta,rep,vec2f(0.5),i,11.0).rgb; }
fn meadow(p: vec2f)->vec3f{
  let big=fb(p/95.0); let mid=fb(p/23.0+11.0); let small=fb(p/6.0+5.0); let d=big*0.55+mid*0.30+small*0.15;
  let lush=vec3f(0.044,0.064,0.019); let mid1=vec3f(0.084,0.096,0.031); let dry=vec3f(0.165,0.145,0.075);
  var c=mix(lush,mid1,smoothstep(0.34,0.52,d)); c=mix(c,dry,smoothstep(0.53,0.70,d)*0.8); c=mix(vec3f(dot(c,vec3f(0.33))),c,0.82); return c*(0.82+0.36*small);
}
struct TO{ @builtin(position) c: vec4f, @location(0) w: vec3f };
fn landv(vi: u32, ii: u32)->TO{
  // near: 1024 strips of 1 m; far: 640 strips of 16 m
  let far=ii>=1024u; let row=select(ii,ii-1024u,far); let n=select(1024.0,640.0,far); let cell=select(1.0,16.0,far);
  let q=vec2f(f32(vi/2u),f32(row)+f32(vi&1u)); let p=(q-n*0.5)*cell; var y=height(p);
  if(far){ let e=max(abs(p.x),abs(p.y)); y-=(1.0-smoothstep(NEAR*0.5-1.0,NEAR*0.5+40.0,e))*4.0; if(e<NEAR*0.5-40.0){ y-=60.0; } }
  var o: TO; o.w=vec3f(p.x,y,p.y); o.c=g.vp*vec4f(o.w,1.0); return o;
}
@vertex fn vs_land(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32)->TO{ return landv(vi,ii); }
@vertex fn vs_land_sh(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32)->@builtin(position) vec4f{
  return landv(vi,ii).c;
}
// Near shadow maps: the same ground in 4 m cells, sunk a little so it never shades itself.
@vertex fn vs_land_sh4(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32)->@builtin(position) vec4f{
  let p=(vec2f(f32(vi/2u),f32(ii)+f32(vi&1u))-128.0)*4.0; return g.vp*vec4f(p.x,height(p)-0.3,p.y,1.0);
}
@fragment fn fs_land(i: TO)->@location(0) vec4f{
  let p=i.w.xz; let dx=dpdx(p); let dy=dpdy(p); let dist=distance(i.w,g.eye.xyz); let e=max(abs(p.x),abs(p.y)); let near=e<NEAR*0.5;
  if(!near && i.w.y<height(p)-20.0){ discard; }
  let gn=lnormal(p,dist);
  var A=vec4f(0.0); var B=vec4f(0.0); if(near){ A=textureSampleLevel(ma,cla,p/NEAR+0.5,0.0); B=textureSampleLevel(mb,cla,p/NEAR+0.5,0.0); } else { A=vec4f(0.0,0.0,0.0,textureSampleLevel(mf,cla,p/FAR+0.5,0.0).a); }
  let rag=fb(p/3.1)-0.5; let rag2=fb(p/0.9)-0.5;
  // grass
  let tint=meadow(p); let g1=lay(4,p,2.6,dx,dy); let g2=lay(0,p,17.0,dx,dy);
  var alb=tint*mix(pow(min(g1.a.rgb/avg(4),vec3f(1.9)),vec3f(mix(1.75,1.0,smoothstep(60.0,220.0,dist)))),min(g2.a.rgb/max(avg(0),vec3f(0.03)),vec3f(1.45)),0.45); var nt=mix(g1.n,g2.n,0.15); var hh=g1.a.a;
  let t1=vn(p*4.6); let t2=vn(p*11.0+9.0); let t3=vn(p*1.7+3.0); let tf=t1*0.45+t2*0.30+t3*0.25; let near1=1.0-smoothstep(350.0,900.0,dist);
  let tuft=mix(1.0,mix(0.76,1.17,smoothstep(0.25,0.75,tf)),near1); alb*=tuft; let te=0.06;
  let tg=vec2f(vn((p+vec2f(te,0.0))*4.6)-t1,vn((p+vec2f(0.0,te))*4.6)-t1)/te*0.035*near1;
  // trampled grass between the tufts: broken by scraps of earth and straw
  let scr=(1.0-smoothstep(120.0,300.0,dist))*smoothstep(0.50,0.62,fb(p/0.55+3.0)*0.6+fb(p/2.3)*0.4+B.w*0.22); if(scr>0.0){ let l=lay(5,p,2.1,dx,dy); alb=mix(alb,l.a.rgb*vec3f(0.33,0.31,0.21),scr*0.75); nt=mix(nt,l.n,scr*0.8); }
  // bare, trodden earth
  let bare=smoothstep(0.38,0.80,B.w+rag*0.8+rag2*0.7+(fb(p/17.0+31.0)-0.62)*1.2); if(bare>0.0){ let l=lay(5,p,3.4,dx,dy); let w=smoothstep(0.3,0.7,bare+(l.a.a-hh)*0.6); let m=lay(1,p,3.7,dx,dy); alb=mix(alb,mix(l.a.rgb*vec3f(0.36,0.35,0.28),m.a.rgb*0.95,0.35),w*0.82); nt=mix(nt,l.n,w); }
  // forest floor and far canopy
  let fo=smoothstep(0.25,0.55,A.a+rag*0.3); if(fo>0.0){ let l=lay(3,p,4.0,dx,dy); alb=mix(alb,mix(l.a.rgb*vec3f(0.34,0.33,0.22),vec3f(0.024,0.034,0.014),smoothstep(150.0,500.0,dist)),fo); nt=mix(nt,l.n,fo); }
  // rock on the steep
  let st=1.0-gn.y; let rk=smoothstep(select(0.20,0.27,dist>1200.0),select(0.34,0.46,dist>1200.0),st+rag*0.10+rag2*0.05)*(1.0-A.b);
  if(rk>0.0){ let sc=select(9.0,60.0,dist>1500.0); let q=select(vec2f(i.w.x,-i.w.y),vec2f(i.w.z,-i.w.y),abs(gn.x)>abs(gn.z)); let l=lay(7,q,sc,dpdx(q),dpdy(q)); alb=mix(alb,mix(l.a.rgb,vec3f(0.95,1.0,1.06)*dot(l.a.rgb,vec3f(0.33)),0.85)*0.62,rk); nt=mix(nt,l.n,rk); }
  // paddies: green rice, stubble or flooded mud
  if(A.b>0.02){ let row=sin(p.x*18.0+p.y*3.0)*0.5+0.5; let m=lay(1,p,3.0,dx,dy); var c=vec3f(0.0); let c1=vec3f(0.075,0.118,0.022)*(0.75+0.5*row); let c2=vec3f(0.25,0.19,0.085)*(0.7+0.5*row);
    let far1=smoothstep(60.0,140.0,dist); let rr=mix(row,0.5,far1);
    if(B.y<0.38){ c=m.a.rgb*0.8; } else if(B.y<0.72){ c=vec3f(0.070,0.108,0.021)*(0.7+0.6*rr)*(0.85+0.5*vn(p/2.0)); } else { c=mix(m.a.rgb,vec3f(0.185,0.155,0.088),0.35+0.5*rr)*(0.8+0.4*vn(p/1.5)); }
    alb=mix(alb,c,A.b*(1.0-B.z)); nt=mix(nt,m.n,A.b*(1.0-B.z)); alb=mix(alb,tint*0.95,A.b*B.z*0.8); }
  // stream bank and bed
  let lip=i.w.y+p.y*0.012+1.9; let bk=smoothstep(0.35,0.65,A.g+rag*0.9+rag2*0.5-smoothstep(0.5,1.5,lip+rag*1.2)*0.75); if(bk>0.0){ let l=lay(6,p,3.0,dx,dy); let m=lay(1,p,2.8,dx,dy); let k=smoothstep(0.3,0.7,vn(p/4.0)+(1.0-gn.y)*2.0); alb=mix(alb,mix(l.a.rgb*0.55,m.a.rgb*vec3f(0.62,0.66,0.66),k)*mix(0.45,1.0,smoothstep(0.0,0.5,lip)),bk); nt=mix(nt,mix(l.n,m.n,k),bk); }
  // road
  let rd=smoothstep(0.25,0.85,A.r+rag*0.35+rag2*0.55); var wet=0.0; if(rd>0.0){ let l=lay(5,p,2.7,dx,dy); let m=lay(1,p,3.7,dx,dy); let k=smoothstep(0.35,0.75,vn(p/5.0)); alb=mix(alb,mix(l.a.rgb*vec3f(0.36,0.36,0.33),m.a.rgb*1.5,k*0.7),rd); let zz=p.y; let rx=-38.0+26.0*sin(zz/95.0+0.6)+5.0*sin(zz/31.0); let sl=26.0/95.0*cos(zz/95.0+0.6)+5.0/31.0*cos(zz/31.0); let dr=abs(p.x-rx)/sqrt(1.0+sl*sl); let rut=exp(-pow((dr-0.95+rag*0.25)/0.30,2.0)); let mid=(1.0-smoothstep(0.25,0.65,dr+rag2*0.5))*smoothstep(0.35,0.6,vn(p/3.0)); alb=mix(alb*(1.0-0.42*rut*rd),tint*0.9,mid*rd*0.75); nt=mix(nt,mix(l.n,m.n,k),rd); }
  let dry=1.0-smoothstep(0.2,0.6,max(A.r,max(A.g,A.b))); nt.z=mix(nt.z,max(nt.z,0.86),dry); let nd=(nt.xy*2.0-1.0)*mix(1.25,0.55,smoothstep(100.0,600.0,dist)); let gk=(1.0-rk)*(1.0-A.r)*(1.0-A.b)*(1.0-bk); var n=normalize(gn+vec3f(nd.x,0.0,-nd.y)*0.9-vec3f(tg.x,0.0,tg.y)*gk);
  // Far woods: a rough canopy where single trees are no longer drawn.
  var ao=nt.w; let can=A.a*smoothstep(1500.0,2100.0,dist)*(1.0-rk);
  if(can>0.0){ let q=p/mix(11.0,46.0,smoothstep(1800.0,3600.0,dist)); let c=vn(q); let c2=vn(q*2.1+4.0); let gx=vn(q+vec2f(0.25,0.0))-c; let gy=vn(q+vec2f(0.0,0.25))-c; n=normalize(mix(n,gn+vec3f(-gx,0.0,-gy)*mix(3.0,0.7,smoothstep(1800.0,3600.0,dist)),can)); alb=mix(alb,mix(vec3f(0.028,0.042,0.018),vec3f(0.050,0.066,0.022),c2),can); ao=mix(ao,0.45+0.55*c,can); }
  var s: Surf; s.alb=clamp(alb,vec3f(0.005),vec3f(0.7)); s.n=n; s.ro=clamp(nt.z,0.5,1.0); s.ao=ao*mix(1.0,0.55,fo*(1.0-can)); s.tr=0.0; s.me=0.0;
  let fl=smoothstep(0.35,0.6,B.x); let sh=shadow(i.w,gn,i.c.xy); var c=lit(s,i.w,sh);
  if(fl>0.0){ let v=normalize(g.eye.xyz-i.w); let q=p*1.7; let wn=normalize(vec3f((vn(q+g.res.z*0.4)-0.5)*0.012,1.0,(vn(q.yx+7.0-g.res.z*0.3)-0.5)*0.012)); c=mix(c,water(c.rgb*0.55,wn,v,sh),fl); }
  return vec4f(haze(c.rgb,i.w),c.a);
}
fn water(under: vec3f, n: vec3f, v: vec3f, sh: f32)->vec4f{
  let f=0.02+0.98*pow(1.0-max(dot(n,v),0.0),5.0); let r=reflect(-v,n); let hs=normalize(v+g.sun.xyz); let sp=pow(max(dot(n,hs),0.0),900.0)*18.0*f;
  return vec4f(under*(1.0-f)+sky(r,2.0)*f+g.sunc.rgb*sh*sp,0.2);
}
// ---- stream surface
struct WO{ @builtin(position) c: vec4f, @location(0) w: vec3f };
@vertex fn vs_water(@location(0) p: vec3f)->WO{ var o: WO; o.w=p; o.c=g.vp*vec4f(p,1.0); return o; }
@fragment fn fs_water(i: WO)->@location(0) vec4f{
  let d=i.w.y-height(i.w.xz); if(d<0.0){ discard; } let v=normalize(g.eye.xyz-i.w); let t=g.res.z; let p=i.w.xz;
  let q=p*vec2f(2.6,1.5)+vec2f(0.0,-t*0.9); let e=0.15; let a=fb(q); let wa=-0.35/(1.0+distance(i.w,g.eye.xyz)*0.012); var n=vec3f((fb(q+vec2f(e,0.0))-a)*wa,1.0,(fb(q+vec2f(0.0,e))-a)*wa); n=normalize(n);
  let sh=shadow(i.w,vec3f(0,1,0),i.c.xy); let bed=textureSample(ta,rep,(p+n.xz*0.5)/3.0,6).rgb; let vd=d/max(v.y,0.25); let tr=exp(-vd*vec3f(1.5,0.95,1.05)); let inl=(amb(vec3f(0,1,0))+g.sunc.rgb*sh*g.sun.y/PI);
  let under=inl*(bed*0.6*tr+vec3f(0.020,0.032,0.024)*(1.0-tr)); let foam=smoothstep(0.66,0.80,fb(p*2.6+vec2f(0.0,-t*1.5))+0.30*(1.0-smoothstep(0.0,0.22,d)))*0.35*(1.0-smoothstep(0.25,0.5,d));
  var c=water(under,n,v,sh); c=vec4f(mix(c.rgb,inl*0.55,foam),0.2); return vec4f(haze(c.rgb,i.w),smoothstep(0.0,0.10,d));
}
// ---- instanced models
struct VI{ @location(0) p: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f, @location(3) ao: f32, @location(4) l: u32,
  @location(5) ip: vec3f, @location(6) sc: f32, @location(7) yaw: f32, @location(8) seed: f32, @location(9) kind: u32, @location(10) up: vec2f, @location(11) an: vec2u, @location(12) j: vec4u, @location(13) jw: vec4f, @location(14) fr: vec2u };
@group(0) @binding(15) var<storage, read> bones: array<vec4f>;
struct VO{ @builtin(position) c: vec4f, @location(0) w: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f, @location(3) ao: f32, @location(4) @interpolate(flat) l: u32, @location(5) @interpolate(flat) seed: f32, @location(6) @interpolate(flat) kind: u32, @location(7) hgt: f32, @location(8) root: vec2f, @location(9) cl: f32, @location(10) md: vec3f };
@vertex fn vs_mesh(i: VI)->VO{ var o=meshv(i,g.eye.xyz-i.ip); o.cl=clouds(o.w); if(i.kind==2u){ o.md=meadow(o.w.xz); } return o; }
@vertex fn vs_mesh_sh(i: VI)->VO{ return meshv(i,g.sun.xyz); }
fn meshv(i0: VI, to: vec3f)->VO{
  var i=i0;
  if(i.an.y!=0u){ // a moving man: this frame's bones, each man at his own point in the step
    let fr=i.an.y&0xffffu; let nb=i.an.y>>16u; let tick=u32((g.res.z+i.seed*7.0)*30.0); let b=i.an.x+(tick%fr)*nb; let old=bitcast<f32>(i.fr.y); let b2=(i.fr.x&0xffffffu)+(tick%max(i.fr.x>>24u,1u))*nb; let w=i.jw/max(dot(i.jw,vec4f(1.0)),0.01);
    var x=vec4f(0.0); var y=vec4f(0.0); var z=vec4f(0.0);
    for(var k=0;k<4;k++){ if(w[k]>0.0){ let o=(b+i.j[k])*3u; var m0=bones[o]; var m1=bones[o+1u]; var m2=bones[o+2u];
      if(old>0.0){ let q=(b2+i.j[k])*3u; m0=mix(m0,bones[q],old); m1=mix(m1,bones[q+1u],old); m2=mix(m2,bones[q+2u],old); }
      x+=m0*w[k]; y+=m1*w[k]; z+=m2*w[k]; } }
    let p=vec4f(i.p,1.0); i.p=vec3f(dot(x,p),dot(y,p),dot(z,p)); i.n=vec3f(dot(x.xyz,i.n),dot(y.xyz,i.n),dot(z.xyz,i.n));
  }
  if(i.l>=1000u){ // far tree: the nearest of nine baked views, turned to face the viewer
    let d=normalize(to.xz); let th=atan2(d.x*cos(i.yaw)-d.y*sin(i.yaw),d.x*sin(i.yaw)+d.y*cos(i.yaw)); let k=(i32(round(th/6.2831853*9.0))+9)%9;
    var o: VO; o.w=i.ip+vec3f(d.y*i.p.x,i.p.y,-d.x*i.p.x)*i.sc; o.c=g.vp*vec4f(o.w,1.0); o.n=vec3f(d.x,0.6,d.y); o.uv=(vec2f(f32(k%3),f32(k/3))+mix(vec2f(0.006),vec2f(0.994),i.uv))*(341.0/1024.0); o.ao=i.yaw; o.l=i.l-1000u; o.seed=i.seed; o.kind=i.kind+10u; o.hgt=i.p.y*i.sc; o.root=i.up; return o; }
  let c=cos(i.yaw); let s=sin(i.yaw); var p=i.p*i.sc; p=vec3f(p.x*c+p.z*s,p.y,-p.x*s+p.z*c); var n=vec3f(i.n.x*c+i.n.z*s,i.n.y,-i.n.x*s+i.n.z*c);
  if(i.kind==2u||i.kind==3u){ p.y+=-(p.x*i.up.x+p.z*i.up.y)/max(sqrt(1.0-dot(i.up,i.up)),0.3); }
  if(i.kind<=2u){ let w=sin(g.res.z*1.3+i.ip.x*0.15+i.ip.z*0.11+p.y*0.3)*0.006*p.y*select(1.0,6.0,i.kind==2u); p.x+=w; }
  var o: VO; o.w=i.ip+p; o.c=g.vp*vec4f(o.w,1.0); o.n=n; o.uv=i.uv; o.ao=i.ao; o.l=i.l; o.seed=i.seed; o.kind=i.kind; o.hgt=i.p.y*i.sc; o.root=i.up; return o;
}
fn cut(i: VO)->vec4f{ let t=textureSampleBias(aa,rep,i.uv,i.l,-0.7); return t; }
@fragment fn fs_mesh_sh(i: VO){ if(i.kind<=2u||i.kind>=10u){ if(textureSample(aa,rep,i.uv,i.l).a<0.35){ discard; } } }
fn detail(i: VO, k: f32)->vec3f{
  let t=textureSample(an,rep,i.uv,i.l).xyz*2.0-1.0; let dp1=dpdx(i.w); let dp2=dpdy(i.w); let du1=dpdx(i.uv); let du2=dpdy(i.uv); let n=normalize(i.n);
  let a=cross(dp2,n); let b=cross(n,dp1); let T=a*du1.x+b*du2.x; let B=a*du1.y+b*du2.y; let m=inverseSqrt(max(max(dot(T,T),dot(B,B)),1e-20)); return normalize(T*m*t.x*k-B*m*t.y*k+n*max(t.z,0.2));
}
// Men, buildings and props: full material maps, a little wear and tone per man.
fn made(i: VO)->vec4f{
  let a=textureSampleBias(xa,rep,i.uv,i.l,-0.6); let m=textureSampleBias(xn,rep,i.uv,i.l,-0.4); let t=vec3f(m.xy*2.0-1.0,0.0); let dp1=dpdx(i.w); let dp2=dpdy(i.w); let du1=dpdx(i.uv); let du2=dpdy(i.uv); let n=normalize(i.n);
  let c1=cross(dp2,n); let c2=cross(n,dp1); let T=c1*du1.x+c2*du2.x; let B=c1*du1.y+c2*du2.y; let q=inverseSqrt(max(max(dot(T,T),dot(B,B)),1e-20)); let tz=sqrt(max(1.0-dot(t.xy,t.xy),0.05));
  var s: Surf; s.n=normalize(T*q*t.x-B*q*t.y+n*tz); let r=i.seed; let dirt=smoothstep(0.55,0.0,i.hgt)*0.55; s.alb=a.rgb*(0.80+0.40*fract(r*5.3))*mix(vec3f(1.04,1.0,0.94),vec3f(0.95,1.0,1.05),fract(r*9.1));
  // Each army's cloth, lacing and banners take its colour: indigo (1) or red (-1). Skin, wood and iron are left alone.
  let hi=max(a.r,max(a.g,a.b))+1e-4; let red=smoothstep(0.55,0.75,(a.r-max(a.g,a.b))/hi); let blue=smoothstep(0.25,0.45,(a.b-a.r)/hi);
  if(i.root.x>0.5){ s.alb=mix(s.alb,mix(vec3f(0.024,0.040,0.098),vec3f(0.045,0.085,0.24),step(i.root.y,0.0))*(0.35+1.4*hi)*mix(1.0,0.55+0.9*fract(r*13.7),step(0.001,i.root.y)),max(red,blue*step(0.001,i.root.y))); } if(i.root.x< -0.5){ s.alb=mix(s.alb,vec3f(0.42,0.040,0.028)*(0.25+3.0*hi),blue*step(i.root.y,0.0)); }
  if(i.root.x< -0.5 && i.root.y>0.0){ s.alb=mix(s.alb,vec3f(0.125,0.018,0.014)*(0.35+1.6*hi)*mix(0.6,1.35,fract(r*13.7)),max(red,blue)); }
  // Lacquer: black, blue-black, russet or worn, from man to man.
  if(i.root.y>0.0){ let q=fract(r*31.3); let dark=(1.0-smoothstep(0.10,0.22,hi))*(1.0-max(red,blue)); let own=select(vec3f(1.55,0.62,0.50),vec3f(0.70,0.88,1.45),i.root.x>0.0); let tone=select(select(vec3f(0.62),vec3f(1.5,1.35,1.15),q>0.40),own,q>0.55); s.alb*=mix(vec3f(1.0),tone,dark); }
  if(i.root.y>0.0){ let wh=smoothstep(0.30,0.55,hi)*(1.0-smoothstep(0.18,0.30,(a.r-a.b)/hi))*(1.0-smoothstep(0.15,0.4,m.w)); s.alb*=mix(vec3f(1.0),vec3f(0.62,0.57,0.48)*mix(0.7,1.05,fract(r*17.9)),wh); }
  // Undyed sleeves: most men wear them dark, brown or in the army's colour. Told from a softer sample, so that no single texel of the weave is left undyed.
  let f=textureSampleBias(xa,rep,i.uv,i.l,1.6).rgb; let fh=max(f.r,max(f.g,f.b))+1e-4;
  if(i.root.y>0.0){ let pale=smoothstep(0.08,0.16,fh)*(1.0-smoothstep(0.32,0.44,(f.r-f.g)/fh))*smoothstep(0.25,0.40,(f.r-f.b)/fh)*(1.0-smoothstep(0.15,0.4,m.w)); let k=i.root.y; let own=select(vec3f(0.17,0.045,0.035),vec3f(0.035,0.055,0.12),i.root.x>0.0);
    let dye=select(select(vec3f(0.30,0.27,0.21),vec3f(0.095,0.070,0.048),k>0.18),own,k>0.42); s.alb=mix(s.alb,dye*(0.5+1.2*hi),pale); }
  s.alb=mix(s.alb,vec3f(0.13,0.10,0.065),dirt); s.ro=clamp(m.z+dirt*0.3,0.16,1.0); if(i.root.y>0.0){ s.ro=max(s.ro,mix(0.42,0.86,(1.0-m.w)*smoothstep(0.10,0.22,hi))); } s.me=m.w*(1.0-dirt); s.ao=a.a*mix(0.55,1.0,smoothstep(0.0,0.7,i.hgt)); s.tr=0.0;
  let c=lit(s,i.w,shade(i.w,n,i.c.xy)*i.cl); return vec4f(haze(c.rgb,i.w),c.a);
}
// Solid things only: no discard, so the GPU can skip what is hidden.
@fragment fn fs_made(i: VO)->@location(0) vec4f{ return made(i); }
// ---- smoke and dust: lit puffs that thin out where they meet the ground
struct PO{ @builtin(position) c: vec4f, @location(0) w: vec3f, @location(1) q: vec2f, @location(2) @interpolate(flat) k: vec4f };
@vertex fn vs_puff(@builtin(vertex_index) vi: u32, @location(0) p: vec4f, @location(1) k: vec4f)->PO{
  let q=vec2f(f32(vi&1u),f32(vi>>1u))*2.0-1.0; let f=normalize(p.xyz-g.eye.xyz); let r=normalize(cross(f,vec3f(0,1,0))); let u=cross(r,f);
  var o: PO; o.w=p.xyz+(r*q.x+u*q.y)*p.w; o.c=g.vp*vec4f(o.w,1.0); o.q=q; o.k=k; return o;
}
@fragment fn fs_puff(i: PO)->@location(0) vec4f{
  let r=length(i.q); if(r>1.0){ discard; } let a=i.k.x*6.283; let q=vec2f(i.q.x*cos(a)-i.q.y*sin(a),i.q.x*sin(a)+i.q.y*cos(a)); let n=fb(q*1.7+i.k.x*37.0)*0.6+fb(q*4.3-i.k.x*19.0)*0.4;
  let d=smoothstep(0.30,0.78,n+0.42*(1.0-r)-0.10)*(1.0-smoothstep(0.55,1.0,r)); let al=d*i.k.y*smoothstep(0.0,1.6,i.w.y-height(i.w.xz)+0.25*n); if(al<0.003){ discard; }
  let f=normalize(i.w-g.eye.xyz); let rt=normalize(cross(f,vec3f(0,1,0))); let up=cross(rt,f); let nn=normalize(rt*i.q.x+up*i.q.y-f*sqrt(max(1.0-r*r,0.0))*0.8+vec3f(0.0,(n-0.5)*1.5,0.0));
  let col=mix(vec3f(0.20,0.235,0.28),vec3f(0.27,0.235,0.175),i.k.z)*mix(1.0,0.25,i.k.w); let l=max(dot(nn,g.sun.xyz)*0.5+0.5,0.0); let fw=pow(max(dot(f,g.sun.xyz),0.0),4.0)*0.6;
  let c=col*(g.sunc.rgb*shadow(i.w,vec3f(0,1,0),i.c.xy)*(l*l*0.75+fw)/PI*1.3+amb(nn)); return vec4f(haze(c,i.w),al);
}
@fragment fn fs_mesh(i0: VO)->@location(0) vec4f{
  var i=i0; var far=1.0; if(i.kind>=10u){ i.kind-=10u; let t=textureSample(an,rep,i.uv,i.l); let n=normalize(t.xyz*2.0-1.0); let c=cos(i.ao); let s=sin(i.ao); i.n=vec3f(n.x*c+n.z*s,n.y,-n.x*s+n.z*c); i.ao=t.w*0.62; far=0.78; }
  let t=cut(i); if(t.a<0.38 && i.kind<=2u){ discard; } var s: Surf; s.ro=0.85; s.ao=i.ao; s.tr=0.0; s.me=0.0; s.alb=t.rgb; s.n=detail(i,1.0); let r=i.seed;
  s.alb*=far;
  if(i.kind==0u||i.kind==1u){ // foliage: natural, slightly different on every tree
    s.n=normalize(i.n); s.tr=0.42; s.ro=0.62; let l=dot(t.rgb,vec3f(0.3,0.6,0.1)); let base=mix(vec3f(l),t.rgb,0.80); let warm=mix(vec3f(0.74,0.92,0.66),vec3f(1.0,1.0,0.62),fract(r*7.3)); s.alb=base*warm*(0.30+0.24*fract(r*3.1)); s.ao=i.ao*i.ao;
    if(i.kind==0u){ s.alb*=vec3f(0.80,0.92,0.62); }
    s.ao*=mix(1.0,mix(0.25,1.45,smoothstep(1.5,10.0,i.hgt)),smoothstep(120.0,350.0,distance(i.w,g.eye.xyz))); // far crowns: light above, dark below, even out of the sun
  } else if(i.kind==2u){ let a=textureSampleLevel(aa,rep,vec2f(0.5),i.l,9.0).rgb; let m=i.md; let k=smoothstep(0.0,0.45,i.hgt);
    let q=normalize(vec3f(i.root.x,sqrt(1.0-dot(i.root,i.root)),i.root.y)); s.n=normalize(q+i.n*0.35); s.tr=0.8; s.ro=0.75; s.alb=mix(m,m*clamp(t.rgb/max(a,vec3f(0.02)),vec3f(0.4),vec3f(2.0)),0.6)*mix(0.72,1.32,k)*(0.8+0.4*fract(r*5.7)); s.ao=mix(0.45,1.0,k);
  } else if(i.kind==3u){ s.alb=mix(t.rgb,vec3f(dot(t.rgb,vec3f(0.33))),0.45)*0.72; let ms=smoothstep(0.55,0.9,s.n.y+0.35*(fb(i.w.xz*1.3)-0.5)); s.alb=mix(s.alb,vec3f(0.050,0.062,0.020),ms*0.65); s.ao=mix(0.5,1.0,smoothstep(0.0,0.8,i.hgt)); }
  
  let sh=shade(i.w,normalize(i.n),i.c.xy)*i.cl; let c=lit(s,i.w,sh); return vec4f(haze(c.rgb,i.w),c.a);
}
// ---- sky
struct FO{ @builtin(position) c: vec4f, @location(0) uv: vec2f };
@vertex fn vs_full(@builtin(vertex_index) i: u32)->FO{ let p=vec2f(f32((i<<1u)&2u),f32(i&2u)); var o: FO; o.c=vec4f(p*2.0-1.0,0.0,1.0); o.uv=vec2f(p.x,1.0-p.y); return o; }
@fragment fn fs_sky(i: FO)->@location(0) vec4f{
  let q=g.ivp*vec4f(i.uv.x*2.0-1.0,1.0-i.uv.y*2.0,0.0005,1.0); let d=normalize(q.xyz/q.w-g.eye.xyz); let c=min(sky(d,0.0),vec3f(60.0));
  let h=haze(c,g.eye.xyz+d*9000.0); return vec4f(mix(h,c,smoothstep(0.0,0.16,d.y)),0.0);
}
