// Use Blender's shared polygon evaluator verbatim, including fractional
// side counts, rounded seams and the normalization of the last segment.
#define NB_RADIAL_TILING 1
#define ADAPT_TO_SVM
#define ccl_device inline
#define atan2f atan2
#define atanf atan
#define ceilf ceil
#define cosf cos
#define fabsf abs
#define floorf floor
#define fmaxf fmax
#define fminf fmin
#define fractf fract
#define sinf sin
#define sqrtf sqrt
#define tanf tan
#define sqr(x) ((x)*(x))
#define make_float2 float2
#define make_float4 float4
#ifndef M_2PI_F
#define M_2PI_F TAU_F
#endif
// NB_RADIAL_SHARED
#undef make_float4
#undef make_float2
#undef sqr
#undef tanf
#undef sqrtf
#undef sinf
#undef fractf
#undef fminf
#undef fmaxf
#undef floorf
#undef fabsf
#undef cosf
#undef ceilf
#undef atanf
#undef atan2f
#undef ccl_device
#undef ADAPT_TO_SVM
