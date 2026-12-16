// SunoLibrary. Optical profile from src/glass.rs and src/style.rs.
// Distances are logical pixels, texture coordinates are physical pixels.
float glass_height(float t) {
    float x = 1.0-t;
    return sqrt(sqrt(saturate(1.0-x*x*x*x)));
}
float2 glass_ring(float t, float bezel, float limit, bool thin) {
    float thickness=bezel*(thin ? 0.92 : 1.95);
    float h=glass_height(t);
    float slope=(glass_height(min(t+0.001,1.0))-h)*1000.0*thickness/bezel;
    // sin(atan(slope)), then tan(asin(sin_i / ior)).
    float sin_t=slope*rsqrt(1.0+slope*slope)/(thin ? 1.5 : 1.62);
    float bend=h*thickness*(slope-sin_t*rsqrt(1.0-sin_t*sin_t));
    float x=1.0-t;
    return float2(limit*tanh(min(bend/limit,8.0)),floor(255.0-(thin ? 30.0 : 48.0)*x*x*x)/255.0);
}
float2 glass_optics(float t,float bezel,float limit,bool thin) {
    float2 ends;
    if(thin) {
        ends=t<0.05 ? float2(0,0.05) : t<0.18 ? float2(0.05,0.18) :
            t<0.4 ? float2(0.18,0.4) : t<0.65 ? float2(0.4,0.65) : float2(0.65,1);
    } else {
        ends=t<0.05 ? float2(0,0.05) : t<0.15 ? float2(0.05,0.15) :
            t<0.25 ? float2(0.15,0.25) : t<0.36 ? float2(0.25,0.36) :
            t<0.48 ? float2(0.36,0.48) : t<0.66 ? float2(0.48,0.66) :
            t<0.84 ? float2(0.66,0.84) : float2(0.84,1);
    }
    return lerp(glass_ring(ends.x,bezel,limit,thin),glass_ring(ends.y,bezel,limit,thin),
        saturate((t-ends.x)/(ends.y-ends.x)));
}

float4 glass_fragment(Quad q,float2 pos) {
    uint kind=batch_pad.x & 255u;
    float dpi=asfloat(batch_pad.z);
    float2 extent=q.bounds.size/dpi;
    float span=min(extent.x,extent.y);
    float radius=min(asfloat(batch_pad.y),span*0.5);
    float2 p=(pos-q.bounds.origin)/dpi-extent*0.5;
    float2 v=abs(p)-extent*0.5+radius;
    float2 external=max(v,0.0);
    float depth=radius-length(external)-min(0.0,max(v.x,v.y));
    float coverage=saturate(depth*dpi+0.5);
    bool thin=kind==1 || kind==6 || kind==7 || kind==9;
    bool floating=kind==5 || kind==6 || kind==9;
    float bezel=clamp(radius-1.0,1.0,thin ? 5.0 : 8.0);
    // The clear center already contains the correct scene.
    if(coverage==0 || (!floating && depth>=bezel)) discard;
    float2 normal=sign(p)*external/max(length(external),0.0001);
    float2 ray=float2(0,1);
    if(kind==9) {
        // Flat pane with rolled horizontal edges, including the flush lower lip.
        float edge=extent.y*0.5-abs(p.y);
        normal=float2(0,sign(p.y));
        if(edge<5.0) ray=glass_optics(saturate(edge/5.0),5.0,4.0,true);
    } else if(depth<bezel) ray=glass_optics(depth/bezel,bezel,thin ? 4.0 : span*0.60,thin);
    float2 origin=max(0.0,floor(floating ? q.bounds.origin : max(q.bounds.origin,q.content_mask.origin)));
    float2 end=min(global_viewport_size,ceil(floating ? q.bounds.origin+q.bounds.size : min(q.bounds.origin+q.bounds.size,q.content_mask.origin+q.content_mask.size)));
    uint w,h;
    t_sprite.GetDimensions(w,h);
    float2 uv=clamp(pos-origin-normal*ray.x*dpi,0.5,max(0.5,end-origin-0.5))/float2(w,h);
    float lod=floating ? clamp(round(log2((kind==5 ? 16.0 : 10.0)*dpi)),3,5) : 0;
    float3 color=t_sprite.SampleLevel(s_sprite,uv,lod).rgb*ray.y;
    if(kind==9) {
        float top=pos.y/dpi-q.bounds.origin.y/dpi;
        float bottom=extent.y-top;
        float sheen=1.0-smoothstep(0.0,extent.y*0.65,top);
        float lip=1.0-smoothstep(0.0,1.5,bottom);
        color=lerp(color,float3(8,12,18)/255.0,0.64+0.13*sheen);
        color+=float3(0.78,0.89,1.0)*(0.052*sheen+0.14*lip+0.10*saturate(1.3-top));
        return float4(color,coverage*q.border_color.a);
    }
    if(kind==5) color=lerp(color,float3(12,16,23)/255.0,184.0/255.0);
    if(kind==6) color=lerp(color,float3(17,21,28)/255.0,178.0/255.0);
    bool inset=kind==3;
    float strength=inset ? 0.85 : kind==1 ? 1.14 : 1.0;
    float d=max(0.0,depth)/strength;
    float intensity=d<0.8 ? lerp(0.2,1.0,d/0.8) : d<1.7 ? lerp(1.0,0.22,(d-0.8)/0.9) : 0.22*saturate((3.0-d)/1.3);
    float lightDir=dot(normal,float2(-0.56,-0.83));
    float light=pow(abs(lightDir),5.0)*(lightDir>0 ? 105.0 : 65.0);
    float2 cursor=float2(q.background.solid.s,q.background.solid.l)*(extent+64.0)-32.0;
    float2 rimPoint=p+extent*0.5+normal*depth;
    float proximity=0;
    if(kind!=6 && all(cursor>-32.0) && all(cursor<extent+32.0))
        proximity=saturate(1.0-length(cursor-rimPoint)/110.0)*60.0;
    float reflected=(float)((batch_pad.x >> (normal.x<0 ? 8 : 16)) & 255u)/255.0;
    color=lerp(color,float3(0.65,0.84,1.0),reflected*abs(normal.x)*intensity*0.12);
    bool dark=inset && lightDir>0;
    color=lerp(color,dark ? 0.0 : 1.0,intensity*(dark ? light+40.0 : (light+proximity+9.0)*strength)/255.0);
    float opacity=kind==6 && q.background.solid.h!=0.296875 ? saturate(q.background.solid.a*255.0/178.0) : q.border_color.a;
    return float4(color,coverage*opacity);
}
