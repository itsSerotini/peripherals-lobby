// hidspy: proxy hid.dll that forwards to the real one and logs feature
// reports to hidlog.txt next to this DLL. Used only to learn a vendor
// protocol (drop it next to a *copy* of the vendor app).
#include <windows.h>
#include <stdio.h>
#include <share.h>

typedef BOOLEAN (WINAPI *PSetFeature)(HANDLE, PVOID, ULONG);
typedef BOOLEAN (WINAPI *PGetAttributes)(HANDLE, PVOID);
typedef BOOLEAN (WINAPI *PGetPreparsed)(HANDLE, PVOID *);
typedef LONG (WINAPI *PGetCaps)(PVOID, PVOID);
typedef BOOLEAN (WINAPI *PFreePreparsed)(PVOID);
typedef void (WINAPI *PGetHidGuid)(GUID *);

static HMODULE real;
static PSetFeature pSetFeature, pGetFeature;
static PGetAttributes pGetAttributes;
static PGetPreparsed pGetPreparsed;
static PGetCaps pGetCaps;
static PFreePreparsed pFreePreparsed;
static PGetHidGuid pGetHidGuid;
static CRITICAL_SECTION cs;
static FILE *logf;

typedef struct { USHORT Size_lo, Size_hi, VendorID, ProductID, Version; } ATTR;

static void init(void) {
    if (real) return;
    wchar_t sys[MAX_PATH];
    GetSystemDirectoryW(sys, MAX_PATH); // SysWOW64 for a 32-bit process
    wcscat_s(sys, MAX_PATH, L"\\hid.dll");
    real = LoadLibraryW(sys);
    pSetFeature = (PSetFeature)GetProcAddress(real, "HidD_SetFeature");
    pGetFeature = (PSetFeature)GetProcAddress(real, "HidD_GetFeature");
    pGetAttributes = (PGetAttributes)GetProcAddress(real, "HidD_GetAttributes");
    pGetPreparsed = (PGetPreparsed)GetProcAddress(real, "HidD_GetPreparsedData");
    pGetCaps = (PGetCaps)GetProcAddress(real, "HidP_GetCaps");
    pFreePreparsed = (PFreePreparsed)GetProcAddress(real, "HidD_FreePreparsedData");
    pGetHidGuid = (PGetHidGuid)GetProcAddress(real, "HidD_GetHidGuid");
}

static void logbuf(const char *what, HANDLE h, const BYTE *b, ULONG n, BOOLEAN ok) {
    EnterCriticalSection(&cs);
    if (logf) {
        SYSTEMTIME t; GetLocalTime(&t);
        ULONG last = 0;
        for (ULONG i = 0; i < n; i++) if (b[i]) last = i;
        ULONG shown = last + 1 < 16 ? (n < 16 ? n : 16) : last + 1;
        fprintf(logf, "%02d:%02d:%02d.%03d %s h=%p len=%lu ok=%d :", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds, what, h, n, ok);
        for (ULONG i = 0; i < shown; i++) fprintf(logf, " %02X", b[i]);
        fprintf(logf, "\n");
        fflush(logf);
    }
    LeaveCriticalSection(&cs);
}

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID r) {
    if (reason == DLL_PROCESS_ATTACH) {
        InitializeCriticalSection(&cs);
        wchar_t path[MAX_PATH];
        GetModuleFileNameW(inst, path, MAX_PATH);
        wchar_t *slash = wcsrchr(path, L'\\');
        if (slash) wcscpy_s(slash + 1, MAX_PATH - (slash + 1 - path), L"hidlog.txt");
        logf = _wfsopen(path, L"a", _SH_DENYNO); // readable while the app runs
        if (logf) { fprintf(logf, "=== session start\n"); fflush(logf); }
    }
    return TRUE;
}

BOOLEAN WINAPI HidD_SetFeature(HANDLE h, PVOID b, ULONG n) {
    init();
    logbuf("SET", h, (BYTE *)b, n, 2);
    BOOLEAN ok = pSetFeature(h, b, n);
    if (!ok) logbuf("SET-FAIL", h, (BYTE *)b, 0, ok);
    return ok;
}

BOOLEAN WINAPI HidD_GetFeature(HANDLE h, PVOID b, ULONG n) {
    init();
    BYTE id = n ? ((BYTE *)b)[0] : 0;
    BOOLEAN ok = pGetFeature(h, b, n);
    char tag[32]; sprintf_s(tag, sizeof tag, "GET(id %02X)", id);
    logbuf(tag, h, (BYTE *)b, n, ok);
    return ok;
}

BOOLEAN WINAPI HidD_GetAttributes(HANDLE h, PVOID a) {
    init();
    BOOLEAN ok = pGetAttributes(h, a);
    if (ok) {
        ATTR *x = (ATTR *)a;
        EnterCriticalSection(&cs);
        if (logf) { fprintf(logf, "ATTR h=%p %04X:%04X\n", h, x->VendorID, x->ProductID); fflush(logf); }
        LeaveCriticalSection(&cs);
    }
    return ok;
}

BOOLEAN WINAPI HidD_GetPreparsedData(HANDLE h, PVOID *p) { init(); return pGetPreparsed(h, p); }
LONG WINAPI HidP_GetCaps(PVOID p, PVOID c) { init(); return pGetCaps(p, c); }
BOOLEAN WINAPI HidD_FreePreparsedData(PVOID p) { init(); return pFreePreparsed(p); }
void WINAPI HidD_GetHidGuid(GUID *g) { init(); pGetHidGuid(g); }
