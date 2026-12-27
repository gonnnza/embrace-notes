import { once } from "node:events";
import assert from "node:assert/strict";
import test from "node:test";
import { service } from "./github.mjs";

test("exchanges only a PKCE code or a refresh token and never discloses upstream errors", async (t) => {
  const calls = [];
  const server = service("app-id", "server-secret", async (url, request) => {
    calls.push({ url, body: Object.fromEntries(request.body) });
    const answer = calls.length <= 2
      ? { access_token: "ghu_example", refresh_token: "ghr_example", expires_in: 28800, ignored: true }
      : { error: "bad_refresh_token", error_description: "must not be returned" };
    return { ok: true, json: async () => answer };
  }).listen(0, "127.0.0.1");
  await once(server, "listening");
  t.after(() => server.close());
  const post = (path, body, extra = {}) => fetch(`http://127.0.0.1:${server.address().port}${path}`, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...extra },
    body: JSON.stringify(body),
  });
  const verifier = "x".repeat(43);
  assert.equal((await post("/exchange", { code: "abc", code_verifier: "short" })).status, 400);
  assert.equal((await post("/exchange", { code: "abc", code_verifier: verifier }, { origin: "https://example.com" })).status, 415);
  assert.equal(calls.length, 0);
  const exchange = await post("/exchange", { code: "abc", code_verifier: verifier, redirect_uri: "https://example.com" });
  assert.equal(exchange.status, 200);
  assert.equal(exchange.headers.get("cache-control"), "no-store");
  assert.deepEqual(await exchange.json(), { access_token: "ghu_example", refresh_token: "ghr_example", expires_in: 28800 });
  assert.deepEqual(calls[0], {
    url: "https://github.com/login/oauth/access_token",
    body: {
      code: "abc", code_verifier: verifier, redirect_uri: "http://127.0.0.1:43861/github/callback",
      client_id: "app-id", client_secret: "server-secret",
    },
  });
  assert.equal((await post("/refresh", { refresh_token: "ghr_example" })).status, 200);
  assert.equal(calls[1].body.grant_type, "refresh_token");
  const denied = await post("/refresh", { refresh_token: "ghr_example" });
  assert.equal(denied.status, 401);
  assert.deepEqual(await denied.json(), {});
});
