/*
 * Onboard per-key physical switch type persistence ("SWT1") + 0-WS SRAM
 * 257-entry Micron Distance LUTs (All 6 Switch Curves) for MADLIONS
 * MAD60 HE V2 Ultra (AT32F405RCT7) — LeiifaMLv2.
 *
 * Flash layout inside wear-leveling virtual store (WL_VIRTUAL_SIZE = 8192):
 *   ACT2 : WL_VIRTUAL_SIZE - 1536 .. WL_VIRTUAL_SIZE - 549 (6656 .. 7643, 988 B)
 *   RGB2 : WL_VIRTUAL_SIZE -  512 .. WL_VIRTUAL_SIZE - 261 (7680 .. 7931, 252 B)
 *   IND1 : WL_VIRTUAL_SIZE -  256 .. WL_VIRTUAL_SIZE - 221 (7936 .. 7971,  36 B)
 *   SWT1 : WL_VIRTUAL_SIZE -  192 .. WL_VIRTUAL_SIZE - 121 (8000 .. 8071,  72 B)
 *   PRF1 : WL_VIRTUAL_SIZE -  112 .. WL_VIRTUAL_SIZE -  85 (8080 .. 8107,  28 B)
 */
#include "switch_types.h"

#include "actuation_hd.h"
#include "crc32.h"
#include "distance.h"
#include "eeconfig.h"
#include "wear_leveling.h"

#define SWITCH_TYPES_PERSIST_MAGIC   0x53575431UL /* "SWT1" */
#define SWITCH_TYPES_PERSIST_VERSION 1U
#define SWITCH_TYPES_WL_ADDR         (WL_VIRTUAL_SIZE - 192U)

typedef struct __attribute__((packed, aligned(4))) {
  uint32_t magic;
  uint32_t crc32;
  uint8_t version;
  uint8_t switch_types[NUM_KEYS];
  uint8_t pad[2];
} switch_types_persist_t;

#define SWITCH_TYPES_CRC_LEN (1U + (uint32_t)NUM_KEYS)

_Static_assert(NUM_KEYS == 61U, "MAD60 HE V2 switch_types expects 61 keys");
_Static_assert(sizeof(switch_types_persist_t) == 72U,
               "switch_types_persist_t must be 4-byte aligned 72 bytes");
_Static_assert(offsetof(switch_types_persist_t, crc32) == 4U,
               "switch_types_persist_t crc32 must be at offset 4");
_Static_assert(offsetof(switch_types_persist_t, version) == 8U,
               "switch_types_persist_t version must be at offset 8");
_Static_assert(offsetof(switch_types_persist_t, switch_types) == 9U,
               "switch_types_persist_t switch_types must be at offset 9");
_Static_assert(sizeof(eeconfig_t) <= SWITCH_TYPES_WL_ADDR,
               "SWT1 persistent block overlaps eeconfig_t");
_Static_assert((WL_VIRTUAL_SIZE - 256U) + 36U <= SWITCH_TYPES_WL_ADDR,
               "SWT1 persistent block overlaps IND1");
_Static_assert(SWITCH_TYPES_WL_ADDR + sizeof(switch_types_persist_t) <=
                   WL_VIRTUAL_SIZE,
               "SWT1 persistent block exceeds WL_VIRTUAL_SIZE");

//--------------------------------------------------------------------+
// 0-WS SRAM Interpolated Micron Distance LUTs (3,084 B total in .data)
//--------------------------------------------------------------------+

HMK_RAMDATA uint16_t curve_max_um[DISTANCE_NUM_CURVES] = {
    3400U, 3500U, 4000U, 3500U, 3400U, 3500U,
};

HMK_RAMDATA uint16_t curve_u8_scale_q16[DISTANCE_NUM_CURVES] = {
    4915U, 4775U, 4178U, 4775U, 4915U, 4775U,
};

HMK_RAMDATA uint16_t curve_u8_to_um_q12[DISTANCE_NUM_CURVES] = {
    54613U, 56220U, 64251U, 56220U, 54613U, 56220U,
};

HMK_RAMDATA uint16_t curve_um_to_4095_q15[DISTANCE_NUM_CURVES] = {
    39466U, 38339U, 33546U, 38339U, 39466U, 38339U,
};

HMK_RAMDATA uint16_t
    distance_luts_um_table[DISTANCE_NUM_CURVES][DISTANCE_LUT_ENTRIES] = {
        // [0] Type 3/9: Magnetic Jade / Raptor HE V2 / Kailh (3.40 mm) — max err 1.09 um
        {
               0U,   41U,   82U,  122U,  161U,  200U,  238U,  275U,  311U,  347U,  383U,  418U,
             452U,  486U,  519U,  552U,  584U,  616U,  647U,  678U,  708U,  738U,  767U,  796U,
             825U,  853U,  881U,  908U,  935U,  961U,  988U, 1013U, 1039U, 1064U, 1089U, 1114U,
            1138U, 1162U, 1185U, 1208U, 1231U, 1254U, 1276U, 1299U, 1320U, 1342U, 1363U, 1384U,
            1405U, 1426U, 1446U, 1466U, 1486U, 1506U, 1525U, 1544U, 1563U, 1582U, 1600U, 1619U,
            1637U, 1655U, 1672U, 1690U, 1707U, 1725U, 1742U, 1758U, 1775U, 1791U, 1808U, 1824U,
            1840U, 1856U, 1871U, 1887U, 1902U, 1917U, 1932U, 1947U, 1962U, 1977U, 1991U, 2005U,
            2020U, 2034U, 2048U, 2062U, 2075U, 2089U, 2102U, 2116U, 2129U, 2142U, 2155U, 2168U,
            2180U, 2193U, 2206U, 2218U, 2230U, 2243U, 2255U, 2267U, 2279U, 2290U, 2302U, 2314U,
            2325U, 2337U, 2348U, 2359U, 2371U, 2382U, 2393U, 2404U, 2414U, 2425U, 2436U, 2446U,
            2457U, 2467U, 2478U, 2488U, 2498U, 2508U, 2518U, 2528U, 2538U, 2548U, 2558U, 2567U,
            2577U, 2587U, 2596U, 2605U, 2615U, 2624U, 2633U, 2643U, 2652U, 2661U, 2670U, 2679U,
            2687U, 2696U, 2705U, 2714U, 2722U, 2731U, 2739U, 2748U, 2756U, 2765U, 2773U, 2781U,
            2790U, 2798U, 2806U, 2814U, 2822U, 2830U, 2838U, 2846U, 2853U, 2861U, 2869U, 2877U,
            2884U, 2892U, 2899U, 2907U, 2914U, 2922U, 2929U, 2937U, 2944U, 2951U, 2958U, 2966U,
            2973U, 2980U, 2987U, 2994U, 3001U, 3008U, 3015U, 3022U, 3028U, 3035U, 3042U, 3049U,
            3055U, 3062U, 3069U, 3075U, 3082U, 3088U, 3095U, 3101U, 3108U, 3114U, 3121U, 3127U,
            3133U, 3140U, 3146U, 3152U, 3158U, 3164U, 3171U, 3177U, 3183U, 3189U, 3195U, 3201U,
            3207U, 3213U, 3219U, 3224U, 3230U, 3236U, 3242U, 3248U, 3253U, 3259U, 3265U, 3271U,
            3276U, 3282U, 3287U, 3293U, 3299U, 3304U, 3310U, 3315U, 3321U, 3326U, 3331U, 3337U,
            3342U, 3347U, 3353U, 3358U, 3363U, 3369U, 3374U, 3379U, 3384U, 3390U, 3395U, 3400U,
            3400U, 3400U, 3400U, 3400U, 3400U,
        },
        // [1] Type 4: Magneto / Wanci Factory Default (3.50 mm) — max err 1.11 um
        {
               0U,   59U,  117U,  173U,  227U,  280U,  332U,  382U,  430U,  478U,  524U,  569U,
             613U,  655U,  697U,  738U,  778U,  816U,  854U,  891U,  928U,  963U,  998U, 1031U,
            1065U, 1097U, 1129U, 1160U, 1190U, 1220U, 1250U, 1278U, 1307U, 1334U, 1361U, 1388U,
            1414U, 1440U, 1465U, 1489U, 1514U, 1538U, 1561U, 1584U, 1607U, 1629U, 1651U, 1673U,
            1694U, 1715U, 1735U, 1755U, 1775U, 1795U, 1814U, 1833U, 1852U, 1870U, 1889U, 1906U,
            1924U, 1942U, 1959U, 1976U, 1992U, 2009U, 2025U, 2041U, 2057U, 2073U, 2088U, 2103U,
            2118U, 2133U, 2148U, 2162U, 2177U, 2191U, 2205U, 2218U, 2232U, 2246U, 2259U, 2272U,
            2285U, 2298U, 2311U, 2323U, 2336U, 2348U, 2360U, 2372U, 2384U, 2396U, 2408U, 2419U,
            2430U, 2442U, 2453U, 2464U, 2475U, 2486U, 2497U, 2507U, 2518U, 2528U, 2539U, 2549U,
            2559U, 2569U, 2579U, 2589U, 2599U, 2609U, 2618U, 2628U, 2637U, 2647U, 2656U, 2665U,
            2674U, 2683U, 2692U, 2701U, 2710U, 2719U, 2728U, 2736U, 2745U, 2753U, 2762U, 2770U,
            2778U, 2787U, 2795U, 2803U, 2811U, 2819U, 2827U, 2835U, 2843U, 2851U, 2858U, 2866U,
            2874U, 2881U, 2889U, 2896U, 2903U, 2911U, 2918U, 2925U, 2933U, 2940U, 2947U, 2954U,
            2961U, 2968U, 2975U, 2982U, 2989U, 2995U, 3002U, 3009U, 3016U, 3022U, 3029U, 3035U,
            3042U, 3048U, 3055U, 3061U, 3068U, 3074U, 3080U, 3087U, 3093U, 3099U, 3105U, 3111U,
            3117U, 3123U, 3129U, 3135U, 3141U, 3147U, 3153U, 3159U, 3165U, 3171U, 3177U, 3182U,
            3188U, 3194U, 3200U, 3205U, 3211U, 3216U, 3222U, 3228U, 3233U, 3239U, 3244U, 3249U,
            3255U, 3260U, 3266U, 3271U, 3276U, 3282U, 3287U, 3292U, 3297U, 3303U, 3308U, 3313U,
            3318U, 3323U, 3328U, 3333U, 3338U, 3343U, 3348U, 3353U, 3358U, 3363U, 3368U, 3373U,
            3378U, 3383U, 3388U, 3393U, 3397U, 3402U, 3407U, 3412U, 3416U, 3421U, 3426U, 3431U,
            3435U, 3440U, 3445U, 3449U, 3454U, 3458U, 3463U, 3468U, 3472U, 3477U, 3481U, 3486U,
            3490U, 3495U, 3499U, 3500U, 3500U,
        },
        // [2] Type 5: Hejin Magnetic Amber (4.00 mm) — max err 1.23 um
        {
               0U,   70U,  137U,  203U,  266U,  328U,  387U,  445U,  501U,  556U,  609U,  661U,
             711U,  760U,  808U,  854U,  899U,  943U,  986U, 1028U, 1069U, 1109U, 1148U, 1187U,
            1224U, 1260U, 1296U, 1331U, 1365U, 1399U, 1432U, 1464U, 1495U, 1526U, 1556U, 1586U,
            1615U, 1644U, 1672U, 1699U, 1726U, 1753U, 1779U, 1804U, 1829U, 1854U, 1878U, 1902U,
            1926U, 1949U, 1972U, 1994U, 2016U, 2038U, 2059U, 2080U, 2101U, 2122U, 2142U, 2162U,
            2181U, 2201U, 2220U, 2238U, 2257U, 2275U, 2293U, 2311U, 2328U, 2346U, 2363U, 2380U,
            2396U, 2413U, 2429U, 2445U, 2461U, 2477U, 2492U, 2508U, 2523U, 2538U, 2553U, 2567U,
            2582U, 2596U, 2610U, 2624U, 2638U, 2652U, 2666U, 2679U, 2692U, 2706U, 2719U, 2732U,
            2744U, 2757U, 2770U, 2782U, 2794U, 2807U, 2819U, 2831U, 2842U, 2854U, 2866U, 2877U,
            2889U, 2900U, 2912U, 2923U, 2934U, 2945U, 2956U, 2966U, 2977U, 2988U, 2998U, 3009U,
            3019U, 3030U, 3040U, 3050U, 3060U, 3070U, 3080U, 3090U, 3100U, 3109U, 3119U, 3129U,
            3138U, 3148U, 3157U, 3166U, 3175U, 3185U, 3194U, 3203U, 3212U, 3221U, 3230U, 3239U,
            3247U, 3256U, 3265U, 3273U, 3282U, 3291U, 3299U, 3307U, 3316U, 3324U, 3332U, 3341U,
            3349U, 3357U, 3365U, 3373U, 3381U, 3389U, 3397U, 3405U, 3413U, 3420U, 3428U, 3436U,
            3444U, 3451U, 3459U, 3466U, 3474U, 3481U, 3489U, 3496U, 3504U, 3511U, 3518U, 3526U,
            3533U, 3540U, 3547U, 3554U, 3561U, 3569U, 3576U, 3583U, 3590U, 3597U, 3603U, 3610U,
            3617U, 3624U, 3631U, 3638U, 3644U, 3651U, 3658U, 3664U, 3671U, 3678U, 3684U, 3691U,
            3697U, 3704U, 3710U, 3717U, 3723U, 3730U, 3736U, 3743U, 3749U, 3755U, 3762U, 3768U,
            3774U, 3780U, 3787U, 3793U, 3799U, 3805U, 3811U, 3817U, 3823U, 3829U, 3836U, 3842U,
            3848U, 3854U, 3860U, 3866U, 3871U, 3877U, 3883U, 3889U, 3895U, 3901U, 3907U, 3913U,
            3918U, 3924U, 3930U, 3936U, 3941U, 3947U, 3953U, 3958U, 3964U, 3970U, 3975U, 3981U,
            3987U, 3992U, 3998U, 4000U, 4000U,
        },
        // [3] Type 6: Hejin Magnetic Amber Pro (3.50 mm) — max err 1.10 um
        {
               0U,   49U,   98U,  145U,  191U,  236U,  280U,  323U,  365U,  407U,  447U,  487U,
             525U,  563U,  600U,  637U,  673U,  708U,  742U,  776U,  809U,  842U,  873U,  905U,
             936U,  966U,  996U, 1025U, 1053U, 1082U, 1109U, 1137U, 1163U, 1190U, 1216U, 1241U,
            1267U, 1291U, 1316U, 1340U, 1363U, 1387U, 1410U, 1432U, 1455U, 1477U, 1498U, 1520U,
            1541U, 1562U, 1582U, 1602U, 1622U, 1642U, 1661U, 1680U, 1699U, 1718U, 1736U, 1755U,
            1773U, 1790U, 1808U, 1825U, 1842U, 1859U, 1876U, 1893U, 1909U, 1925U, 1941U, 1957U,
            1972U, 1988U, 2003U, 2018U, 2033U, 2048U, 2062U, 2077U, 2091U, 2105U, 2119U, 2133U,
            2147U, 2160U, 2174U, 2187U, 2200U, 2213U, 2226U, 2239U, 2252U, 2264U, 2277U, 2289U,
            2301U, 2314U, 2326U, 2337U, 2349U, 2361U, 2373U, 2384U, 2395U, 2407U, 2418U, 2429U,
            2440U, 2451U, 2462U, 2472U, 2483U, 2494U, 2504U, 2514U, 2525U, 2535U, 2545U, 2555U,
            2565U, 2575U, 2585U, 2595U, 2604U, 2614U, 2623U, 2633U, 2642U, 2652U, 2661U, 2670U,
            2679U, 2688U, 2697U, 2706U, 2715U, 2724U, 2733U, 2742U, 2750U, 2759U, 2767U, 2776U,
            2784U, 2793U, 2801U, 2809U, 2818U, 2826U, 2834U, 2842U, 2850U, 2858U, 2866U, 2874U,
            2882U, 2889U, 2897U, 2905U, 2912U, 2920U, 2928U, 2935U, 2943U, 2950U, 2957U, 2965U,
            2972U, 2979U, 2987U, 2994U, 3001U, 3008U, 3015U, 3022U, 3029U, 3036U, 3043U, 3050U,
            3057U, 3064U, 3070U, 3077U, 3084U, 3091U, 3097U, 3104U, 3111U, 3117U, 3124U, 3130U,
            3137U, 3143U, 3149U, 3156U, 3162U, 3169U, 3175U, 3181U, 3187U, 3194U, 3200U, 3206U,
            3212U, 3218U, 3224U, 3230U, 3236U, 3242U, 3248U, 3254U, 3260U, 3266U, 3272U, 3278U,
            3284U, 3289U, 3295U, 3301U, 3307U, 3312U, 3318U, 3324U, 3329U, 3335U, 3341U, 3346U,
            3352U, 3357U, 3363U, 3368U, 3374U, 3379U, 3385U, 3390U, 3396U, 3401U, 3406U, 3412U,
            3417U, 3422U, 3428U, 3433U, 3438U, 3443U, 3449U, 3454U, 3459U, 3464U, 3469U, 3475U,
            3480U, 3485U, 3490U, 3495U, 3500U,
        },
        // [4] Type 7: TTC King of Magnetic Esports (3.40 mm) — max err 1.02 um
        {
               0U,   47U,   92U,  137U,  180U,  223U,  264U,  305U,  345U,  384U,  422U,  459U,
             496U,  532U,  567U,  601U,  635U,  668U,  701U,  733U,  764U,  795U,  825U,  855U,
             884U,  912U,  940U,  968U,  995U, 1022U, 1048U, 1074U, 1099U, 1124U, 1149U, 1173U,
            1197U, 1221U, 1244U, 1267U, 1289U, 1311U, 1333U, 1355U, 1376U, 1397U, 1417U, 1438U,
            1458U, 1478U, 1497U, 1516U, 1535U, 1554U, 1573U, 1591U, 1609U, 1627U, 1645U, 1662U,
            1679U, 1696U, 1713U, 1730U, 1746U, 1762U, 1779U, 1794U, 1810U, 1826U, 1841U, 1856U,
            1871U, 1886U, 1901U, 1915U, 1930U, 1944U, 1958U, 1972U, 1986U, 2000U, 2013U, 2027U,
            2040U, 2053U, 2066U, 2079U, 2092U, 2105U, 2117U, 2130U, 2142U, 2154U, 2166U, 2178U,
            2190U, 2202U, 2214U, 2226U, 2237U, 2248U, 2260U, 2271U, 2282U, 2293U, 2304U, 2315U,
            2326U, 2337U, 2347U, 2358U, 2368U, 2379U, 2389U, 2399U, 2410U, 2420U, 2430U, 2440U,
            2450U, 2459U, 2469U, 2479U, 2488U, 2498U, 2507U, 2517U, 2526U, 2536U, 2545U, 2554U,
            2563U, 2572U, 2581U, 2590U, 2599U, 2608U, 2617U, 2625U, 2634U, 2643U, 2651U, 2660U,
            2668U, 2677U, 2685U, 2693U, 2702U, 2710U, 2718U, 2726U, 2734U, 2742U, 2750U, 2758U,
            2766U, 2774U, 2782U, 2790U, 2798U, 2805U, 2813U, 2821U, 2828U, 2836U, 2843U, 2851U,
            2858U, 2866U, 2873U, 2880U, 2888U, 2895U, 2902U, 2909U, 2917U, 2924U, 2931U, 2938U,
            2945U, 2952U, 2959U, 2966U, 2973U, 2980U, 2987U, 2994U, 3000U, 3007U, 3014U, 3021U,
            3027U, 3034U, 3041U, 3047U, 3054U, 3060U, 3067U, 3073U, 3080U, 3086U, 3093U, 3099U,
            3106U, 3112U, 3118U, 3125U, 3131U, 3137U, 3143U, 3150U, 3156U, 3162U, 3168U, 3174U,
            3180U, 3187U, 3193U, 3199U, 3205U, 3211U, 3217U, 3223U, 3229U, 3235U, 3240U, 3246U,
            3252U, 3258U, 3264U, 3270U, 3276U, 3281U, 3287U, 3293U, 3299U, 3304U, 3310U, 3316U,
            3321U, 3327U, 3333U, 3338U, 3344U, 3349U, 3355U, 3361U, 3366U, 3372U, 3377U, 3383U,
            3388U, 3393U, 3399U, 3400U, 3400U,
        },
        // [5] Type 8: Huano Omega Magnetic (3.50 mm, smooth normalized) — max err 1.10 um
        {
               0U,   49U,   97U,  143U,  189U,  233U,  277U,  320U,  362U,  402U,  442U,  482U,
             520U,  558U,  595U,  631U,  666U,  701U,  735U,  769U,  802U,  834U,  866U,  897U,
             927U,  957U,  987U, 1016U, 1044U, 1073U, 1100U, 1127U, 1154U, 1180U, 1206U, 1232U,
            1257U, 1281U, 1306U, 1330U, 1353U, 1376U, 1399U, 1422U, 1444U, 1466U, 1488U, 1509U,
            1530U, 1551U, 1571U, 1591U, 1611U, 1631U, 1650U, 1669U, 1688U, 1707U, 1725U, 1743U,
            1761U, 1779U, 1797U, 1814U, 1831U, 1848U, 1865U, 1881U, 1898U, 1914U, 1930U, 1945U,
            1961U, 1976U, 1992U, 2007U, 2022U, 2037U, 2051U, 2066U, 2080U, 2094U, 2108U, 2122U,
            2136U, 2149U, 2163U, 2176U, 2189U, 2203U, 2216U, 2228U, 2241U, 2254U, 2266U, 2279U,
            2291U, 2303U, 2315U, 2327U, 2339U, 2350U, 2362U, 2374U, 2385U, 2396U, 2408U, 2419U,
            2430U, 2441U, 2452U, 2462U, 2473U, 2484U, 2494U, 2505U, 2515U, 2525U, 2535U, 2546U,
            2556U, 2566U, 2575U, 2585U, 2595U, 2605U, 2614U, 2624U, 2633U, 2643U, 2652U, 2661U,
            2671U, 2680U, 2689U, 2698U, 2707U, 2716U, 2724U, 2733U, 2742U, 2751U, 2759U, 2768U,
            2776U, 2785U, 2793U, 2801U, 2810U, 2818U, 2826U, 2834U, 2842U, 2850U, 2858U, 2866U,
            2874U, 2882U, 2890U, 2898U, 2905U, 2913U, 2921U, 2928U, 2936U, 2943U, 2951U, 2958U,
            2966U, 2973U, 2980U, 2987U, 2995U, 3002U, 3009U, 3016U, 3023U, 3030U, 3037U, 3044U,
            3051U, 3058U, 3065U, 3072U, 3079U, 3085U, 3092U, 3099U, 3105U, 3112U, 3119U, 3125U,
            3132U, 3138U, 3145U, 3151U, 3158U, 3164U, 3170U, 3177U, 3183U, 3189U, 3196U, 3202U,
            3208U, 3214U, 3220U, 3227U, 3233U, 3239U, 3245U, 3251U, 3257U, 3263U, 3269U, 3275U,
            3281U, 3287U, 3292U, 3298U, 3304U, 3310U, 3316U, 3321U, 3327U, 3333U, 3338U, 3344U,
            3350U, 3355U, 3361U, 3367U, 3372U, 3378U, 3383U, 3389U, 3394U, 3400U, 3405U, 3411U,
            3416U, 3421U, 3427U, 3432U, 3437U, 3443U, 3448U, 3453U, 3459U, 3464U, 3469U, 3474U,
            3479U, 3485U, 3490U, 3495U, 3500U,
        },
};

static uint8_t switch_types_ram[NUM_KEYS];
uint8_t switch_key_curve_idx[NUM_KEYS];
static uint64_t raptor_curve_mask = 0ULL;
uint32_t switch_raptor_mask_lo = 0U;
uint32_t switch_raptor_mask_hi = 0U;

static inline uint8_t switch_type_to_curve_idx(uint8_t id) {
  switch (id) {
  case 3U:
  case 9U:
    return 0U; /* Magnetic Jade / Raptor / Kailh 3.40 mm */
  case 4U:
    return 1U; /* Magneto / Wanci 3.50 mm */
  case 5U:
    return 2U; /* Hejin Amber 4.00 mm */
  case 6U:
    return 3U; /* Hejin Amber Pro 3.50 mm */
  case 7U:
    return 4U; /* TTC King 3.40 mm */
  case 8U:
    return 5U; /* Huano Omega 3.50 mm */
  default:
    return 1U;
  }
}

static void switch_types_rebuild_curve_mask(void) {
  uint64_t mask = 0ULL;
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    const uint8_t st = switch_types_ram[i];
    switch_key_curve_idx[i] = switch_type_to_curve_idx(st);
    if (st == 3U || st == 9U) {
      mask |= (1ULL << i);
    }
  }
  raptor_curve_mask = mask;
  switch_raptor_mask_lo = (uint32_t)(mask & 0xFFFFFFFFULL);
  switch_raptor_mask_hi = (uint32_t)(mask >> 32U);
}

static inline uint8_t switch_type_sanitize(uint8_t id) {
  return (id >= SWITCH_TYPE_MIN && id <= SWITCH_TYPE_MAX)
             ? id
             : (uint8_t)SWITCH_TYPE_DEFAULT;
}

static void switch_types_set_defaults_ram(void) {
  memset(switch_types_ram, (int)SWITCH_TYPE_DEFAULT, sizeof(switch_types_ram));
}

static bool switch_types_load_from_flash(void) {
  switch_types_persist_t rec;
  if (!wear_leveling_read(SWITCH_TYPES_WL_ADDR, &rec, sizeof(rec)))
    return false;
  if (rec.magic != SWITCH_TYPES_PERSIST_MAGIC ||
      rec.version != SWITCH_TYPES_PERSIST_VERSION)
    return false;
  const uint32_t calc = crc32_compute(&rec.version, SWITCH_TYPES_CRC_LEN, 0U);
  if (calc != rec.crc32)
    return false;
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    switch_types_ram[i] = switch_type_sanitize(rec.switch_types[i]);
  }
  return true;
}

static bool switch_types_save_record(bool immediate) {
  switch_types_persist_t rec;
  memset(&rec, 0, sizeof(rec));
  rec.magic = SWITCH_TYPES_PERSIST_MAGIC;
  rec.version = SWITCH_TYPES_PERSIST_VERSION;
  memcpy(rec.switch_types, switch_types_ram, sizeof(rec.switch_types));
  rec.crc32 = crc32_compute(&rec.version, SWITCH_TYPES_CRC_LEN, 0U);
  if (immediate) {
    return wear_leveling_write(SWITCH_TYPES_WL_ADDR, &rec, sizeof(rec));
  }
  return wear_leveling_write_deferred(SWITCH_TYPES_WL_ADDR, &rec, sizeof(rec));
}

void switch_types_init(void) {
  switch_types_set_defaults_ram();
  if (!switch_types_load_from_flash()) {
    /* Fresh upgrade from <= v2.09: keep default [4; 61] in RAM with zero flash write */
    switch_types_set_defaults_ram();
  }
  switch_types_rebuild_curve_mask();
}

bool switch_types_reset(void) {
  switch_types_set_defaults_ram();
  switch_types_rebuild_curve_mask();
  return switch_types_save_record(true);
}

void switch_types_get(uint8_t out[NUM_KEYS]) {
  if (out == NULL)
    return;
  memcpy(out, switch_types_ram, sizeof(switch_types_ram));
}

bool switch_types_set(const uint8_t in[NUM_KEYS]) {
  if (in == NULL)
    return false;
  uint8_t next[NUM_KEYS];
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    next[i] = switch_type_sanitize(in[i]);
  }
  memcpy(switch_types_ram, next, sizeof(switch_types_ram));
  switch_types_rebuild_curve_mask();
  actuation_hd_on_switch_types_changed();
  return switch_types_save_record(false);
}

uint64_t switch_types_raptor_mask(void) { return raptor_curve_mask; }
