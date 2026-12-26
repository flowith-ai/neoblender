// Standalone 960x600 RT HDR fast network proof. Model weights copyright Intel
// Corporation, Apache 2.0. See LICENSE-oidn-weights.txt. No WASI or threads.
#include <stdint.h>
#include <wasm_simd128.h>
#define API(name) __attribute__((export_name(#name)))
#define INLINE static inline __attribute__((always_inline))
#define MATH(name) __attribute__((import_module("Math"),import_name(#name)))
MATH(log) extern double ln(double);
MATH(exp) extern double ex(double);
MATH(pow) extern double power(double, double);
MATH(log2) extern double log_two(double);
MATH(exp2) extern double exp_two(double);

typedef float V __attribute__((vector_size(16)));
INLINE V get(const float *p) { return (V)wasm_v128_load(p); }
INLINE void put(float *p, V x) { wasm_v128_store(p, (v128_t)x); }
INLINE V repeat(float x) { return (V)wasm_f32x4_splat(x); }
INLINE V larger(V a, V b) { return (V)wasm_f32x4_pmax((v128_t)a, (v128_t)b); }
INLINE int round4(int n) { return (n + 3) & ~3; }

enum { W=960, H=600, NH=608, N=W*H, P=W*NH, TILES=16, MAX_IN=96, MAX_OUT=64 };
static float raw[9*N], rgb[3*N], features[12*P];
static float a[32*P], b[32*P];
static float p1[32*P/4], p2[32*P/16], p3[32*P/64], p4[32*P/256];
static float transformed[1285632], zero[MAX_IN];
static float X[36][TILES][MAX_IN], Y[36][TILES][MAX_OUT];
API(input) float *input(void) { return raw; }
API(output) float *output(void) { return rgb; }

// The build pins the entire TZA including its tensor directory. Values are
// IEEE half OIHW 3x3 filters and biases. Offsets below are bytes in that TZA.
static const unsigned char tza[] = {
#include "weights.inc"
};
_Static_assert(sizeof(tza) == 641480);
typedef struct {
    int inputs, outputs, weights_at, bias_at;
    float *kernel;
    float bias[MAX_OUT];
} Layer;
#define L(i,o,x,y) {.inputs=i,.outputs=o,.weights_at=x,.bias_at=y}
static Layer layers[] = {
    L( 9,32,    64,  5248), L(32,32,  5312, 23744), // enc_conv0,1
    L(32,32, 23808, 42240), L(32,32, 42304, 60736), // enc_conv2,3
    L(32,32, 60800, 79232), L(32,32, 79296, 97728), // enc_conv4,5a
    L(32,32, 97792,116224), L(64,64,116288,190016), // enc_conv5b,dec_conv4a
    L(64,64,190144,263872), L(96,64,264000,374592), // dec_conv4b,3a
    L(64,64,374720,448448), L(96,64,448576,559168), // dec_conv3b,2a
    L(64,32,559296,596160), L(41,32,596224,619840), // dec_conv2b,1a
    L(32,32,619904,638336), L(32, 3,638400,640128), // dec_conv1b,0
};
static float half_at(int off) {
    unsigned x = tza[off] | (unsigned)tza[off+1]<<8;
    unsigned e=(x>>10)&31, m=x&1023;
    if (e == 0) return (x>>15 ? -1.f : 1.f) * m * 0x1p-24f;
    union { unsigned bits; float f; } v = {.bits=((x&32768)<<16)|((e+112)<<23)|(m<<13)};
    return v.f;
}

// Match the shader's nonnegative half storage between layers. Compute in f32.
// Round nearest, ties to even. Half subnormals are on a fixed 2^-24 grid.
INLINE V half_relu(V value) {
    V x=larger(repeat(0),value);
    v128_t u=(v128_t)x;
    v128_t bit=wasm_v128_and(wasm_u32x4_shr(u,13),wasm_i32x4_splat(1));
    v128_t reg=wasm_i32x4_add(u,wasm_i32x4_add(wasm_i32x4_splat(4095), bit));
    reg=wasm_v128_and(reg,wasm_i32x4_splat(-8192));
    V sub=(x+repeat(0.5f))-repeat(0.5f);
    reg=wasm_v128_bitselect((v128_t)sub,reg,wasm_f32x4_lt(u,wasm_f32x4_splat(0x1p-14f)));
    return (V)wasm_v128_bitselect(wasm_i32x4_splat(0x7f800000),reg,
                                  wasm_f32x4_ge(u,wasm_f32x4_splat(65520.f)));
}

// Winograd F(4x4,3x3). Prepare G g G^T once, packed for multiplication
// in blocks of 16 output channels (only four for the RGB head).
static const float G[6][3]={
    {.25f,0,0}, {-1.f/6,-1.f/6,-1.f/6}, {-1.f/6,1.f/6,-1.f/6},
    {1.f/24,1.f/12,1.f/6}, {1.f/24,-1.f/12,1.f/6}, {0,0,1}
};
API(init) int init(void) {
    float *base=transformed;
    for(int layer=0;layer<16;++layer) {
        Layer *l=&layers[layer];
        int ic=round4(l->inputs), oc=round4(l->outputs), block=oc==4?4:16;
        l->kernel=base;
        for(int o=0;o<l->outputs;++o) {
            l->bias[o]=half_at(l->bias_at+2*o);
            for(int i=0;i<l->inputs;++i) {
                float k[3][3], mid[6][3];
                for(int y=0;y<3;++y) for(int x=0;x<3;++x)
                    k[y][x]=half_at(l->weights_at+2*((o*l->inputs+i)*9+3*y+x));
                for(int y=0;y<6;++y) for(int x=0;x<3;++x)
                    mid[y][x]=G[y][0]*k[0][x]+G[y][1]*k[1][x]+G[y][2]*k[2][x];
                for(int y=0;y<6;++y) for(int x=0;x<6;++x) {
                    int pos=(((y*6+x)*oc/block+o/block)*ic+i)*block+o%block;
                    base[pos]=mid[y][0]*G[x][0]+mid[y][1]*G[x][1]+mid[y][2]*G[x][2];
                }
            }
        }
        base+=36*ic*oc;
    }
    return base-transformed;
}

// 16x16 exposure bins, followed by 1024-lane tree reduction in the same
// order as ae_bins and ae_reduce. The .aov already stores per-pixel means.
INLINE float clean(float x,float low,float high) {
    return x!=x?0.f:x<low?low:x>high?high:x;
}
static float exposure(void) {
    float sums[1024], pixels[256];
    int counts[1024];
    enum { BX=(W+15)/16, BY=(H+15)/16 };
    for (int lane=0;lane<1024;++lane) {
        float sum=0;
        int count=0;
        for (int tile=lane;tile<BX*BY;tile+=1024) {
            int tx=tile%BX, ty=tile/BX;
            int x0=tx*W/BX,x1=(tx+1)*W/BX,y0=ty*H/BY,y1=(ty+1)*H/BY;
            for(int q=0;q<256;++q) {
                int x=x0+q%16,y=y0+q/16;
                float v=0;
                if(x<x1 && y<y1) {
                    float *c=raw+3*(W*y+x);
                    v=0.212671f*clean(c[0],0,__FLT_MAX__)+0.715160f*clean(c[1],0,__FLT_MAX__)
                      +0.072169f*clean(c[2],0,__FLT_MAX__);
                }
                pixels[q]=v;
            }
            for(int k=128;k;k/=2) for(int q=0;q<k;++q) pixels[q]+=pixels[q+k];
            float v=pixels[0]/((x1-x0)*(y1-y0));
            if(v>1e-8f) { sum+=(float)log_two(v); ++count; }
        }
        sums[lane]=sum;
        counts[lane]=count;
    }
    for(int k=512;k;k/=2) for(int q=0;q<k;++q) {
        sums[q]+=sums[q+k];
        counts[q]+=counts[q+k];
    }
    return counts[0]?0.18f/(float)exp_two(sums[0]/counts[0]):1.f;
}

static const float A=1.41283765e3f, B=1.64593172f, C=4.31384981e-1f, D=-2.94139609e-3f;
static const float E=1.92653254e-1f, F=6.26026094e-3f, J=9.98620152e-1f;
static float forward(float y) {
    if(y<=1.57945760e-6f) return A*y;
    if(y<=3.22087631e-2f) return B*(float)power(y,C)+D;
    return E*(float)ln(y+F)+J;
}
static float inverse(float x) {
    if(x<=2.23151711e-3f) return x/A;
    if(x<=3.70974749e-1f) return (float)power((x-D)/B,1.f/C);
    return (float)ex((x-J)/E)-F;
}
static void build_input(float scale,float norm) {
    for(int i=0;i<N;++i) {
        float *f=features+12*i;
        for(int c=0;c<3;++c) {
            f[c]=forward(clean(raw[3*i+c]*scale,0,__FLT_MAX__))*norm;
            f[c+3]=clean(raw[3*(N+i)+c],0,1);
            f[c+6]=clean(raw[3*(2*N+i)+c],-1,1)*0.5f+0.5f;
        }
        for(int c=0;c<12;c+=4) put(f+c,half_relu(get(f+c)));
    }
    // Channels 9..11 and rows H..NH remain zero throughout.
}

// Apply the six-point B^T data transform and four-point A^T output
// transform, four channels in parallel, on each axis.
INLINE void bt(const V d[6], V s[6]) {
    V r=d[4]-d[2]*4.f, q=d[3]-d[1]*4.f;
    V u=d[4]-d[2], v=(d[3]-d[1])*2.f;
    s[0]=(d[0]-d[2])*4.f+u;
    s[1]=r+q; s[2]=r-q;
    s[3]=u+v; s[4]=u-v;
    s[5]=(d[1]-d[3])*4.f+d[5]-d[3];
}
INLINE void at(const V d[6], V s[4]) {
    V r=d[1]+d[2], q=d[1]-d[2], u=d[3]+d[4], v=d[3]-d[4];
    s[0]=d[0]+r+u;
    s[1]=q+v*2.f;
    s[2]=r+u*4.f;
    s[3]=q+v*8.f+d[5];
}

// High-res skip inputs follow the nearest-neighbour upsampled channels.
// Compute their transforms separately to avoid allocating a concatenation.
static void transform(int t,int x0,int y0,const float *in,int width,int height,
                      int channels,int up,int start) {
    const float *source[6][6];
    for(int y=0;y<6;++y) for(int x=0;x<6;++x) {
        int sx=x0+x-1,sy=y0+y-1;
        source[y][x]=(unsigned)sx<(unsigned)width && (unsigned)sy<(unsigned)height
            ? in+(((sy>>up)*(width>>up)+(sx>>up))*channels) : zero;
    }
    for(int c=0;c<channels;c+=4) {
        V tmp[6][6];
        for(int y=0;y<6;++y) {
            V d[6];
            for(int x=0;x<6;++x) d[x]=get(source[y][x]+c);
            bt(d,tmp[y]);
        }
        for(int x=0;x<6;++x) {
            V d[6],s[6];
            for(int y=0;y<6;++y) d[y]=tmp[y][x];
            bt(d,s);
            for(int y=0;y<6;++y) put(&X[y*6+x][t][start+c],s[y]);
        }
    }
}

// Four tiles by sixteen channels. The RGB head uses a single SIMD vector.
// Standard Wasm SIMD multiplication followed by addition, no relaxed SIMD.
INLINE void dot4(const float *weights,int ic,int point,int t,int o,int vectors) {
    V acc[4][4];
    for(int m=0;m<4;++m) for(int j=0;j<vectors;++j) acc[m][j]=repeat(0);
    for(int i=0;i<ic;++i) {
        V w[4];
        for(int j=0;j<vectors;++j) w[j]=get(weights+4*(i*vectors+j));
        for(int m=0;m<4;++m) {
            V value=(V)wasm_v128_load32_splat(&X[point][t+m][i]);
            for(int j=0;j<vectors;++j) acc[m][j]+=w[j]*value;
        }
    }
    for(int m=0;m<4;++m) for(int j=0;j<vectors;++j)
        put(&Y[point][t+m][o+j*4],acc[m][j]);
}
static void multiply(const Layer *layer,int count,int ic,int oc) {
    for(int q=0;q<36;++q) {
        const float *u=layer->kernel+q*ic*oc;
        if(oc==4) {
            for(int t=0;t<count;t+=4) dot4(u,ic,q,t,0,1);
        } else {
            for(int o=0;o<oc;o+=16)
                for(int t=0;t<count;t+=4) dot4(u+o*ic,ic,q,t,o,4);
        }
    }
}

static void reconstruct(const Layer *layer,int t,int x0,int y0,int w,int h,int oc,
                        int pool,float *dst) {
    for(int c=0;c<oc;c+=4) {
        V tmp[6][4],out[4][4];
        for(int y=0;y<6;++y) {
            V d[6];
            for(int x=0;x<6;++x) d[x]=get(&Y[y*6+x][t][c]);
            at(d,tmp[y]);
        }
        for(int x=0;x<4;++x) {
            V d[6],s[4];
            for(int y=0;y<6;++y) d[y]=tmp[y][x];
            at(d,s);
            for(int y=0;y<4;++y) out[y][x]=s[y];
        }
        V bias=get(layer->bias+c);
        if(pool) {
            // All four pooling inputs have dimensions divisible by four.
            for(int y=0;y<4;y+=2) for(int x=0;x<4;x+=2) {
                V a0=larger(out[y][x],out[y][x+1]);
                V a1=larger(out[y+1][x],out[y+1][x+1]);
                int pixel=((y0+y)/2)*(w/2)+(x0+x)/2;
                put(dst+pixel*oc+c,half_relu(larger(a0,a1)+bias));
            }
        } else {
            // All widths divide by four. The 60x38 bottleneck ends with
            // a partial two-row tile. The output head stays in f32.
            for(int y=0;y<4 && y0+y<h;++y) for(int x=0;x<4;++x) {
                int pixel=(y0+y)*w+x0+x;
                V z=out[y][x]+bias;
                put(dst+pixel*oc+c,oc==4?larger(repeat(0),z):half_relu(z));
            }
        }
    }
}

static void conv(int id,int level,const float *src,const float *skip,int low_channels,
                 float *dst,int pool) {
    const Layer *l=&layers[id];
    int w=W>>level,h=NH>>level,cols=w/4,tiles=cols*((h+3)/4);
    int ic=round4(l->inputs),oc=round4(l->outputs);
    for(int first=0;first<tiles;first+=TILES) {
        int count=(tiles-first<TILES)?tiles-first:TILES;
        for(int t=0;t<count;++t) {
            int x=4*((first+t)%cols),y=4*((first+t)/cols);
            if(skip) {
                transform(t,x,y,src,w,h,low_channels,1,0);
                transform(t,x,y,skip,w,h,ic-low_channels,0,low_channels);
            } else {
                transform(t,x,y,src,w,h,ic,0,0);
            }
        }
        multiply(l,count,ic,oc);
        for(int t=0;t<count;++t)
            reconstruct(l,t,4*((first+t)%cols),4*((first+t)/cols),w,h,oc,pool,dst);
    }
}

API(run) float run(void) {
    float scale=exposure(),pu_max=forward(65504.f);
    build_input(scale,1.f/pu_max);
    conv( 0,0,features,0,0,a,0);
    conv( 1,0,a,0,0,p1,1);
    conv( 2,1,p1,0,0,p2,1);
    conv( 3,2,p2,0,0,p3,1);
    conv( 4,3,p3,0,0,p4,1);
    conv( 5,4,p4,0,0,a,0);
    conv( 6,4,a,0,0,b,0);
    conv( 7,3,b,p3,32,a,0);
    conv( 8,3,a,0,0,b,0);
    conv( 9,2,b,p2,64,a,0);
    conv(10,2,a,0,0,b,0);
    conv(11,1,b,p1,64,a,0);
    conv(12,1,a,0,0,b,0);
    conv(13,0,b,features,32,a,0);
    conv(14,0,a,0,0,b,0);
    conv(15,0,b,0,0,a,0);
    float inv=scale!=0?1.f/scale:0.f;
    for(int i=0;i<N;++i) for(int c=0;c<3;++c)
        rgb[i*3+c]=inverse(clean(a[i*4+c],0,__FLT_MAX__)*pu_max)*inv;
    return scale;
}
