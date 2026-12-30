function token() {
  const key = "loanleaf-key";
  if (/^#[0-9a-f]{64}$/.test(location.hash)) {
    sessionStorage.setItem(key, location.hash.slice(1));
    history.replaceState(null, "", "/");
  }
  return sessionStorage.getItem(key);
}
export async function request(body, endpoint = "desk") {
  const preview = endpoint === "preview";
  const key = token();
  if (!key) throw new Error("Open the full private link printed in the terminal.");
  let r;
  try {
    r = await fetch(`/api/${endpoint}`, {
      headers: {
        Authorization: `Bearer ${key}`,
        "Content-Type": preview ? "text/plain" : "application/json",
      },
      method: body === undefined ? "GET" : "POST",
      body: preview ? body : JSON.stringify(body),
      signal: AbortSignal.timeout(12000),
    });
  } catch {
    throw new Error("Connection lost. Check the terminal, then reload to verify any changes.");
  }
  if (r.status === 403)
    throw new Error("Open the full private link printed by the running Loanleaf process.");
  if (!r.ok)
    throw new Error(
      (await r.json().catch(() => null))?.error ??
        "Could not process this request. Check the input and try again.",
    );
  if (r.status !== 204) return r.json();
}
