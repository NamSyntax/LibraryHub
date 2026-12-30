import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { test } from "node:test";
import { AxeBuilder } from "@axe-core/playwright";
import { chromium, firefox, webkit } from "playwright";

const engine = process.env.BROWSER ?? "chromium";
const binary = process.env.BINARY ?? "./target/debug/loanleaf";
const click = (p, name) => p.getByRole("button", { name, exact: true }).click();
const scan = async (p, code) => {
  await p.fill("#scan", code);
  await p.press("#scan", "Enter");
};
const status = (p, s) => p.locator("#notice").filter({ hasText: s }).waitFor();
async function boot(t, demo = true) {
  const dir = await mkdtemp(join(tmpdir(), "loanleaf-"));
  const proc = spawn(
    binary,
    ["--port", "0", ...(demo ? ["demo"] : ["--db", join(dir, "desk.sqlite3")])],
    { stdio: ["ignore", "pipe", "inherit"] },
  );
  t.after(async () => {
    if (proc.exitCode === null && proc.signalCode === null) {
      const exit = once(proc, "exit");
      proc.kill();
      await exit;
    }
    await rm(dir, { recursive: true, force: true });
  });
  let url;
  for await (const line of createInterface({ input: proc.stdout })) {
    if (line.startsWith("http://")) {
      url = line;
      break;
    }
  }
  assert.ok(url, "Missing launch link");
  const b = await { chromium, firefox, webkit }[engine].launch();
  t.after(() => b.close());
  const ctx = await b.newContext();
  const errors = [];
  t.after(() => assert.deepEqual(errors, []));
  const open = async () => {
    const p = await ctx.newPage();
    p.setDefaultTimeout(6000);
    p.on("pageerror", (e) => errors.push(e.message));
    await p.goto(url);
    await p.waitForSelector("#scan");
    assert.equal(new URL(p.url()).hash, "");
    return p;
  };
  return { p: await open(), open };
}
async function accessible(page) {
  const results = await new AxeBuilder({ page }).analyze();
  assert.deepEqual(
    results.violations.map((v) => [v.id, v.nodes.map((n) => n.target)]),
    [],
  );
}
test("New library: enter a card, import UTF-8, lend copies and return one", async (t) => {
  const { p } = await boot(t, false);
  await click(p, "+ New reader");
  await p.getByLabel("Card number").fill("a1");
  await p.getByLabel("Reader name", { exact: true }).fill("Đức Linh");
  await click(p, "Add reader");
  await status(p, "Reader added");
  await click(p, "Catalog");
  await click(p, "Import CSV");
  const upload = (s) =>
    p.locator("#csv").setInputFiles({
      name: "stack.csv",
      mimeType: "text/csv",
      buffer: Buffer.from(`code,title,author,shelf\n${s}`),
    });
  await upload("A1,Book,,S1\na1,Book,,S2");
  await p.locator("#feedback").filter({ hasText: "appears twice" }).waitFor();
  await upload('A1,"Dune, book 1",Herbert,SF 2\nA2,<img src=x>,,SF 1');
  await click(p, "Import 2 copies");
  await status(p, "Copies imported");
  assert.equal(await p.locator("#rows img").count(), 0);
  await click(p, "Desk");
  await scan(p, "a1");
  await scan(p, "A2");
  await scan(p, "A2");
  assert.match(await p.innerText("#hint"), /Already/);
  await click(p, "Check out · 2");
  await status(p, "checked out to Đức Linh");
  await p.reload();
  await click(p, "Readers");
  await click(p, "Select");
  assert.match(await p.innerText(".selected"), /2 on loan/);
  await click(p, "Check in");
  await scan(p, "A2");
  await click(p, "Check in · 1");
  await click(p, "Done");
  await click(p, "Loans");
  assert.equal(await p.locator("#rows .row").count(), 1);
  await p.selectOption("#filter", { label: "Recent returns" });
  assert.match(await p.innerText("#rows"), /<img src=x>/);
  await click(p, "Catalog");
  await p.selectOption("#filter", { label: "Available" });
  await click(p, "Edit");
  await click(p, "Remove");
  await click(p, "Remove permanently");
  await status(p, "Record removed");
  assert.equal(await p.locator("#rows .row").count(), 0);
});
test("Mixed returns: reader-free shelf order, print, reprint and partial check-in", async (t) => {
  const { p } = await boot(t);
  await click(p, "Check in");
  for (const code of ["B108", "B110", "B104"]) await scan(p, code);
  await click(p, "Check in · 3");
  await p.getByRole("heading", { name: "Shelving slip" }).waitFor();
  const slip = await p.innerText("dialog");
  assert.match(slip, /B104.*B110.*B108/s);
  assert.doesNotMatch(slip, /Park|Bell|Nguyễn/);
  await p.emulateMedia({ media: "print" });
  assert.equal(await p.isVisible("main"), false);
  await p.emulateMedia({ media: "screen" });
  await click(p, "Done");
  await click(p, "Last slip");
  assert.equal(await p.innerText("dialog"), slip);
  await p.keyboard.press("Escape");
  assert.match(await p.innerText(".queue"), /3 active loans/);
  assert.match(await p.innerText(".queue"), /B101/);
});
test("Keyboard lookup, disambiguation, renewal and recent status", async (t) => {
  const { p } = await boot(t);
  await p.keyboard.press("/");
  assert.equal(await p.evaluate(() => document.activeElement.id), "scan");
  await scan(p, "nguyen");
  await scan(p, "Earthsea");
  assert.match(await p.innerText("#hint"), /Several matches/);
  await p.keyboard.press("ArrowDown");
  assert.match(await p.innerText("#option-0"), /B102/);
  await p.keyboard.press("Enter");
  assert.match(await p.innerText(".stack"), /B102/);
  await click(p, "Remove B102 from stack");
  await p.locator(".queue button.item").first().click();
  const value = await p.inputValue("#new-due");
  assert.match(value, /^\d{4}-\d\d-\d\d$/);
  await click(p, "Renew");
  await status(p, "Due date updated");
  await click(p, "Loans");
  await p.fill("#search", "B101");
  await click(p, "Review");
  assert.ok((await p.innerText("dialog")).includes(value));
  await click(p, "Add to check-in stack");
  assert.match(await p.innerText(".stack"), /B101/);
});
test("Stale tab keeps valid scans without replaying a transaction", async (t) => {
  const { p, open } = await boot(t);
  const other = await open();
  for (const page of [p, other]) {
    await click(page, "Check in");
    await scan(page, "B101");
  }
  await scan(other, "B108");
  await click(p, "Check in · 1");
  await click(p, "Done");
  await click(other, "Check in · 2");
  await other.locator("#error").filter({ hasText: "desk has changed" }).waitFor();
  await click(other, "Reload");
  await status(other, "Removed unavailable copies: B101");
  assert.match(await other.innerText(".stack"), /B108/);
  await click(other, "Check in · 1");
  await click(other, "Done");
  assert.match(await other.innerText(".queue"), /4 active loans/);
});
test("Forms, help, responsive layout and accessibility", async (t) => {
  const { p } = await boot(t, false);
  await click(p, "Add first copy");
  await p.getByLabel("Copy code").fill("Q.1-b");
  await p.getByLabel("Title", { exact: true }).fill("A Small Library");
  await p.getByLabel("Shelf").fill("Window");
  await click(p, "Add copy");
  await status(p, "Copy added");
  await click(p, "Catalog");
  await click(p, "Edit");
  await p.getByLabel("Title", { exact: true }).fill("A".repeat(175));
  await click(p, "Save changes");
  await status(p, "Changes saved");
  for (const view of ["Catalog", "Readers", "Loans", "Desk"]) {
    await click(p, view);
    for (const width of [320, 390, 800, 1360]) {
      await p.setViewportSize({ width, height: 800 });
      assert.ok(
        await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
        `${view} at ${width}`,
      );
    }
    if (engine === "chromium") await accessible(p);
  }
  await p.keyboard.press("?");
  await p.getByRole("heading", { name: "Using the desk" }).waitFor();
  if (engine === "chromium") await accessible(p);
  await p.keyboard.press("Escape");
  await p.getByRole("dialog").waitFor({ state: "hidden" });
});

test("Print labels for the filtered page, without reader names", async (t) => {
  const { p } = await boot(t);
  await click(p, "Catalog");
  await click(p, "Print labels");
  await p.waitForSelector(".sticker");
  assert.equal(await p.locator(".sticker").count(), 16);
  if (engine === "chromium" && process.env.LABEL_PDF)
    await p.pdf({
      path: process.env.LABEL_PDF,
      format: "A4",
      margin: { top: "12mm", right: "12mm", bottom: "12mm", left: "12mm" },
    });
  await p.keyboard.press("Escape");
  await click(p, "Readers");
  await p.fill("#search", "nguyen");
  await click(p, "Print labels");
  await p.waitForSelector(".sticker");
  assert.equal(await p.locator(".sticker").count(), 1);
  assert.match(await p.innerText(".sheet"), /R02/);
  assert.doesNotMatch(await p.innerText(".sheet"), /Linh/);
});
