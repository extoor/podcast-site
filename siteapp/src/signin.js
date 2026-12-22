// The sign-in page of the site's app (signin.rs). The passkey button, where the browser has
// passkeys, signed in already or not; after it the page's own form lets the app in, with the
// token of the session the passkey opened. Done: back to the app
// at once — the button of the page is for a browser that does not let a page open an app.
(function () {
"use strict";
var d = document, back = d.getElementById("back"), pk = d.getElementById("passkey"), say = d.getElementById("say");
if (back) { location.href = back.href; return; }
if (!pk || !passkeySignIn) return;
pk.hidden = false;
pk.onclick = function () {
pk.disabled = true; say.textContent = "";
passkeySignIn().then(function (r) {
if (r == "in") return fetch("/auth/me", { credentials: "same-origin" }).then(function (a) { return a.json(); }).then(function (me) {
var f = d.getElementById("allow"); f.elements.csrf.value = me.csrf; f.submit(); });
pk.disabled = false;
if (r == "blocked") say.textContent = say.dataset.blocked;
else if (r) say.textContent = r.error || say.dataset.failed;
}).catch(function () { location.reload(); });
};
})();
