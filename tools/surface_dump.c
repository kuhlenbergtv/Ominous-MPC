// Ominous Phase 0 spike 3 — SURFACE DUMP harness. THROWAWAY measurement code.
// Dumps the full host-visible parameter surface of any family VST2 engine:
// for every parameter, sweeps the normalised value 0..1 (2049 steps) and
// records every display string the engine returns. From that we measure the
// properties the Hydrasonic blank-face investigation proved matter:
//   - parameter count
//   - max display-string length (at ANY value)
//   - max distinct display strings per parameter (stepped-range / cardinality
//     proxy: a stepped parameter shows one distinct string per step)
//   - text-bearing displays (names) vs framework numeric displays
//   - labels (units live here in the proven shape)
// Usage: surface_dump plugin.so out.csv
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <dlfcn.h>
#include <ctype.h>

typedef intptr_t (*dispatcher_t)(void* fx, int opcode, int index, intptr_t value, void* ptr, float opt);
typedef void (*setparam_t)(void* fx, int index, float value);
typedef float (*getparam_t)(void* fx, int index);

typedef struct {
    int32_t magic; dispatcher_t dispatcher; void* process;
    setparam_t setParameter; getparam_t getParameter;
    int32_t numPrograms, numParams, numInputs, numOutputs;
    int32_t flags; intptr_t resvd1, resvd2;
    int32_t initialDelay, realQualities, offQualities; float ioRatio;
    void* object; void* user; int32_t uniqueID, version;
    void* processReplacing; void* processDoubleReplacing; char future[56];
} AEffectMin;

static intptr_t hostCb(void* fx, int opcode, int index, intptr_t value, void* ptr, float opt) {
    if (opcode == 1) return 2400;
    return 0;
}
typedef void* (*main_t)(void* host);

#define STEPS 2049
static char disps[STEPS][40];
static int cmpstr(const void *a, const void *b) { return strcmp((const char *)a, (const char *)b); }

static int is_text_bearing(const char *s) {
    /* numeric framework displays: digits, sign, dot, exponent only */
    for (const char *p = s; *p; p++)
        if (!(isdigit((unsigned char)*p) || *p == '.' || *p == '-' || *p == '+' || *p == 'e' || *p == 'E'))
            return 1;
    return 0;
}

int main(int argc, char** argv) {
    if (argc < 3) { printf("usage: %s plugin.so out.csv\n", argv[0]); return 2; }
    void* h = dlopen(argv[1], RTLD_NOW);
    if (!h) { printf("dlopen fail: %s\n", dlerror()); return 1; }
    main_t entry = (main_t)dlsym(h, "VSTPluginMain");
    if (!entry) entry = (main_t)dlsym(h, "main");
    if (!entry) { printf("no entry\n"); return 1; }
    AEffectMin* fx = (AEffectMin*)entry((void*)hostCb);
    if (!fx) { printf("no fx\n"); return 1; }
    fx->dispatcher(fx, 0, 0, 0, 0, 0);
    printf("SURFACE uid=0x%x version=%d numParams=%d numPrograms=%d\n",
           fx->uniqueID, fx->version, fx->numParams, fx->numPrograms);
    FILE* csv = fopen(argv[2], "w");
    fprintf(csv, "idx,name,label,maxlen,distinct,textbearing,display_at_default\n");
    int g_maxlen = 0, g_maxdistinct = 0, g_textparams = 0;
    char g_longest[64] = "", g_mostdistinct_name[64] = "";
    for (int i = 0; i < fx->numParams; i++) {
        char name[64] = {0}, lab[64] = {0}, dflt[64] = {0}, d[64];
        fx->dispatcher(fx, 8, i, 0, name, 0);
        fx->dispatcher(fx, 6, i, 0, lab, 0);
        fx->dispatcher(fx, 7, i, 0, dflt, 0);
        int maxlen = 0, textb = 0;
        for (int s = 0; s < STEPS; s++) {
            fx->setParameter(fx, i, (float)s / (STEPS - 1));
            memset(d, 0, sizeof d);
            fx->dispatcher(fx, 7, i, 0, d, 0);
            strncpy(disps[s], d, 39); disps[s][39] = 0;
            int L = (int)strlen(d);
            if (L > maxlen) maxlen = L;
            if (is_text_bearing(d)) textb = 1;
        }
        qsort(disps, STEPS, 40, cmpstr);
        int distinct = 0;
        for (int s = 0; s < STEPS; s++)
            if (s == 0 || strcmp(disps[s], disps[s - 1]) != 0) distinct++;
        if (maxlen > g_maxlen) { g_maxlen = maxlen; strncpy(g_longest, name, 63); }
        if (distinct > g_maxdistinct) { g_maxdistinct = distinct; strncpy(g_mostdistinct_name, name, 63); }
        if (textb) g_textparams++;
        fprintf(csv, "%d,\"%s\",\"%s\",%d,%d,%d,\"%s\"\n", i, name, lab, maxlen, distinct, textb, dflt);
        /* restore a neutral value */
        fx->setParameter(fx, i, 0.0f);
    }
    fclose(csv);
    printf("RESULT numParams=%d maxDisplayLen=%d (param '%s') maxDistinctDisplays=%d (param '%s') textBearingParams=%d\n",
           fx->numParams, g_maxlen, g_longest, g_maxdistinct, g_mostdistinct_name, g_textparams);
    fx->dispatcher(fx, 1, 0, 0, 0, 0);
    return 0;
}
