// oria's service worker (spec, "After launch": a web manifest and a service worker from M0
// onward). It keeps two things, so the app opens with no network and installs on a phone:
// the page shell (index.html, the same for everyone) and the hashed files under /assets/,
// which never change once built. It never keeps an answer of the API, or anything else a
// person's data could be in: those go to the network as if it were not here.

const CACHE = "oria-v1";
const SHELL = "/";
// Each build adds new hashed files; the oldest are let go past this many.
const MOST_FILES = 80;

/** How a request is answered: "shell", "asset", or "network" (left to the browser). */
function strategy(request, origin) {
  if (request.method !== "GET") return "network";
  const url = new URL(request.url);
  if (url.origin !== origin) return "network";
  if (url.pathname.startsWith("/api/")) return "network";
  if (request.mode === "navigate") return "shell";
  if (url.pathname.startsWith("/assets/")) return "asset";
  return "network";
}

async function keep(request, response) {
  const cache = await caches.open(CACHE);
  await cache.put(request, response);
  const kept = await cache.keys();
  // Keys come back in the order they were put: the first are the oldest.
  for (const old of kept.slice(0, Math.max(0, kept.length - MOST_FILES))) {
    await cache.delete(old);
  }
}

/**
 * A page: the network first, so a new build shows at once; the kept shell when offline. Only
 * the app's own page is kept (HTML), as a fresh copy that does not remember the address it
 * came from: opening /healthz in a tab does not replace it, and a stop or join link is not kept.
 */
async function page(request) {
  try {
    const response = await fetch(request);
    const html = (response.headers.get("content-type") ?? "").startsWith(
      "text/html",
    );
    if (response.ok && html) {
      // A copy with the server's own headers (the content security policy and the rest),
      // but not the address it was fetched from.
      const body = await response.clone().text();
      await keep(
        SHELL,
        new Response(body, { status: 200, headers: response.headers }),
      );
    }
    return response;
  } catch {
    return (await caches.match(SHELL)) ?? Response.error();
  }
}

/** A hashed file: kept the first time, then answered from the cache. */
async function asset(request) {
  const kept = await caches.match(request);
  if (kept) return kept;
  const response = await fetch(request);
  if (response.ok) await keep(request, response.clone());
  return response;
}

self.addEventListener("install", () => self.skipWaiting());

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((names) =>
        Promise.all(
          names
            .filter((name) => name !== CACHE)
            .map((name) => caches.delete(name)),
        ),
      )
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("fetch", (event) => {
  const how = strategy(event.request, self.location.origin);
  if (how === "shell") event.respondWith(page(event.request));
  else if (how === "asset") event.respondWith(asset(event.request));
});
