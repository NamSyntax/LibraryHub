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
const fold = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replaceAll("đ", "d");
function match(s, query) {
  if (!query) return true;
  const value = fold(s);
  return fold(query)
    .trim()
    .split(/\s+/)
    .every((t) => value.includes(t));
}

function index(data) {
  const books = new Map(data.copies.map((b) => [b.code, b]));
  const readers = new Map(data.readers.map((r) => [r.card, r]));
  const open = data.loans
    .filter((l) => !l.closed)
    .sort((a, b) => a.due.localeCompare(b.due) || a.id - b.id);
  const active = new Map(open.map((l) => [l.code, l]));
  const totals = new Map();
  for (const l of open) totals.set(l.card, (totals.get(l.card) ?? 0) + 1);
  return { books, readers, open, active, totals };
}

export { copies, count, date, h, index, match, plus };

// Keep usable matches ahead of unavailable copies of the same title.
export function suggestions(options, term, unavailable) {
  const usable = [],
    other = [];
  for (const row of options) {
    if (!match(Object.values(row).join(" "), term)) continue;
    if (!unavailable(row)) usable.push(row);
    else if (other.length < 8) other.push(row);
    if (usable.length === 8) break;
  }
  return usable.concat(other).slice(0, 8);
}
