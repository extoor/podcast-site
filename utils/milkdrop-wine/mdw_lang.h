/* Winamp's language service (Wasabi) without Winamp: the strings, dialogs and menus come
   straight from the plugin's own resources (its English ones) */
#ifndef MDW_LANG_H
#define MDW_LANG_H
#include <windows.h>
extern HINSTANCE WASABI_API_LNG_HINST, WASABI_API_ORIG_HINST;
wchar_t *mdw_strw(UINT id);
char *mdw_str(UINT id);
#undef WASABI_API_LNGSTRING
#undef WASABI_API_LNGSTRINGW
#undef WASABI_API_LNGSTRING_BUF
#undef WASABI_API_LNGSTRINGW_BUF
#undef WASABI_API_DIALOGBOXPARAMW
#undef WASABI_API_CREATEDIALOGPARAMW
#undef WASABI_API_LOADMENU
#undef WASABI_API_START_LANG
#define WASABI_API_LNGSTRING(id) mdw_str(id)
#define WASABI_API_LNGSTRINGW(id) mdw_strw(id)
#define WASABI_API_LNGSTRING_BUF(id, buf, len) (LoadStringA(WASABI_API_ORIG_HINST, (id), (buf), (len)), (buf))
#define WASABI_API_LNGSTRINGW_BUF(id, buf, len) (LoadStringW(WASABI_API_ORIG_HINST, (id), (buf), (len)), (buf))
#define WASABI_API_DIALOGBOXPARAMW(id, parent, proc, param) \
  DialogBoxParamW(WASABI_API_ORIG_HINST, MAKEINTRESOURCEW(id), (parent), (DLGPROC)(proc), (param))
#define WASABI_API_CREATEDIALOGPARAMW(id, parent, proc, param) \
  CreateDialogParamW(WASABI_API_ORIG_HINST, MAKEINTRESOURCEW(id), (parent), (DLGPROC)(proc), (param))
#define WASABI_API_LOADMENU(id) LoadMenuA(WASABI_API_ORIG_HINST, MAKEINTRESOURCEA(id))
#define WASABI_API_START_LANG(orig, guid) (WASABI_API_ORIG_HINST = WASABI_API_LNG_HINST = (orig))
#endif
