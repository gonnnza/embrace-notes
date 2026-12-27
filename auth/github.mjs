import { createServer } from "node:http";
import { pathToFileURL } from "node:url";

const github = "https://github.com/login/oauth/access_token";
const callback = "http://127.0.0.1:43861/github/callback";

export function tokenRequest(path, body) {
  if (!body || typeof body !== "object") return null;
  if (path === "/exchange") {
    const { code, code_verifier } = body;
    if (typeof code !== "string" || !/^[a-zA-Z0-9]{1,256}$/.test(code) ||
        typeof code_verifier !== "string" || !/^[a-zA-Z0-9_-]{43}$/.test(code_verifier)) {
      return null;
    }
    return { code, code_verifier, redirect_uri: callback };
  }
  const { refresh_token } = body;
  if (path === "/refresh" && typeof refresh_token === "string" &&
      /^ghr_[a-zA-Z0-9_]{1,512}$/.test(refresh_token)) {
    return { grant_type: "refresh_token", refresh_token };
  }
  return null;
}

function send(res, status, data = {}) {
  res.writeHead(status, {
    "Content-Type": "application/json",
    "Cache-Control": "no-store",
    "X-Content-Type-Options": "nosniff",
  });
  res.end(JSON.stringify(data));
}

export function service(clientId, secret, fetchGithub = fetch) {
  return createServer({ requestTimeout: 15000, headersTimeout: 10000 }, async (req, res) => {
    if (req.method !== "POST" || !["/exchange", "/refresh"].includes(req.url)) {
      return send(res, 404);
    }
    if (req.headers["content-type"] !== "application/json" || req.headers.origin) {
      return send(res, 415);
    }
    const length = Number(req.headers["content-length"]);
    if (!Number.isSafeInteger(length) || length <= 0 || length > 2048) {
      res.setHeader("Connection", "close");
      return send(res, 413);
    }
    let args;
    try {
      const chunks = [];
      for await (const chunk of req) chunks.push(chunk);
      args = tokenRequest(req.url, JSON.parse(Buffer.concat(chunks).toString("utf8")));
    } catch {
      return send(res, 400);
    }
    if (!args) return send(res, 400);
    try {
      const upstream = await fetchGithub(github, {
        method: "POST",
        headers: { Accept: "application/json" },
        body: new URLSearchParams({ ...args, client_id: clientId, client_secret: secret }),
        redirect: "error",
        signal: AbortSignal.timeout(8000),
      });
      if (!upstream.ok) return send(res, 502);
      const grant = await upstream.json();
      if (grant.error) return send(res, 401);
      const { access_token, refresh_token, expires_in } = grant;
      if (typeof access_token !== "string" || typeof refresh_token !== "string" ||
          !Number.isSafeInteger(expires_in) || expires_in <= 0) return send(res, 502);
      return send(res, 200, { access_token, refresh_token, expires_in });
    } catch {
      return send(res, 502);
    }
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { EMBRACE_GITHUB_CLIENT_ID, EMBRACE_GITHUB_CLIENT_SECRET, PORT = "8787" } = process.env;
  if (!EMBRACE_GITHUB_CLIENT_ID || !EMBRACE_GITHUB_CLIENT_SECRET) {
    throw new Error("Configure the GitHub App client ID and client secret on the server.");
  }
  service(EMBRACE_GITHUB_CLIENT_ID, EMBRACE_GITHUB_CLIENT_SECRET).listen(Number(PORT), "127.0.0.1");
}
