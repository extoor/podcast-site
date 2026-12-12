/* MSVC's leniencies mingw-w64 doesn't have, for MilkDrop 2's sources (force-included) */
#ifndef MILKDROP_MINGW_COMPAT
#define MILKDROP_MINGW_COMPAT
#include <float.h>
#ifdef __cplusplus
#include <bits/stdc++.h>
#endif
/* MSVC's windows.h macros: mixed types pass */
#ifndef min
#define min(a, b) (((a) < (b)) ? (a) : (b))
#endif
#ifndef max
#define max(a, b) (((a) > (b)) ? (a) : (b))
#endif
/* the stand: a message box would wait for a click — stubs.cpp writes it to stderr */
#ifdef __cplusplus
#include <windows.h>
extern "C" int WINAPI mdw_msgboxw(HWND, LPCWSTR, LPCWSTR, UINT);
extern "C" int WINAPI mdw_msgboxa(HWND, LPCSTR, LPCSTR, UINT);
#undef MessageBox
#define MessageBoxW mdw_msgboxw
#define MessageBoxA mdw_msgboxa
#define MessageBox mdw_msgboxa
#endif
#endif
