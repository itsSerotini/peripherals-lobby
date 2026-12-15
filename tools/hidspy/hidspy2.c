// hidspy2: proxy hid.dll for the 8BitDo Ultimate Software V2 (32-bit).
// Every hid.dll export is forwarded to hidreal.dll (a copy of
// SysWOW64\hid.dll placed next to this one, see hidspy2.def); the feature /
// report calls are logged, and the IAT of 8BitDoAdvance.dll is patched so its
// CreateFile/ReadFile/WriteFile/GetOverlappedResult on HID handles and the
// XInputSetState it resolves with GetProcAddress are logged too.
// Output: hidlog.txt next to this DLL. Drop it next to a *copy* of the app.
#include <windows.h>
#include <stdio.h>
#include <share.h>
#include "fwd.h" // every other hid.dll export, forwarded to hidreal.dll

static CRITICAL_SECTION cs;
static int flag_noiat, flag_nogetproc; // files "noiat" / "nogetproc" next to the DLL disable those hooks (bisecting)
static FILE *logf;
static HMODULE real;

// ---------------------------------------------------------------- logging
static void logline(const char *fmt, ...) {
    EnterCriticalSection(&cs);
    if (logf) {
        SYSTEMTIME t; GetLocalTime(&t);
        fprintf(logf, "%02d:%02d:%02d.%03d ", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds);
        va_list ap; va_start(ap, fmt); vfprintf(logf, fmt, ap); va_end(ap);
        fputc('\n', logf);
        fflush(logf);
    }
    LeaveCriticalSection(&cs);
}

static void logbuf(const char *what, HANDLE h, const BYTE *b, ULONG n) {
    EnterCriticalSection(&cs);
    if (logf) {
        SYSTEMTIME t; GetLocalTime(&t);
        ULONG last = 0;
        for (ULONG i = 0; i < n; i++) if (b[i]) last = i;
        ULONG shown = last + 1 < 8 ? (n < 8 ? n : 8) : last + 1;
        fprintf(logf, "%02d:%02d:%02d.%03d %-9s h=%p n=%-3lu:", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds, what, h, n);
        for (ULONG i = 0; i < shown; i++) fprintf(logf, " %02X", b[i]);
        fputc('\n', logf);
        fflush(logf);
    }
    LeaveCriticalSection(&cs);
}

// ---------------------------------------------------------------- HID handles
#define MAXH 64
static HANDLE hids[MAXH];
static int is_hid(HANDLE h) {
    for (int i = 0; i < MAXH; i++) if (hids[i] == h) return 1;
    return 0;
}
// ring buffer: the app reopens devices every second, so old (closed) handles
// are simply overwritten; handle values get reused after CloseHandle anyway
static int hids_next;
static void add_hid(HANDLE h) {
    EnterCriticalSection(&cs);
    int known = 0;
    for (int i = 0; i < MAXH; i++) if (hids[i] == h) known = 1;
    if (!known) { hids[hids_next] = h; hids_next = (hids_next + 1) % MAXH; }
    LeaveCriticalSection(&cs);
}

// pending overlapped reads: logged when the app waits on the OVERLAPPED's
// event (WaitForSingleObject) or calls GetOverlappedResult, while the
// OVERLAPPED is still alive. A pending entry is dropped (never dereferenced)
// on the next ReadFile on the same handle: the OVERLAPPED may be gone by then.
typedef struct { OVERLAPPED *ov; HANDLE h, ev; BYTE *buf; DWORD len; } PEND;
#define MAXP 32
static PEND pend[MAXP];
static void pend_add(OVERLAPPED *ov, HANDLE h, BYTE *buf, DWORD len) {
    EnterCriticalSection(&cs);
    for (int i = 0; i < MAXP; i++) if (!pend[i].ov) { pend[i].ov = ov; pend[i].h = h; pend[i].ev = ov->hEvent; pend[i].buf = buf; pend[i].len = len; break; }
    LeaveCriticalSection(&cs);
}
// by OVERLAPPED (ov), by event (ev) or drop all of a handle (h)
static int pend_take(OVERLAPPED *ov, HANDLE ev, PEND *out) {
    int found = 0;
    EnterCriticalSection(&cs);
    for (int i = 0; i < MAXP; i++)
        if (pend[i].ov && ((ov && pend[i].ov == ov) || (ev && pend[i].ev == ev))) { *out = pend[i]; pend[i].ov = 0; found = 1; break; }
    LeaveCriticalSection(&cs);
    return found;
}
static void drop_pending(HANDLE h) {
    EnterCriticalSection(&cs);
    for (int i = 0; i < MAXP; i++) if (pend[i].ov && pend[i].h == h) pend[i].ov = 0;
    LeaveCriticalSection(&cs);
}
static void log_done(const PEND *p, DWORD got) {
    if (got > p->len) got = p->len;
    logbuf("READ", p->h, p->buf, got);
}

// ---------------------------------------------------------------- kernel32 hooks
typedef HANDLE (WINAPI *PCreateFileW)(LPCWSTR, DWORD, DWORD, LPSECURITY_ATTRIBUTES, DWORD, DWORD, HANDLE);
typedef HANDLE (WINAPI *PCreateFileA)(LPCSTR, DWORD, DWORD, LPSECURITY_ATTRIBUTES, DWORD, DWORD, HANDLE);
typedef BOOL (WINAPI *PReadFile)(HANDLE, LPVOID, DWORD, LPDWORD, LPOVERLAPPED);
typedef BOOL (WINAPI *PWriteFile)(HANDLE, LPCVOID, DWORD, LPDWORD, LPOVERLAPPED);
typedef BOOL (WINAPI *PGetOverlappedResult)(HANDLE, LPOVERLAPPED, LPDWORD, BOOL);
typedef FARPROC (WINAPI *PGetProcAddress)(HMODULE, LPCSTR);
typedef DWORD (WINAPI *PXInputSetState)(DWORD, void *);
typedef DWORD (WINAPI *PWaitForSingleObject)(HANDLE, DWORD);
static PWaitForSingleObject oWaitForSingleObject;

static PCreateFileW oCreateFileW;
static PCreateFileA oCreateFileA;
static PReadFile oReadFile;
static PWriteFile oWriteFile;
static PGetOverlappedResult oGetOverlappedResult;
static PGetProcAddress oGetProcAddress;
static PXInputSetState oXInputSetState;

static HANDLE WINAPI hCreateFileW(LPCWSTR p, DWORD a, DWORD s, LPSECURITY_ATTRIBUTES sa, DWORD c, DWORD f, HANDLE t) {
    HANDLE h = oCreateFileW(p, a, s, sa, c, f, t);
    if (p && (wcsstr(p, L"hid#") || wcsstr(p, L"HID#"))) {
        if (h != INVALID_HANDLE_VALUE && (wcsstr(p, L"vid_2dc8") || wcsstr(p, L"VID_2DC8"))) add_hid(h);
        char buf[512]; WideCharToMultiByte(CP_ACP, 0, p, -1, buf, sizeof buf, NULL, NULL);
        if (strstr(buf, "vid_2dc8&pid_2056") == NULL) logline("OPEN h=%p acc=%08lX ovl=%d %s", h, a, (f & FILE_FLAG_OVERLAPPED) != 0, buf);
    }
    return h;
}
static HANDLE WINAPI hCreateFileA(LPCSTR p, DWORD a, DWORD s, LPSECURITY_ATTRIBUTES sa, DWORD c, DWORD f, HANDLE t) {
    HANDLE h = oCreateFileA(p, a, s, sa, c, f, t);
    if (p && (strstr(p, "hid#") || strstr(p, "HID#"))) {
        if (h != INVALID_HANDLE_VALUE && (strstr(p, "vid_2dc8") || strstr(p, "VID_2DC8"))) add_hid(h);
        logline("OPEN h=%p acc=%08lX ovl=%d %s", h, a, (f & FILE_FLAG_OVERLAPPED) != 0, p);
    }
    return h;
}
static BOOL WINAPI hWriteFile(HANDLE h, LPCVOID b, DWORD n, LPDWORD w, LPOVERLAPPED ov) {
    int hid = is_hid(h);
    if (hid) { logbuf("WRITE", h, (const BYTE *)b, n); }
    BOOL ok = oWriteFile(h, b, n, w, ov);
    if (hid && !ok && GetLastError() != ERROR_IO_PENDING) logline("WRITE-FAIL h=%p err=%lu", h, GetLastError());
    return ok;
}
static BOOL WINAPI hReadFile(HANDLE h, LPVOID b, DWORD n, LPDWORD r, LPOVERLAPPED ov) {
    int hid = is_hid(h);
    if (hid) drop_pending(h);
    BOOL ok = oReadFile(h, b, n, r, ov);
    if (hid) {
        DWORD e = GetLastError();
        if (ok) logbuf("READ", h, (const BYTE *)b, r && *r <= n ? *r : n);
        else if (e == ERROR_IO_PENDING && ov) pend_add(ov, h, (BYTE *)b, n);
        else logline("READ-FAIL h=%p err=%lu", h, e);
        SetLastError(e);
    }
    return ok;
}
static BOOL WINAPI hGetOverlappedResult(HANDLE h, LPOVERLAPPED ov, LPDWORD n, BOOL wait) {
    BOOL ok = oGetOverlappedResult(h, ov, n, wait);
    DWORD e = GetLastError();
    if (is_hid(h)) {
        PEND p;
        if (ok && pend_take(ov, NULL, &p)) log_done(&p, n ? *n : 0);
    }
    SetLastError(e);
    return ok;
}
static DWORD WINAPI hWaitForSingleObject(HANDLE ev, DWORD ms) {
    DWORD r = oWaitForSingleObject(ev, ms);
    DWORD e = GetLastError();
    PEND p;
    if (r == WAIT_OBJECT_0 && pend_take(NULL, ev, &p)) {
        if (HasOverlappedIoCompleted(p.ov)) log_done(&p, (DWORD)p.ov->InternalHigh);
        else pend_add(p.ov, p.h, p.buf, p.len); // event shared with something else
    }
    SetLastError(e);
    return r;
}
static DWORD WINAPI hXInputSetState(DWORD i, void *vib) {
    WORD *v = (WORD *)vib;
    logline("XINPUT-VIB idx=%lu L=%u R=%u", i, v ? v[0] : 0, v ? v[1] : 0);
    return oXInputSetState(i, vib);
}
static FARPROC WINAPI hGetProcAddress(HMODULE m, LPCSTR name) {
    FARPROC f = oGetProcAddress(m, name);
    if (f && ((ULONG_PTR)name >> 16) && strcmp(name, "XInputSetState") == 0) {
        char mod[MAX_PATH] = ""; GetModuleFileNameA(m, mod, MAX_PATH);
        logline("GETPROC XInputSetState from %s", mod);
        oXInputSetState = (PXInputSetState)f;
        return (FARPROC)hXInputSetState;
    }
    return f;
}

static void patch_iat(HMODULE mod) {
    BYTE *base = (BYTE *)mod;
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    IMAGE_DATA_DIRECTORY dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
    if (!dir.VirtualAddress) return;
    int patched = 0;
    for (IMAGE_IMPORT_DESCRIPTOR *d = (IMAGE_IMPORT_DESCRIPTOR *)(base + dir.VirtualAddress); d->Name; d++) {
        if (!d->OriginalFirstThunk) continue;
        IMAGE_THUNK_DATA *names = (IMAGE_THUNK_DATA *)(base + d->OriginalFirstThunk);
        IMAGE_THUNK_DATA *iat = (IMAGE_THUNK_DATA *)(base + d->FirstThunk);
        for (; names->u1.AddressOfData; names++, iat++) {
            if (IMAGE_SNAP_BY_ORDINAL(names->u1.Ordinal)) continue;
            const char *fn = (const char *)((IMAGE_IMPORT_BY_NAME *)(base + names->u1.AddressOfData))->Name;
            void *hook = NULL, **orig = NULL;
            if (!strcmp(fn, "CreateFileW")) { hook = hCreateFileW; orig = (void **)&oCreateFileW; }
            else if (!strcmp(fn, "CreateFileA")) { hook = hCreateFileA; orig = (void **)&oCreateFileA; }
            else if (!strcmp(fn, "ReadFile")) { hook = hReadFile; orig = (void **)&oReadFile; }
            else if (!strcmp(fn, "WriteFile")) { hook = hWriteFile; orig = (void **)&oWriteFile; }
            else if (!strcmp(fn, "GetOverlappedResult")) { hook = hGetOverlappedResult; orig = (void **)&oGetOverlappedResult; }
            else if (!strcmp(fn, "WaitForSingleObject")) { hook = hWaitForSingleObject; orig = (void **)&oWaitForSingleObject; }
            else if (!flag_nogetproc && !strcmp(fn, "GetProcAddress")) { hook = hGetProcAddress; orig = (void **)&oGetProcAddress; }
            if (!hook || (void *)iat->u1.Function == hook) continue;
            *orig = (void *)iat->u1.Function;
            DWORD old;
            VirtualProtect(&iat->u1.Function, sizeof(void *), PAGE_READWRITE, &old);
            iat->u1.Function = (ULONG_PTR)hook;
            VirtualProtect(&iat->u1.Function, sizeof(void *), old, &old);
            patched++;
        }
    }
    char name[MAX_PATH] = ""; GetModuleFileNameA(mod, name, MAX_PATH);
    logline("IAT %s: %d hooks", name, patched);
}

static volatile LONG hooked;
static void ensure_hooks(void) {
    if (hooked) return;
    HMODULE m = GetModuleHandleA("8BitDoAdvance.dll");
    if (!m) return;
    if (InterlockedExchange(&hooked, 1)) return;
    if (flag_noiat) { logline("IAT hooks disabled (noiat)"); return; }
    patch_iat(m);
}

// ---------------------------------------------------------------- hid.dll exports we wrap
typedef BOOLEAN (WINAPI *PBuf)(HANDLE, PVOID, ULONG);
typedef BOOLEAN (WINAPI *PAttr)(HANDLE, PVOID);
typedef void (WINAPI *PGuid)(GUID *);
static FARPROC realfn(const char *n) {
    if (!real) real = LoadLibraryA("hidreal.dll");
    return GetProcAddress(real, n);
}

BOOLEAN WINAPI HidD_SetFeature(HANDLE h, PVOID b, ULONG n) {
    ensure_hooks();
    logbuf("SETFEAT", h, (BYTE *)b, n);
    BOOLEAN ok = ((PBuf)realfn("HidD_SetFeature"))(h, b, n);
    if (!ok) logline("SETFEAT-FAIL err=%lu", GetLastError());
    return ok;
}
BOOLEAN WINAPI HidD_GetFeature(HANDLE h, PVOID b, ULONG n) {
    ensure_hooks();
    BOOLEAN ok = ((PBuf)realfn("HidD_GetFeature"))(h, b, n);
    logbuf(ok ? "GETFEAT" : "GETFEAT-X", h, (BYTE *)b, n);
    return ok;
}
BOOLEAN WINAPI HidD_SetOutputReport(HANDLE h, PVOID b, ULONG n) {
    ensure_hooks();
    logbuf("SETOUT", h, (BYTE *)b, n);
    return ((PBuf)realfn("HidD_SetOutputReport"))(h, b, n);
}
BOOLEAN WINAPI HidD_GetInputReport(HANDLE h, PVOID b, ULONG n) {
    ensure_hooks();
    BOOLEAN ok = ((PBuf)realfn("HidD_GetInputReport"))(h, b, n);
    logbuf(ok ? "GETIN" : "GETIN-X", h, (BYTE *)b, n);
    return ok;
}
typedef struct { ULONG Size; USHORT VendorID, ProductID, Version; } ATTR;
BOOLEAN WINAPI HidD_GetAttributes(HANDLE h, PVOID a) {
    ensure_hooks();
    BOOLEAN ok = ((PAttr)realfn("HidD_GetAttributes"))(h, a);
    if (ok) {
        ATTR *x = (ATTR *)a;
        if (x->VendorID == 0x2DC8) { add_hid(h); logline("ATTR h=%p %04X:%04X v%04X", h, x->VendorID, x->ProductID, x->Version); }
    }
    return ok;
}
void WINAPI HidD_GetHidGuid(GUID *g) { ensure_hooks(); ((PGuid)realfn("HidD_GetHidGuid"))(g); }

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID r) {
    if (reason == DLL_PROCESS_ATTACH) {
        InitializeCriticalSection(&cs);
        wchar_t path[MAX_PATH];
        GetModuleFileNameW(inst, path, MAX_PATH);
        wchar_t *slash = wcsrchr(path, L'\\');
        if (slash) wcscpy_s(slash + 1, MAX_PATH - (slash + 1 - path), L"hidlog.txt");
        logf = _wfsopen(path, L"a", _SH_DENYNO); // readable while the app runs
        if (slash) { wcscpy_s(slash + 1, MAX_PATH - (slash + 1 - path), L"noiat"); flag_noiat = GetFileAttributesW(path) != INVALID_FILE_ATTRIBUTES; wcscpy_s(slash + 1, MAX_PATH - (slash + 1 - path), L"nogetproc"); flag_nogetproc = GetFileAttributesW(path) != INVALID_FILE_ATTRIBUTES; }
        logline("=== session start (hidspy2)");
        logline("flags: noiat=%d nogetproc=%d", flag_noiat, flag_nogetproc);
        ensure_hooks();
    }
    return TRUE;
}
