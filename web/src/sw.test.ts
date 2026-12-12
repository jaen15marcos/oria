import { expect, it, vi } from "vitest";
import code from "../public/sw.js?raw";

const ORIGIN = "https://oria.example";
type FakeRequest = { method: string; url: string; mode?: string };
type Listener = (event: unknown) => void;

/** Runs public/sw.js against a stand-in for the browser: listeners, a cache and the network. */
function load(network: (request: FakeRequest) => Promise<Response>) {
  const listeners: Record<string, Listener> = {};
  const kept = new Map<string, Response>();
  const key = (request: FakeRequest | string) =>
    typeof request === "string"
      ? new URL(request, ORIGIN).href
      : new URL(request.url, ORIGIN).href;
  const cache = {
    put: async (request: FakeRequest | string, response: Response) => {
      kept.set(key(request), response);
    },
    keys: async () => [...kept.keys()].map((url) => ({ method: "GET", url })),
    delete: async (request: FakeRequest) => kept.delete(key(request)),
  };
  const removed: string[] = [];
  const caches = {
    open: async () => cache,
    match: async (request: FakeRequest | string) =>
      kept.get(key(request))?.clone(),
    keys: async () => ["oria-v0", "oria-v1"],
    delete: async (name: string) => removed.push(name),
  };
  const fetched = vi.fn(network);
  const self = {
    addEventListener: (type: string, listener: Listener) => {
      listeners[type] = listener;
    },
    location: { origin: ORIGIN },
    skipWaiting: vi.fn(),
    clients: { claim: vi.fn(async () => undefined) },
  };
  new Function("self", "caches", "fetch", "Response", code)(
    self,
    caches,
    fetched,
    Response,
  );
  /** What the worker answers, or undefined when it leaves the request to the browser. */
  const ask = async (request: FakeRequest) => {
    let answer: Promise<Response> | undefined;
    listeners.fetch?.({
      request,
      respondWith: (response: Promise<Response>) => {
        answer = response;
      },
    });
    return answer ? await answer : undefined;
  };
  return { ask, kept, fetched, removed, listeners };
}

const page = (path: string): FakeRequest => ({
  method: "GET",
  url: `${ORIGIN}${path}`,
  mode: "navigate",
});
const get = (path: string): FakeRequest => ({
  method: "GET",
  url: path.startsWith("http") ? path : `${ORIGIN}${path}`,
});

it("never answers the API, a change, or another site: those go to the network untouched", async () => {
  const worker = load(async () => new Response("{}"));
  for (const request of [
    get("/api/v1/matches"),
    get("/api/v1/me/export"),
    { method: "POST", url: `${ORIGIN}/api/v1/visit` },
    { method: "POST", url: `${ORIGIN}/assets/app-1.js` },
    get("https://elsewhere.example/assets/x.js"),
    get("/manifest.webmanifest"),
  ]) {
    expect(await worker.ask(request)).toBeUndefined();
  }
  expect(worker.kept.size).toBe(0);
});

it("opens a page from the network, and from the kept shell when offline", async () => {
  let online = true;
  const worker = load(async (request) => {
    if (!online) throw new TypeError("offline");
    // A tab opened on /healthz answers JSON: it must not become the shell.
    return request.url.endsWith("/healthz")
      ? new Response('{"status":"ok"}', {
          headers: { "content-type": "application/json" },
        })
      : new Response("<html>new build</html>", {
          headers: {
            "content-type": "text/html; charset=utf-8",
            "content-security-policy": "default-src 'none'; script-src 'self'",
            "x-frame-options": "DENY",
          },
        });
  });
  expect(await (await worker.ask(page("/jobs/1")))?.text()).toBe(
    "<html>new build</html>",
  );
  expect([...worker.kept.keys()]).toEqual([`${ORIGIN}/`]);
  await worker.ask(page("/healthz"));
  online = false;
  const offline = await worker.ask(page("/settings"));
  expect(await offline?.text()).toBe("<html>new build</html>");
  // Opened from the cache, the page keeps the server's security headers.
  expect(offline?.headers.get("content-security-policy")).toBe(
    "default-src 'none'; script-src 'self'",
  );
  expect(offline?.headers.get("x-frame-options")).toBe("DENY");
});

it("keeps a hashed file the first time and lets the oldest go past eighty", async () => {
  const worker = load(async (request) => new Response(request.url));
  const first = await worker.ask(get("/assets/app-1.js"));
  const again = await worker.ask(get("/assets/app-1.js"));
  expect(await first?.text()).toBe(`${ORIGIN}/assets/app-1.js`);
  expect(await again?.text()).toBe(`${ORIGIN}/assets/app-1.js`);
  expect(worker.fetched).toHaveBeenCalledTimes(1);
  for (let n = 2; n <= 90; n++) await worker.ask(get(`/assets/app-${n}.js`));
  expect(worker.kept.size).toBe(80);
  expect(worker.kept.has(`${ORIGIN}/assets/app-1.js`)).toBe(false);
  expect(worker.kept.has(`${ORIGIN}/assets/app-90.js`)).toBe(true);
});

it("lets go of the caches of older versions when it takes over", async () => {
  const worker = load(async () => new Response(""));
  let waited: Promise<unknown> | undefined;
  worker.listeners.activate?.({
    waitUntil: (work: Promise<unknown>) => {
      waited = work;
    },
  });
  await waited;
  expect(worker.removed).toEqual(["oria-v0"]);
});

it("names the app as the rest of it does, with icons a phone can use", async () => {
  const { BRAND } = await import("./brand");
  const manifest = JSON.parse(
    (await import("../public/manifest.webmanifest?raw")).default,
  ) as {
    name: string;
    short_name: string;
    start_url: string;
    display: string;
    icons: { src: string; sizes: string; purpose?: string }[];
  };
  expect([manifest.name, manifest.short_name]).toEqual([BRAND, BRAND]);
  expect([manifest.start_url, manifest.display]).toEqual(["/", "standalone"]);
  expect(manifest.icons.map((icon) => icon.sizes)).toEqual([
    "any",
    "192x192",
    "512x512",
  ]);
  const html = (await import("../index.html?raw")).default;
  for (const link of [
    'rel="manifest" href="/manifest.webmanifest"',
    'rel="icon" href="/icon.svg"',
    'rel="apple-touch-icon" href="/apple-touch-icon.png"',
  ]) {
    expect(html).toContain(link);
  }
});
