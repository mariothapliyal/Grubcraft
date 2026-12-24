struct G { vp: mat4x4f, ivp: mat4x4f, sh: array<mat4x4f,3>, eye: vec4f, sun: vec4f, sunc: vec4f, res: vec4f, sph: array<vec4f,9>, csz: vec4f, misc: vec4f };
@group(0) @binding(0) var<uniform> g: G;
@group(0) @binding(1) var lin: sampler;
@group(0) @binding(2) var a: texture_2d<f32>;
@group(0) @binding(3) var b: texture_2d<f32>;
@group(0) @binding(4) var z: texture_depth_2d;
struct FO{ @builtin(position) c: vec4f, @location(0) uv: vec2f };
@vertex fn vs_full(@builtin(vertex_index) i: u32)->FO{ let p=vec2f(f32((i<<1u)&2u),f32(i&2u)); var o: FO; o.c=vec4f(p*2.0-1.0,0.0,1.0); o.uv=vec2f(p.x,1.0-p.y); return o; }
fn wpos(uv: vec2f)->vec3f{ let s=vec2f(textureDimensions(z)); let d=textureLoad(z,vec2i(clamp(uv,vec2f(0.0),vec2f(0.9999))*s),0); let q=g.ivp*vec4f(uv.x*2.0-1.0,1.0-uv.y*2.0,max(d,1e-6),1.0); return q.xyz/q.w; }
@fragment fn fs_ao(i: FO)->@location(0) vec4f{
  let p=wpos(i.uv); let dist=distance(p,g.eye.xyz); if(dist>450.0){ return vec4f(1.0); } let px=1.0/vec2f(textureDimensions(z))*2.0;
  let r1=wpos(i.uv+vec2f(px.x,0.0))-p; let r2=p-wpos(i.uv-vec2f(px.x,0.0)); let d1=wpos(i.uv+vec2f(0.0,px.y))-p; let d2=p-wpos(i.uv-vec2f(0.0,px.y));
  let n=normalize(cross(select(d2,d1,dot(d1,d1)<dot(d2,d2)),select(r2,r1,dot(r1,r1)<dot(r2,r2)))); let no=fract(52.9829189*fract(dot(floor(i.c.xy),vec2f(0.06711056,0.00583715))))*6.283;
  var o=0.0; for(var k=0;k<20;k++){ let t=(f32(k)+0.5)/20.0; let R=mix(0.35,3.2,t*t)*max(1.0,dist/160.0); let an=f32(k)*2.39996+no; let sr=R/dist*g.misc.y; let u=i.uv+vec2f(cos(an),sin(an)*g.res.x/g.res.y)*sr; let v=wpos(u)-p; let l=length(v)+1e-4; o+=max(dot(v/l,n)-0.12,0.0)*(1.0-smoothstep(R*0.8,R*2.2,l)); }
  return vec4f(clamp(1.0-o/20.0*2.6*(1.0-smoothstep(150.0,450.0,dist)),0.0,1.0));
}
@fragment fn fs_resolve(i: FO)->@location(0) vec4f{
  let s=vec2i(textureDimensions(a)); let ss=i32(g.misc.z); let o=vec2i(i.c.xy)*ss; var c=vec3f(0.0); var w=0.0; var ao=0.0; let ps=1.0/vec2f(textureDimensions(b));
  for(var y=-1;y<=1;y++){ for(var x=-1;x<=1;x++){ ao+=textureSampleLevel(b,lin,i.uv+vec2f(f32(x),f32(y))*ps,0.0).r; } } ao/=9.0;
  for(var y=0;y<ss;y++){ for(var x=0;x<ss;x++){ let t=textureLoad(a,min(o+vec2i(x,y),s-1),0); let q=t.rgb*(1.0-(1.0-ao)*mix(0.25,0.95,t.a)*step(0.001,t.a)); let k=1.0/(1.0+max(q.r,max(q.g,q.b))); c+=q*k; w+=k; } } return vec4f(c/w,1.0);
}
@fragment fn fs_down(i: FO)->@location(0) vec4f{ let p=0.75/vec2f(textureDimensions(a)); var c=vec3f(0.0); for(var y=-1;y<=1;y+=2){ for(var x=-1;x<=1;x+=2){ c+=min(textureSampleLevel(a,lin,i.uv+vec2f(f32(x),f32(y))*p,0.0).rgb,vec3f(12.0)); } } return vec4f(c*0.25,1.0); }
@fragment fn fs_up(i: FO)->@location(0) vec4f{ let p=1.0/vec2f(textureDimensions(a)); var c=vec3f(0.0); for(var y=-1;y<=1;y++){ for(var x=-1;x<=1;x++){ let w=f32((2-abs(x))*(2-abs(y))); c+=w*textureSampleLevel(a,lin,i.uv+vec2f(f32(x),f32(y))*p,0.0).rgb; } } return vec4f(c/16.0,1.0); }
fn film(x: vec3f)->vec3f{ // ACES fit (Hill)
  let m1=mat3x3f(0.59719,0.07600,0.02840,0.35458,0.90834,0.13383,0.04823,0.01566,0.83777); let m2=mat3x3f(1.60475,-0.10208,-0.00327,-0.53108,1.10813,-0.07276,-0.07367,-0.00605,1.07602);
  let v=m1*x; let q=(v*(v+0.0245786)-0.000090537)/(v*(0.983729*v+0.4329510)+0.238081); return clamp(m2*q,vec3f(0.0),vec3f(1.0)); }
@fragment fn fs_out(i: FO)->@location(0) vec4f{
  var c=mix(textureSampleLevel(a,lin,i.uv,0.0).rgb,textureSampleLevel(b,lin,i.uv,0.0).rgb,0.07)*g.misc.w; let d=(i.uv-0.5)*vec2f(1.0,0.8); c*=1.0-0.55*dot(d,d); c=film(c); c=mix(c,c*c*(3.0-2.0*c),0.55); let l=dot(c,vec3f(0.2126,0.7152,0.0722)); c=mix(vec3f(l),c,1.02);
  return vec4f(c+(fract(52.98*fract(dot(i.c.xy,vec2f(0.0671,0.00584))))-0.5)/255.0,1.0);
}
