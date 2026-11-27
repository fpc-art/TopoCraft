// Offline cache for the TopoCraft web app: network first (so updates show at once), the cached
// copy when offline.
const CACHE = "topocraft-v0.1.0";
const FILES = ["./", "index.html", "manifest.json", "icons/icon-64.png", "icons/icon-192.png", "icons/icon-512.png", "pkg/topocraft.js", "pkg/topocraft_bg.wasm"];

self.addEventListener("install", (e) => {
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll(FILES)));
  self.skipWaiting();
});

self.addEventListener("activate", (e) => {
  e.waitUntil(caches.keys().then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k)))));
});

self.addEventListener("fetch", (e) => {
  if (e.request.method !== "GET") return;
  e.respondWith(
    fetch(e.request)
      .then((res) => {
        if (res.ok) {
          const copy = res.clone();
          caches.open(CACHE).then((c) => c.put(e.request, copy));
        }
        return res;
      })
      .catch(() => caches.match(e.request))
  );
});
