// Signing in to the site with a passkey: the ceremony of the browser and the site's answer.
// Shared by the site's script (its account button, site.js follows this in the same file)
// and the sign-in page of the site's app (siteapp, signin.js).
// passkeySignIn(): a promise of "in", "blocked", "" (the visitor closed the browser's
// window) or { error: what to say, if the site said it }.
var passkeySignIn = (function () {
"use strict";
function b64(b) { var s = "", a = new Uint8Array(b); for (var i = 0; i < a.length; i++) s += String.fromCharCode(a[i]);
return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, ""); }
function unb64(s) { var r = atob(s.replace(/-/g, "+").replace(/_/g, "/")), a = new Uint8Array(r.length);
for (var i = 0; i < r.length; i++) a[i] = r.charCodeAt(i); return a; }
function post(u, body) { return fetch(u, { method: "POST", credentials: "same-origin",
headers: { "Content-Type": "application/json" }, body: JSON.stringify(body || {}) }); }
if (!window.PublicKeyCredential || !navigator.credentials) return null;
return function () {
return post("/auth/passkey/options").then(function (r) { if (!r.ok) throw 0; return r.json(); }).then(function (o) {
return navigator.credentials.get({ publicKey: { challenge: unb64(o.challenge), rpId: o.rpId,
userVerification: "preferred", timeout: 120000 } }); }).then(function (c) { var r = c.response;
return post("/auth/passkey/login", { id: b64(c.rawId), clientDataJSON: b64(r.clientDataJSON),
authenticatorData: b64(r.authenticatorData), signature: b64(r.signature),
userHandle: r.userHandle ? b64(r.userHandle) : null, lang: document.documentElement.lang }); }).then(function (r) {
if (r.ok) return "in";
if (r.status == 403) return "blocked";
return r.json().catch(function () { return {}; }).then(function (j) { return { error: j.error || "" }; });
}).catch(function (e) {
if (e && (e.name == "NotAllowedError" || e.name == "AbortError")) return "";
if (window.console) console.warn("passkey", e);
return { error: "", name: e && e.name || "" }; });
};
})();
