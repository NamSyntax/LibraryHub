const $ = (q) => document.querySelector(q);
const dialog = $("dialog");
const workspace = $("#workspace");
const sections = {
  Desk: "Circulation desk",
  Catalog: "Catalog",
  Readers: "Readers",
  Loans: "Loans",
};
const h = (value) =>
  String(value ?? "").replace(
    /[&<>"']/g,
    (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c],
  );
const date = (d, opts = { month: "short", day: "numeric" }) =>
  new Date(`${d}T12:00:00Z`).toLocaleDateString("en-US", { timeZone: "UTC", ...opts });
const plus = (d, n) => new Date(Date.parse(d) + n * 86400000).toISOString().slice(0, 10);
const count = (n, s, plural = `${s}s`) => `${n} ${n === 1 ? s : plural}`;
const copies = (n) => count(n, "copy", "copies");
const action = (a, key, label, cls = "", extra = "") =>
  `<button type="button" class="${cls}" data-act="${a}" data-key="${h(key)}" ${extra}>${label}</button>`;
const fold = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replaceAll("đ", "d");
const match = (s, query) =>
  fold(query)
    .trim()
    .split(/\s+/)
    .every((t) => fold(s).includes(t));
const heading = (title, body) =>
  `<div class="line"><h2 id="dialog-title">${h(title)}</h2>${action("close", "", "×", "close", 'aria-label="Close dialog"')}</div>${body}`;
let db, books, readers, open, active, totals;
let view = "Desk",
  mode = "out",
  card = "",
  outgoing = [],
  incoming = [],
  due,
  filter = "",
  query = "",
  page = 0;
let lastSlip = "";
let busy = false,
  csv = "",
  choices = [],
  current = -1;
function token() {
  const key = "loanleaf-key";
  if (/^#[0-9a-f]{64}$/.test(location.hash)) {
    sessionStorage.setItem(key, location.hash.slice(1));
    history.replaceState(null, "", "/");
  }
  return sessionStorage.getItem(key);
}
async function request(body, endpoint = "desk") {
  const preview = endpoint === "preview";
  let r;
  try {
    r = await fetch(`/api/${endpoint}`, {
      headers: {
        Authorization: `Bearer ${token()}`,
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
function announce(msg = "") {
  $("#notice").textContent = msg;
}
function fail(msg) {
  const target = $(dialog.open ? "#feedback" : "#error");
  target.scrollIntoView({ block: "nearest" });
  target.innerHTML = `${h(msg)} ${action("reload", "", "Reload", "link")}`;
}
function focusScan() {
  ($("#scan") ?? $("#search"))?.focus();
}
function modal(html) {
  $("#feedback").textContent = "";
  $("#content").innerHTML = html;
  if (!dialog.open) dialog.showModal();
  dialog.scrollTop = 0;
  (
    dialog.querySelector("input:not([readonly])") ??
    dialog.querySelector(".primary") ??
    dialog.querySelector("button")
  )?.focus();
}
async function load() {
  const data = await request();
  db = data;
  books = new Map(data.copies.map((b) => [b.code, b]));
  readers = new Map(data.readers.map((r) => [r.card, r]));
  open = data.loans
    .filter((l) => !l.closed)
    .sort((a, b) => a.due.localeCompare(b.due) || a.id - b.id);
  active = new Map(open.map((l) => [l.code, l]));
  totals = new Map();
  for (const l of open) totals.set(l.card, (totals.get(l.card) ?? 0) + 1);
  if (!readers.has(card)) card = "";
  outgoing = outgoing.filter((code) => books.has(code) && !active.has(code));
  incoming = incoming.filter((id) => open.some((l) => l.id === id));
  if (!due || due < data.today) due = plus(data.today, 14);
  $("#local").textContent = data.demo ? "Demo library" : "Local library";
  $("#today").textContent = date(data.today, {
    weekday: "long",
    month: "long",
    day: "numeric",
    year: "numeric",
  });
  $("#error").textContent = "";
  render();
}
async function mutate(change, msg, onSaved = () => {}) {
  if (busy) return;
  busy = true;
  document.body.setAttribute("aria-busy", "true");
  workspace.inert = true;
  let saved = false;
  try {
    await request({ ...change, revision: db.revision });
    saved = true;
    dialog.close();
    await load();
    workspace.inert = false;
    onSaved();
    announce(msg);
  } catch (e) {
    fail((saved ? "Saved. Reload to see the result. " : "") + e.message);
  } finally {
    workspace.inert = false;
    busy = false;
    document.body.removeAttribute("aria-busy");
  }
}
function dueBadge(l) {
  if (l.closed) return `<span class="badge">In · ${date(l.closed)}</span>`;
  const days = Math.round((Date.parse(l.due) - Date.parse(db.today)) / 86400000);
  const label =
    days < 0
      ? `${count(-days, "day")} late`
      : days === 0
        ? "Due today"
        : days === 1
          ? "Tomorrow"
          : date(l.due);
  return `<span class="badge ${days < 0 ? "late" : days === 0 ? "today" : ""}" title="${l.due}">${label}</span>`;
}
function book(b, sub) {
  return `<span class="book t${Array.from(b.code).reduce((n, c) => n + c.charCodeAt(0), 0) % 5}" aria-hidden="true"></span><div class="grow"><strong>${h(b.title)}</strong><small>${h(sub ?? [b.code, b.author, b.shelf].filter(Boolean).join(" · "))}</small></div>`;
}
function reader(r) {
  return `<span class="avatar" aria-hidden="true">${h(
    r.name
      .split(/\s+/)
      .slice(0, 2)
      .map((s) => Array.from(s)[0])
      .join("")
      .toUpperCase(),
  )}</span><div class="grow"><strong>${h(r.name)}</strong><small>${h(r.card)} · ${totals.get(r.card) ?? 0} on loan</small></div>`;
}
function render() {
  document.title = `${sections[view]} · Loanleaf`;
  $("h1").textContent = sections[view];
  for (const b of document.querySelectorAll("nav button")) {
    if (b.dataset.key === view) b.setAttribute("aria-current", "page");
    else b.removeAttribute("aria-current");
  }
  if (view === "Desk") desk();
  else list();
}
function desk() {
  const checking = mode === "out",
    picking = checking && !card;
  const stack = checking ? outgoing : incoming.map((id) => open.find((l) => l.id === id).code);
  const label = checking ? "Check out" : "Check in";
  const late = open.filter((l) => l.due < db.today).length;
  const hint = picking
    ? "Reader name or card"
    : checking
      ? "Title, author or copy code"
      : "Title or copy code on loan";
  const disabled = !stack.length || (checking && !card);
  workspace.innerHTML = `<div class="grid"><section class="panel work" aria-label="Circulation">
 <div class="switch">${["out", "in"].map((m, i) => action("mode", m, i ? "Check in" : "Check out", "", `aria-pressed=${m === mode}`)).join("")}</div>
 ${
   checking
     ? `<div class="line"><h2 class="label">Reader</h2>${card ? action("clear", "", "Change", "link") : action("new", "reader", "+ New reader", "link")}</div>
 ${card ? `<div class="row selected">${reader(readers.get(card))}</div>` : ""}`
     : ""
 }
 ${picking ? "" : `<div class="line"><h2 class="label">${checking ? "Copies" : "Book drop"}</h2>${checking ? action("new", "copy", "+ Add copy", "link") : "<small>All readers</small>"}</div>`}
 <div class="picker"><input id="scan" type="search" aria-label="${hint}" role="combobox" aria-expanded="false" aria-controls="matches" aria-autocomplete="list" autocomplete="off" placeholder="${hint}"><kbd>/</kbd>
 <div id="matches" role="listbox" aria-label="Matching records" hidden></div></div>
 <div id="hint" role="status"></div>
 ${
   stack.length
     ? `<div class="stack">${stack
         .map((code) => {
           const b = books.get(code),
             l = active.get(code);
           return `<div class="row">${book(b, checking ? undefined : `${code} · ${readers.get(l.card).name} · ${b.shelf}`)}${action("drop", code, "×", "close", `aria-label="Remove ${h(code)} from stack"`)}</div>`;
         })
         .join("")}</div>`
     : `<div class="empty"><strong>${checking ? "Start a checkout" : "One stack, any reader"}</strong><p>${picking ? "Choose a reader, then scan or search for books." : checking ? "Scan a copy code or search for a title." : "Scan each copy you have. Get a shelf list when you finish."}</p></div>`
 }
 <div class="bar">${checking ? `<label for="due">Due back</label><input type="date" id="due" min="${db.today}" max="${plus(db.today, 366)}" value="${due}" required>` : `<small>${copies(stack.length)} selected</small>${lastSlip ? action("slip", "", "Last slip", "link") : ""}`}
 ${action("confirm", "", label + (stack.length ? ` · ${stack.length}` : ""), "primary", disabled ? "disabled" : "")}</div>
 </section>
 <section class="panel queue"><div class="line"><h2>Due next</h2>${action("view", "Loans", "All loans →", "link")}</div>
 <p class="summary">${count(open.length, "active loan")} <span>·</span> ${late} overdue</p>
 ${
   open
     .slice(0, 5)
     .map(
       (l) =>
         `<button class="row item" data-act="loan" data-key="${l.id}">${book(books.get(l.code), `${readers.get(l.card).name} · ${l.code}`)}${dueBadge(l)}</button>`,
     )
     .join("") ||
   `<div class="empty"><strong>${books.size ? "No books out" : "Build your catalog"}</strong><p>${books.size ? "Active loans will appear here in due date order." : "Add a physical copy, or import a spreadsheet saved as CSV."}</p>${!books.size ? action("new", "copy", "Add first copy", "primary") + action("import", "", "Import CSV", "link") : ""}</div>`
 }
 </section></div>`;
  const input = $("#scan");
  input.oninput = () => suggest();
  input.onfocus = () => suggest();
  input.onkeydown = handleScan;
  input.onblur = () => hide();
  if (checking)
    $("#due").oninput = (e) => {
      due = e.target.value;
    };
}
function hide() {
  $("#matches").hidden = true;
  $("#scan").setAttribute("aria-expanded", "false");
  $("#scan").removeAttribute("aria-activedescendant");
  current = -1;
}
function suggest() {
  const term = $("#scan").value.trim();
  const picking = mode === "out" && !card;
  const matches = $("#matches");
  hide();
  $("#hint").textContent = "";
  if (!term) return;
  const exact = term.toUpperCase();
  const options = picking ? db.readers : db.copies;
  const best = picking ? readers.get(exact) : books.get(exact);
  const hits = best
    ? [best]
    : options.filter((b) => match(Object.values(b).join(" "), term)).slice(0, 8);
  choices = hits.map((b) => {
    const l = active.get(b.code);
    const already = mode === "out" ? outgoing.includes(b.code) : incoming.includes(l?.id);
    const reason = picking
      ? ""
      : already
        ? "Already in stack"
        : mode === "in"
          ? !l
            ? "On shelf"
            : ""
          : l
            ? "On loan"
            : "";
    return { key: picking ? b.card : b.code, reason, html: picking ? reader(b) : book(b) };
  });
  if (!choices.length) {
    $("#hint").textContent = picking
      ? "No reader found. Check the card or add a reader."
      : "No matching copy. Check the code or search by title.";
    return;
  }
  matches.innerHTML = choices
    .map(
      (b, i) =>
        `<div role="option" aria-selected="false" aria-disabled="${!!b.reason}" class="row item" id="option-${i}" data-index="${i}">${b.html}${b.reason ? `<small>${b.reason}</small>` : ""}</div>`,
    )
    .join("");
  matches.onmousedown = (e) => e.preventDefault();
  matches.onclick = (e) => {
    const opt = e.target.closest("[data-index]");
    if (opt) {
      e.preventDefault();
      choose(Number(opt.dataset.index));
    }
  };
  matches.hidden = false;
  $("#scan").setAttribute("aria-expanded", "true");
}
function handleScan(e) {
  if (busy) return;
  if (e.key === "Escape") {
    hide();
    return;
  }
  if ($("#matches").hidden) return;
  if (e.key === "Enter") {
    e.preventDefault();
    if (current >= 0 || choices.length === 1) choose(Math.max(current, 0));
    else $("#hint").textContent = "Several matches. Use the arrow keys to choose one.";
  }
  if (["ArrowUp", "ArrowDown"].includes(e.key)) {
    e.preventDefault();
    current =
      (current + (e.key === "ArrowUp" ? (current < 0 ? 0 : -1) : 1) + choices.length) %
      choices.length;
    for (const [i, o] of Array.from($("#matches").children).entries())
      o.setAttribute("aria-selected", i === current);
    $("#scan").setAttribute("aria-activedescendant", `option-${current}`);
    $(`#option-${current}`).scrollIntoView({ block: "nearest" });
  }
}
function choose(i) {
  const { key, reason } = choices[i];
  if (reason) {
    hide();
    $("#hint").textContent = reason;
    $("#scan").select();
    return;
  }
  if (mode === "out" && !card) card = key;
  else if ((mode === "out" ? outgoing : incoming).length >= 50) {
    hide();
    $("#hint").textContent = "Finish this stack of 50 first.";
    return;
  } else if (mode === "out") outgoing.push(key);
  else incoming.push(active.get(key).id);
  announce();
  desk();
  focusScan();
  $("#hint").textContent = `${key} added`;
}
function list() {
  const catalog = view === "Catalog",
    people = view === "Readers";
  const filters = catalog
    ? ["All", "Available", "On loan"]
    : people
      ? ["All", "Borrowing"]
      : ["Active", "Overdue", "Due today", "Recent returns"];
  if (!filters.includes(filter)) filter = filters[0];
  workspace.innerHTML = `<section class="panel browse" aria-label="${view}"><div class="tools">
 <input type="search" id="search" aria-label="Search ${view}" placeholder="${catalog ? "Search titles, authors, shelves or codes" : people ? "Search names or cards" : "Search readers or books"}" value="${h(query)}">
 <select id="filter" aria-label="Show">${filters.map((f) => `<option ${filter === f ? "selected" : ""}>${f}</option>`).join("")}</select>
 ${catalog ? action("import", "", "Import CSV", "secondary") + action("new", "copy", "+ Add copy", "primary") : people ? action("new", "reader", "+ New reader", "primary") : ""}
 </div><div id="rows"></div></section>`;
  $("#search").oninput = (e) => {
    query = e.target.value;
    page = 0;
    rows();
  };
  $("#filter").onchange = (e) => {
    filter = e.target.value;
    page = 0;
    rows();
  };
  rows();
}
function rows() {
  const isLoan = view === "Loans";
  const values =
    view === "Catalog"
      ? db.copies.filter(
          (b) =>
            (filter === "All" || active.has(b.code) === (filter === "On loan")) &&
            match(Object.values(b).join(" "), query),
        )
      : view === "Readers"
        ? db.readers.filter(
            (r) => (filter === "All" || totals.has(r.card)) && match(`${r.card} ${r.name}`, query),
          )
        : (filter === "Recent returns" ? db.loans.filter((l) => l.closed) : open).filter(
            (l) =>
              (filter !== "Overdue" || l.due < db.today) &&
              (filter !== "Due today" || l.due === db.today) &&
              match(
                `${l.card} ${readers.get(l.card).name} ${l.code} ${books.get(l.code).title}`,
                query,
              ),
          );
  const limit = 24;
  page = Math.min(page, Math.max(0, Math.ceil(values.length / limit) - 1));
  const slice = values.slice(page * limit, (page + 1) * limit);
  $("#rows").innerHTML =
    `<div class="line"><p class="summary" role="status">${count(values.length, "result")}${filter === "Recent returns" ? " · Last 50 returns with reader and copy details" : ""}</p>${!isLoan && slice.length ? action("labels", "", "Print labels", "link") : ""}</div>${
      slice
        .map((b) => {
          const r = view === "Readers",
            key = r ? b.card : b.code,
            l = r ? null : active.get(key);
          return `<div class="row">${r ? reader(b) : isLoan ? book(books.get(key), `${readers.get(b.card).name} · ${b.card} · ${key}`) : book(b)}
 ${isLoan ? dueBadge(b) : r ? "" : l ? '<span class="badge">On loan</span>' : '<span class="badge available">Available</span>'}
 ${isLoan ? (b.closed ? "" : action("loan", b.id, "Review", "secondary")) : action("edit", key, "Edit", "link") + action(r ? "select" : l ? "loan" : "add", l?.id ?? key, l ? "Review" : r ? "Select" : outgoing.includes(key) ? "In stack" : "Check out", "secondary")}</div>`;
        })
        .join("") ||
      '<div class="empty"><strong>No matching records</strong><p>Try another search or filter.</p></div>'
    }
 ${values.length > limit ? `<div class="line">${action("page", page - 1, "Previous", "secondary", !page ? "disabled" : "")}Page ${page + 1} of ${Math.ceil(values.length / limit)}${action("page", page + 1, "Next", "secondary", (page + 1) * limit >= values.length ? "disabled" : "")}</div>` : ""}`;
  const labels = $('[data-act="labels"]');
  if (labels) labels.onclick = () => printLabels(slice, view === "Readers");
}
async function printLabels(records, cards) {
  const codes = records.map((r) => (cards ? r.card : r.code));
  modal(heading("Print labels", '<p id="preparing">Preparing labels…</p>'));
  const preparing = $("#preparing");
  try {
    const symbols = await request(codes, "labels");
    if (!dialog.open || !preparing.isConnected) return;
    const labels = symbols
      .map(
        ({ width, bars }, i) => `<div class="sticker">
      <small>${cards ? "Reader card" : h(records[i].shelf)}</small>
      <svg aria-hidden="true" preserveAspectRatio="none" viewBox="0 0 ${width} 32">${bars.map(([x, w]) => `<rect x="${x}" width="${w}" height="32"/>`).join("")}</svg>
      <strong>${h(codes[i])}</strong></div>`,
      )
      .join("");
    modal(
      heading(
        "Print labels",
        `<p>This page · ${count(codes.length, "label")}. Print at actual size. Test one Code 128 label with your scanner first.</p>
      ${action("print", "", "Print sheet", "primary wide")}<div class="sheet">${labels}</div>`,
      ),
    );
  } catch (e) {
    if (preparing.isConnected && dialog.open) fail(e.message);
  }
}
function navigate(next) {
  query = "";
  filter = "";
  view = next;
  page = 0;
  announce();
  render();
  $("#main").focus();
}
function edit(kind, key) {
  const isCopy = kind === "copy";
  const entry = key ? (isCopy ? books : readers).get(key) : {};
  const fields = isCopy
    ? [
        ["code", "Copy code", 32],
        ["title", "Title", 180],
        ["author", "Author (optional)", 120],
        ["shelf", "Shelf", 40],
      ]
    : [
        ["card", "Card number", 32],
        ["name", "Reader name", 100],
      ];
  modal(
    heading(
      key ? `Edit ${kind}` : isCopy ? "Add copy" : "New reader",
      `<form id="record">${fields.map(([name, label, limit], i) => `<label>${label}<input autocomplete="off" name="${name}" value="${h(entry[name])}" maxlength="${limit}" ${name !== "author" ? "required" : ""} ${i === 0 ? (key ? "readonly" : 'pattern="[A-Za-z0-9][A-Za-z0-9._\\-]*" title="Letters, digits, dots, underscores and hyphens"') : ""}></label>`).join("")}
 ${key ? "" : `<p>Use a unique ${isCopy ? "code for each physical copy" : "card for each reader"}. Letters are stored in uppercase.</p>`}
 <div class="line">${key ? action("remove", key, "Remove", "link danger") : ""}<button class="primary" type="submit">${key ? "Save changes" : isCopy ? "Add copy" : "Add reader"}</button></div></form>`,
    ),
  );
  $("#record").onsubmit = (e) => {
    e.preventDefault();
    const data = Object.fromEntries(new FormData(e.target));
    mutate(
      { action: `${key ? "edit" : "add"}_${kind}`, [kind]: data },
      key ? "Changes saved." : isCopy ? "Copy added." : "Reader added.",
      () => {
        if (!key && view === "Desk") {
          if (!isCopy) {
            card = data.card.toUpperCase();
            mode = "out";
          } else if (mode === "out" && card && outgoing.length < 50)
            outgoing.push(data.code.toUpperCase());
          desk();
          focusScan();
        } else if (!key) {
          navigate(view);
          query = (data.code ?? data.card).toUpperCase();
          list();
        }
      },
    );
  };
}
function remove(key) {
  const copy = view === "Catalog";
  modal(
    heading(
      `Remove ${h(key)}?`,
      `<p>This permanently removes the ${copy ? "copy" : "reader"} and unlinks it from previous loans. You can only remove records with no active loans.</p>
 <div class="line">${action("close", "", "Cancel", "secondary")}${action("delete", key, "Remove permanently", "danger primary")}</div>`,
    ),
  );
}
function loan(id) {
  const l = open.find((l) => l.id === Number(id));
  const b = books.get(l.code);
  const next = plus([l.due, db.today].sort()[1], 14);
  const max = plus(db.today, 366);
  modal(
    heading(
      "Review loan",
      `<div class="row">${book(b)}${dueBadge(l)}</div><div class="row">${reader(readers.get(l.card))}</div>
 <p>Checked out ${l.issued} · Due ${l.due}</p>
 ${l.due < max ? `<form id="renew" class="bar"><label for="new-due">New due date</label><input id="new-due" type="date" min="${l.due < db.today ? db.today : plus(l.due, 1)}" max="${max}" value="${[next, max].sort()[0]}" required><button type="submit" class="secondary">Renew</button></form>` : ""}
 ${action("collect", id, incoming.includes(l.id) ? "View return stack" : "Add to check-in stack", "primary wide")}`,
    ),
  );
  if ($("#renew"))
    $("#renew").onsubmit = (e) => {
      e.preventDefault();
      mutate({ action: "renew", id: l.id, due: $("#new-due").value }, "Due date updated.");
    };
}
function confirmStack() {
  if (mode === "out") {
    if (!$("#due").reportValidity()) return;
    const n = outgoing.length,
      name = readers.get(card).name;
    mutate(
      { action: "checkout", codes: outgoing, card, due },
      `${copies(n)} checked out to ${name}. Due ${due}.`,
      () => {
        outgoing = [];
        card = "";
        due = plus(db.today, 14);
        desk();
        focusScan();
      },
    );
  } else {
    const sorted = incoming
      .map((id) => books.get(open.find((l) => l.id === id).code))
      .sort(
        (a, b) =>
          a.shelf.localeCompare(b.shelf, "en", { numeric: true }) || a.title.localeCompare(b.title),
      );
    mutate({ action: "return", ids: incoming }, `Checked in ${copies(sorted.length)}.`, () => {
      incoming = [];
      lastSlip = heading(
        "Shelving slip",
        `<p>${copies(sorted.length)} checked in · ${db.today}</p>${sorted.map((b) => `<div class="row">${book(b, b.code)}<strong>${h(b.shelf)}</strong></div>`).join("")}
 <div class="line">${action("print", "", "Print slip", "secondary")}${action("close", "", "Done", "primary")}</div>`,
      );
      desk();
      modal(lastSlip);
    });
  }
}
function importFile() {
  csv = "";
  modal(
    heading(
      "Import copies",
      `<p>Save one row per physical copy as UTF-8 CSV. Use these columns in order. Leave author blank if unknown.</p>
 <pre>code,title,author,shelf
SF02,"Dune",Frank Herbert,Fiction</pre>
 <label>Choose a file<input type="file" accept=".csv,text/csv" id="csv"></label><small>Up to 1,000 copies and 1 MiB. Existing copies stay as they are.</small><div id="preview"></div>`,
    ),
  );
  $("#csv").onchange = async (e) => {
    const input = e.target,
      file = input.files[0];
    $("#feedback").textContent = "";
    $("#preview").textContent = "";
    if (!file) return;
    if (file.size > 1048576) {
      fail("File is larger than 1 MiB.");
      return;
    }
    input.disabled = true;
    try {
      const raw = new TextDecoder("utf-8", { fatal: true }).decode(await file.arrayBuffer());
      const rows = await request(raw, "preview");
      if (!input.isConnected) return;
      const dup = rows.find((b) => books.has(b.code));
      if (dup)
        throw new Error(`Copy ${dup.code} already exists. Resolve duplicates before importing.`);
      csv = raw;
      $("#preview").innerHTML =
        `<p>${copies(rows.length)} ready. Showing the first ${Math.min(rows.length, 5)}.</p>${rows
          .slice(0, 5)
          .map((b) => `<div class="row">${book(b)}</div>`)
          .join("")}${action("apply", "", `Import ${copies(rows.length)}`, "primary wide")}`;
    } catch (e) {
      if (input.isConnected) fail(e.message);
    } finally {
      input.disabled = false;
    }
  };
}
function help() {
  modal(
    heading(
      "Using the desk",
      `<p>Scan a reader card, then each physical copy. A keyboard scanner should send Enter after the code. Choose a due date and check out.</p>
 <p>For mixed returns, switch to Check in. Scan the copies, verify the list and check in once. Print the slip to shelve them.</p>
 <p><kbd>/</kbd> Focus search · <kbd>↑</kbd> <kbd>↓</kbd> Choose · <kbd>Enter</kbd> Add · <kbd>Esc</kbd> Close</p>
 <p>Switching views keeps both stacks. Reloading discards unsaved scans.</p>
 <p>${db.demo ? "Demo data lives in memory until you stop this process." : "Back up your database from the terminal using the same --db path, if set."}</p>
 ${db.demo ? "" : "<pre>loanleaf backup desk-copy.sqlite3</pre>"}${action("reload", "", "Reload desk", "secondary")}`,
    ),
  );
}
function collect(id) {
  if (!incoming.includes(id)) {
    if (incoming.length >= 50) {
      fail("Finish this stack of 50 first.");
      return;
    }
    incoming.push(id);
  }
  dialog.close();
  mode = "in";
  navigate("Desk");
  focusScan();
}
document.addEventListener("click", (e) => {
  const button = e.target.closest("[data-act]");
  if (!button || busy) return;
  const { act, key } = button.dataset;
  if (act === "reload") {
    if (db && !dialog.open) {
      const before = [...outgoing, ...incoming.map((id) => open.find((l) => l.id === id).code)];
      busy = true;
      workspace.inert = true;
      load()
        .then(() => {
          const left = [...outgoing, ...incoming.map((id) => open.find((l) => l.id === id).code)];
          const gone = before.filter((code) => !left.includes(code));
          announce(
            gone.length
              ? `Reloaded. Removed unavailable copies: ${gone.join(", ")}. Review both stacks.`
              : "Reloaded. Review pending scans and due dates before saving.",
          );
        })
        .catch((e) => fail(e.message))
        .finally(() => {
          busy = false;
          workspace.inert = false;
        });
      return;
    }
    location.reload();
    return;
  }
  if (!db) return;
  if (act === "slip") modal(lastSlip);
  if (act === "view") navigate(key);
  if (act === "mode") {
    mode = key;
    announce();
    desk();
    focusScan();
  }
  if (act === "clear") {
    card = "";
    desk();
    focusScan();
  }
  if (act === "drop") {
    if (mode === "out") outgoing = outgoing.filter((code) => code !== key);
    else incoming = incoming.filter((id) => id !== active.get(key).id);
    desk();
    focusScan();
  }
  if (act === "confirm") confirmStack();
  if (act === "close") {
    dialog.close();
    if (view === "Desk") focusScan();
  }
  if (act === "help") help();
  if (act === "new") edit(key);
  if (act === "edit") edit(view === "Catalog" ? "copy" : "reader", key);
  if (act === "remove") remove(key);
  if (act === "delete")
    mutate(
      view === "Catalog"
        ? { action: "remove_copy", code: key }
        : { action: "remove_reader", card: key },
      "Record removed.",
    );
  if (act === "loan") loan(key);
  if (act === "collect") collect(Number(key));
  if (act === "add" || act === "select") {
    if (act === "add" && !outgoing.includes(key)) {
      if (outgoing.length >= 50) {
        fail("Finish this stack of 50 first.");
        return;
      }
      outgoing.push(key);
    }
    if (act === "select") card = key;
    mode = "out";
    navigate("Desk");
    focusScan();
  }
  if (act === "page") {
    page = Number(key);
    rows();
    focusScan();
  }
  if (act === "print") window.print();
  if (act === "import") importFile();
  if (act === "apply")
    mutate({ action: "import", csv }, "Copies imported.", () => {
      csv = "";
      navigate("Catalog");
      announce("Copies imported.");
    });
});
dialog.addEventListener("cancel", (e) => {
  if (busy) e.preventDefault();
});
document.addEventListener("keydown", (e) => {
  if (
    busy ||
    !db ||
    dialog.open ||
    e.ctrlKey ||
    e.metaKey ||
    e.altKey ||
    e.target.matches("input,select,textarea")
  )
    return;
  if (e.key === "/") {
    e.preventDefault();
    focusScan();
  }
  if (e.key === "?") help();
});
window.addEventListener("beforeunload", (e) => {
  if (outgoing.length || incoming.length || busy) e.preventDefault();
});
load().catch((e) => {
  workspace.textContent = "";
  fail(e.message);
});
