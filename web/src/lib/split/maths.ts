// The bill splitter's maths, copied from Pennywise 1 (web/src/lib/split/maths.ts, itself the
// widget's Model.js), so both apps split to the paisa alike. Amounts are rupees here.
// @ts-nocheck
/* eslint-disable */

export const SPLIT_PALETTE = ["#4cc9f0", "#f72585", "#b5e48c", "#ff9f1c", "#9b5de5", "#00f5d4", "#ff595e", "#ffca3a",
                     "#8ac926", "#1982c4", "#e07a5f", "#c77dff", "#06d6a0", "#ef476f", "#fca311", "#90e0ef"]

// A steady colour for a person's avatar, from their name.
export function personColor(name) {
  var palette = ["#e07a5f", "#81b29a", "#f2cc8f", "#7aa6e0", "#c08bd8", "#5fc4c0", "#e0a15f", "#d8708f"]
  var h = 0, s = String(name || "")
  for (var i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) >>> 0
  return palette[h % palette.length]
}

// "Ashwin K" -> "AK", "riya" -> "R".
export function personInitials(name) {
  var parts = String(name || "").trim().split(/\s+/).filter(function (w) { return w })
  if (!parts.length) return "?"
  return (parts[0][0] + (parts.length > 1 ? parts[parts.length - 1][0] : "")).toUpperCase()
}

// What each person pays of a group payment (the bill splitter).
// `items`: [{line, amount}] (the bill's lines; one line for the whole amount when there is no bill).
// `detail`: {people: [names], items: [{line, people, mode, values}], overrides: {name: rupees}};
// "You" is me. Per line `mode`: "even" (default), "percent" / "shares" (values are weights), or
// "amount" (values are each one's rupees of the line; a gap is reported in lineErrors and is mine).
// A line nobody ticked is mine. Extras (paid minus the lines: tax, GST, charges, discount, round off)
// are split equally among everyone who shares at least one line. Overrides fix a person's final
// amount; the rest of what was paid is spread over the others in proportion, so the total is `paid`.
// Returns {shares: {name: rupees}, mine, computed: {name: rupees incl. You}, unassigned, extras,
// extraEach, sharing: [names], lineErrors: {line: rupees}, total, ok}.
export function splitShares(items, detail, paid) {
  var people = ((detail && detail.people) || []).filter(function (n) { return n && n !== "You" })
  var everyone = ["You"].concat(people)
  var ticks = {}
  ;((detail && detail.items) || []).forEach(function (d) { ticks[d.line] = d })
  var paidP = Math.round((Number(paid) || 0) * 100)
  var c = {}
  everyone.forEach(function (n) { c[n] = 0 })
  var lineSum = 0, unassigned = 0, lineErrors = {}, sharing = {}
  ;(items || []).forEach(function (it) {
    var A = Math.round(Math.max(0, Number(it.amount) || 0) * 100)
    lineSum += A
    var t = ticks[it.line]
    var who = ((t && t.people) || []).filter(function (n) { return c[n] !== undefined })
    if (!who.length) { unassigned++; c.You += A; return }
    var mode = (t && t.mode) || (t && t.percents ? "percent" : "even")
    var vals = (t && (t.values || t.percents)) || {}
    if (mode === "amount") {
      var given = 0
      who.forEach(function (n) { var v = Math.round(Math.max(0, Number(vals[n]) || 0) * 100); c[n] += v; given += v; sharing[n] = true })
      // a gap of up to ₹0.10 is rounding (Cashew gives 11 people ₹14.55 of a ₹160 line): mine, not an error
      if (given !== A) { c.You += A - given; if (Math.abs(A - given) > 10) lineErrors[it.line] = (A - given) / 100 }
      return
    }
    var w = {}, total = 0
    who.forEach(function (n) { w[n] = mode === "even" ? 1 : Math.max(0, Number(vals[n]) || 0); total += w[n] })
    if (total <= 0) { unassigned++; c.You += A; return }
    who.forEach(function (n) { if (w[n] > 0) { c[n] += A * w[n] / total; sharing[n] = true } })
  })
  // tax, charges, discount: the same part for everyone on the bill
  var extras = paidP - lineSum
  var on = everyone.filter(function (n) { return sharing[n] })
  if (!on.length) on = ["You"]
  var each = extras / on.length
  on.forEach(function (n) { c[n] += each })
  var computed = {}
  everyone.forEach(function (n) { computed[n] = Math.round(c[n]) / 100 })
  // overrides: fixed amounts; the rest spread over the others in proportion to what they had
  var ov = (detail && detail.overrides) || {}
  var fixed = {}, fixedSum = 0
  people.forEach(function (n) {
    if (ov[n] !== undefined && ov[n] !== null && ov[n] !== "") { fixed[n] = Math.round((Number(ov[n]) || 0) * 100); fixedSum += fixed[n] }
  })
  var free = everyone.filter(function (n) { return fixed[n] === undefined })
  var rest = paidP - fixedSum
  var freeSum = 0
  free.forEach(function (n) { freeSum += Math.max(0, c[n]) })
  var final = {}
  everyone.forEach(function (n) {
    if (fixed[n] !== undefined) final[n] = fixed[n]
    else final[n] = freeSum > 0 ? Math.max(0, c[n]) * rest / freeSum : (n === "You" ? rest : 0)
  })
  var shares = {}, others = 0
  people.forEach(function (n) { var v = Math.round(final[n]); shares[n] = v / 100; others += v })
  var mine = paidP - others
  return {
    shares: shares, mine: mine / 100, computed: computed, unassigned: unassigned,
    extras: extras / 100, extraEach: Math.round(each) / 100, sharing: on,
    lineErrors: lineErrors, total: (mine + others) / 100,
    // when every other person has a fixed amount (an imported split), the lines only explain it: a line
    // that does not add up changes no amount, so it is shown but never blocks saving
    allFixed: people.length > 0 && people.every(function (n) { return fixed[n] !== undefined }),
    ok: rest >= 0 && mine >= 0 && (Object.keys(lineErrors).length === 0
      || (people.length > 0 && people.every(function (n) { return fixed[n] !== undefined })))
  }
}

// Who paid what of ONE bill line in a saved split (txn.split.detail): [{name, amount, pct}] in the
// line's own rupees (tax and charges not included), largest first. "You" is me. [] when the split does
// not cover the line. Same rules as splitShares (even, percent, shares, amount).
export function lineShares(detail, line, amount) {
  var t = detail ? (detail.items || []).find(function (x) { return x.line === line }) : null
  var who = t ? (t.people || []) : []
  if (!who.length) return []
  var A = Math.max(0, Number(amount) || 0)
  var mode = t.mode || (t.percents ? "percent" : "even")
  var vals = t.values || t.percents || {}
  var out = []
  if (mode === "amount") {
    who.forEach(function (n) { out.push({ name: n, amount: Math.max(0, Number(vals[n]) || 0) }) })
  } else {
    var w = {}, total = 0
    who.forEach(function (n) { w[n] = mode === "even" ? 1 : Math.max(0, Number(vals[n]) || 0); total += w[n] })
    if (total <= 0) return []
    who.forEach(function (n) { if (w[n] > 0) out.push({ name: n, amount: A * w[n] / total }) })
  }
  var sum = out.reduce(function (s, x) { return s + x.amount }, 0) || 1
  return out.map(function (x) { return { name: x.name, amount: Math.round(x.amount * 100) / 100, pct: Math.round(x.amount * 1000 / sum) / 10 } })
    .sort(function (a, b) { return b.amount - a.amount })
}

// ---- import a split exported from Cashew's Bill Splitter (its "Summary" text). Two forms:
//   old:  Total  •  ₹3,247            new:  **Total**  •  ₹1,230
//         Meera  •  ₹312.91                  - - -
//         Pepsi 750ml: ₹14.55 / ₹160         **Meera**  •  ₹312.91
//                                            Pepsi 750ml: ₹14.55 / ₹160     (share / the line's full price)
//                                            Fries: ₹123.81                  (the whole line is theirs)
//                                            CGST@2.5 2.5%: ₹4.88 / ₹29.29   (tax: kind "tax")
//                                            Round off: ₹0 / -₹0.01
// Returns {total, people: [{name, total, items: [{name, share, of, kind}]}]}, or null when it is not that text.
export function parseCashewSplit(text) {
  var num = function (s) {
    var t = String(s || "").replace(/[,\s₹]/g, "")
    var neg = t.indexOf("-") !== -1
    var n = Number(t.replace(/-/g, ""))
    return isFinite(n) ? (neg ? -n : n) : null
  }
  var amt = "(-?\\s*₹?\\s*-?[\\d,]+(?:\\.\\d+)?)"
  var head = new RegExp("^(.+?)\\s*[•·]\\s*" + amt + "\\s*$")
  var item = new RegExp("^(.+?)\\s*:\\s*" + amt + "(?:\\s*\\/\\s*" + amt + ")?\\s*$")
  var out = { total: null, people: [] }, cur = null
  String(text || "").split(/\r?\n/).forEach(function (raw) {
    // bold or italic marks (**name**), and odd spaces, are only how Cashew shows the text
    var line = raw.replace(/ /g, " ").replace(/\*\*|__/g, "").replace(/^\*+|\*+$/g, "").trim()
    if (!line || /^summary$/i.test(line)) return
    if (/^[-–—\s]+$/.test(line)) { cur = null; return }
    var h = head.exec(line)
    if (h) {
      var nm = h[1].replace(/\*/g, "").trim()
      if (/^total$/i.test(nm)) { out.total = num(h[2]); cur = null; return }
      cur = { name: nm, total: num(h[2]), items: [] }
      out.people.push(cur)
      return
    }
    var m = item.exec(line)
    if (m && cur) {
      var name = m[1].trim()
      cur.items.push({ name: name, share: num(m[2]), of: m[3] ? num(m[3]) : num(m[2]), kind: isTaxName(name) ? "tax" : "item" })
    }
  })
  return out.people.length ? out : null
}

// A tax or charge line of a bill, not a dish: CGST@2.5 2.5%, SGST, IGST, cess, VAT, service charge,
// packing, delivery, round off, tip.
export function isTaxName(name) {
  var k = String(name || "").toLowerCase().replace(/@?\s*\d+(\.\d+)?\s*%?/g, " ").replace(/[^a-z ]+/g, " ").trim()
  return /^(c|s|i|u)?gst\b|^vat\b|^cess\b|^tax(es)?\b|^service( charge| tax)?\b|^round ?off\b|^packing\b|^packaging\b|^delivery\b|^tip\b|^platform fee\b/.test(k)
}

// Same item, different spelling ("Creamy Afghani Mandi (Spl) (Half)" on both sides, any case or spacing).
export function splitItemKey(name) {
  return String(name || "").toLowerCase().replace(/[^a-z0-9]+/g, " ").trim()
}

// Two words that differ by at most `max` letters (one added, dropped or changed).
function nearWord(a, b, max) {
  if (a === b) return true
  if (Math.abs(a.length - b.length) > max) return false
  var prev = [], cur
  for (var j = 0; j <= b.length; j++) prev.push(j)
  for (var i = 1; i <= a.length; i++) {
    cur = [i]
    for (var k = 1; k <= b.length; k++) cur.push(Math.min(prev[k] + 1, cur[k - 1] + 1, prev[k - 1] + (a[i - 1] === b[k - 1] ? 0 : 1)))
    prev = cur
  }
  return prev[b.length] <= max
}

// How well an imported item name fits a bill line: 1 = every word matches (a word of 5+ letters may
// differ by one letter: "Bolloywood" ~ "Bollywood"), else 0. Size words (large, small, half, full, regular)
// must be the same on both sides.
export function itemNameFits(a, b) {
  var wa = splitItemKey(a).split(" ").filter(Boolean), wb = splitItemKey(b).split(" ").filter(Boolean)
  if (!wa.length || wa.length !== wb.length) return 0
  var sizes = /^(large|small|medium|half|full|regular|mini|big|qtr|quarter)$/
  for (var i = 0; i < wa.length; i++) {
    if (wa[i] === wb[i]) continue
    if (sizes.test(wa[i]) || sizes.test(wb[i])) return 0
    if (wa[i].length < 5 || !nearWord(wa[i], wb[i], 1)) return 0
  }
  return 1
}

// The bill splitter's state from an imported Cashew split: `lines` are the bill's lines ({line,
// description, amount}), `me` the imported name that is me ("" = none of them). Every other person
// keeps exactly their total (overrides), so the split matches Cashew to the paisa; the lines that match
// an imported item get its people with their ₹ shares. Lines nobody claims stay mine. Tax and charge
// lines are never matched to bill lines (the totals already hold them).
// An item matches a line by its name, else by a near spelling, else by its full price when only one
// line costs that much. Returns {people, overrides, items: [{line, people, mode, values}], matched,
// unmatched: [item names], fuzzy: {line: imported name}}.
export function cashewSplitToDetail(parsed, lines, me) {
  var who = function (n) { return n === me ? "You" : n }
  var people = parsed.people.filter(function (p) { return p.name !== me }).map(function (p) { return p.name })
  var overrides = {}
  parsed.people.forEach(function (p) { if (p.name !== me) overrides[p.name] = p.total })
  var byKey = {}, names = {}, fullOf = {}
  parsed.people.forEach(function (p) {
    p.items.forEach(function (it) {
      if (it.kind === "tax" || isTaxName(it.name)) return
      var k = splitItemKey(it.name)
      ;(byKey[k] = byKey[k] || []).push({ person: who(p.name), share: it.share })
      names[k] = it.name
      if (it.of != null) fullOf[k] = it.of
    })
  })
  var keys = Object.keys(byKey)
  var bill = (lines || []).filter(function (l) { return !isTaxName(l.description) })
  var used = {}, lineKey = {}, fuzzy = {}
  // 1. same name
  bill.forEach(function (l) { var k = splitItemKey(l.description); if (byKey[k] && !used[k]) { lineKey[l.line] = k; used[k] = true } })
  // 2. near spelling
  bill.forEach(function (l) {
    if (lineKey[l.line]) return
    var hits = keys.filter(function (k) { return !used[k] && itemNameFits(names[k], l.description) })
    if (hits.length === 1) { lineKey[l.line] = hits[0]; used[hits[0]] = true; fuzzy[l.line] = names[hits[0]] }
  })
  // 3. the full price, when only one line and one item have it
  keys.forEach(function (k) {
    if (used[k] || fullOf[k] == null) return
    var free = bill.filter(function (l) { return !lineKey[l.line] && Math.abs(Number(l.amount) - fullOf[k]) < 0.01 })
    var same = keys.filter(function (x) { return !used[x] && fullOf[x] != null && Math.abs(fullOf[x] - fullOf[k]) < 0.01 })
    if (free.length === 1 && same.length === 1) { lineKey[free[0].line] = k; used[k] = true; fuzzy[free[0].line] = names[k] }
  })
  var matched = 0
  var items = (lines || []).map(function (l) {
    var k = lineKey[l.line]
    if (!k) return { line: l.line, people: ["You"], mode: "even", values: {} }
    matched++
    var values = {}
    byKey[k].forEach(function (g) { values[g.person] = Math.round(((values[g.person] || 0) + g.share) * 100) / 100 })
    return { line: l.line, people: Object.keys(values), mode: "amount", values: values }
  })
  var unmatched = keys.filter(function (k) { return !used[k] }).map(function (k) { return names[k] })
  return { people: people, overrides: overrides, items: items, matched: matched, unmatched: unmatched, fuzzy: fuzzy }
}

// The person in `people` (names) that a short imported name means: the same name (any case), else the
// one with a word equal to it, else one with a word that differs by at most one letter (Arjuun ~ ARJUN).
// "" when nothing fits or two fit equally (no guessing between two).
export function matchPersonName(name, people) {
  var n = String(name || "").trim().toLowerCase()
  if (!n) return ""
  var list = (people || []).map(function (p) { return String(p) })
  var exact = list.filter(function (p) { return p.toLowerCase() === n })
  if (exact.length === 1) return exact[0]
  var squash = function (s) { return s.toLowerCase().replace(/[^a-z0-9]+/g, "") }
  var same = list.filter(function (p) { return squash(p) === squash(n) })     // "Vivek AR" = "VIVEK A R"
  if (same.length === 1) return same[0]
  var words = function (p) { return p.toLowerCase().split(/[^a-z0-9]+/).filter(function (w) { return w }) }
  var word = list.filter(function (p) { return words(p).indexOf(n) >= 0 })
  if (word.length === 1) return word[0]
  if (word.length > 1) return ""
  var near = function (a, b) {
    if (Math.abs(a.length - b.length) > 1 || a.length < 4) return false
    var i = 0, j = 0, diff = 0
    while (i < a.length && j < b.length) {
      if (a[i] === b[j]) { i++; j++; continue }
      if (++diff > 1) return false
      if (a.length > b.length) i++; else if (b.length > a.length) j++; else { i++; j++ }
    }
    return diff + (a.length - i) + (b.length - j) <= 1
  }
  var close = list.filter(function (p) { return words(p).some(function (w) { return near(w, n) }) })
  return close.length === 1 ? close[0] : ""
}

// ---- the splitter's number fields: one value changed, the rest of the line follows.
// A tick is one bill line's split: {people, mode, values, locked}. `locked` = the people whose value
// was set by hand on this line, last set last; the others move so the line still adds up.

// What a line's values must add up to: 100 for percent, the line's rupees for amount, else none.
export function lineTarget(tick, amount) {
  var mode = (tick && tick.mode) || "even"
  return mode === "percent" ? 100 : mode === "amount" ? Math.round(Math.max(0, Number(amount) || 0) * 100) / 100 : null
}

// What is still not given on a percent or amount line (negative: given too much), in the line's
// units (% or rupees). 0 for even and shares, which always add up.
export function lineRest(tick, amount) {
  var target = lineTarget(tick, amount)
  if (target === null) return 0
  var vals = tick.values || {}, given = 0
  ;(tick.people || []).forEach(function (n) { given += Math.round((Number(vals[n]) || 0) * 100) })
  return (Math.round(target * 100) - given) / 100
}

// `amountPaise` spread over `names` in proportion to `weights` (evenly when they are all 0), in paise;
// the last one takes the rounding rest, so the parts always add up to amountPaise exactly.
function spreadPaise(amountPaise, names, weights) {
  var out = {}, sum = 0, given = 0
  names.forEach(function (n) { sum += Math.max(0, Number(weights[n]) || 0) })
  names.forEach(function (n, i) {
    var p = i === names.length - 1 ? amountPaise - given
      : Math.round(amountPaise * (sum > 0 ? Math.max(0, Number(weights[n]) || 0) / sum : 1 / names.length))
    out[n] = p
    given += p
  })
  return out
}

// One person's value set (a stepper step or a typed number); the line keeps adding up.
// even: becomes shares (everyone 1), then the step applies. shares: only that value (shares are
// ratios). percent / amount: the value is kept between 0 and the line's total, and the difference
// comes from the other people on the line who were not set by hand, in proportion to what they
// have; when every other one was set by hand, from all of them. Returns a new tick.
export function balanceLine(tick, amount, name, value) {
  var who = ((tick && tick.people) || []).slice()
  if (who.indexOf(name) < 0) return tick
  var mode = (tick && tick.mode) || "even"
  var vals = Object.assign({}, (tick && tick.values) || {})
  var locked = ((tick && tick.locked) || []).filter(function (n) { return n !== name && who.indexOf(n) >= 0 })
  if (mode === "even") {
    mode = "shares"
    vals = {}
    who.forEach(function (n) { vals[n] = 1 })
  }
  var v = Math.max(0, Number(value) || 0)
  var target = lineTarget({ mode: mode }, amount)
  if (target === null) {
    vals[name] = Math.round(v * 100) / 100
    return { people: who, mode: mode, values: vals, locked: locked.concat([name]) }
  }
  var T = Math.round(target * 100)
  var mine = Math.min(Math.round(v * 100), T)
  vals[name] = mine / 100
  var others = who.filter(function (n) { return n !== name })
  if (others.length) {
    var pool = others.filter(function (n) { return locked.indexOf(n) < 0 })
    var fixed = 0
    others.forEach(function (n) { if (pool.indexOf(n) < 0) fixed += Math.round((Number(vals[n]) || 0) * 100) })
    if (!pool.length || T - mine - fixed < 0) { pool = others; fixed = 0 }
    var parts = spreadPaise(T - mine - fixed, pool, vals)
    pool.forEach(function (n) { vals[n] = parts[n] / 100 })
  }
  return { people: who, mode: mode, values: vals, locked: locked.concat([name]) }
}

// A line's own value back to "follows the others" (no longer set by hand). Values do not change.
export function unlockLine(tick, name) {
  return Object.assign({}, tick, { locked: ((tick && tick.locked) || []).filter(function (n) { return n !== name }) })
}

// A new mode for a line that keeps what each person has: percent and amount are worked out from
// each one's rupees now; shares start at 1 each from even, else from the rupees; even clears values.
export function convertLine(tick, amount, mode) {
  var who = ((tick && tick.people) || []).slice()
  var A = Math.max(0, Number(amount) || 0)
  if (mode === "even" || !who.length) return { people: who, mode: mode, values: {}, locked: [] }
  var rupees = {}
  lineShares({ items: [Object.assign({}, tick, { line: 0 })] }, 0, A).forEach(function (x) { rupees[x.name] = x.amount })
  if (!Object.keys(rupees).length) who.forEach(function (n) { rupees[n] = A / who.length })
  var vals = {}
  if (mode === "shares") {
    var even = (tick.mode || "even") === "even"
    var least = Infinity
    who.forEach(function (n) { if ((rupees[n] || 0) > 0) least = Math.min(least, rupees[n]) })
    who.forEach(function (n) { vals[n] = even || least === Infinity ? 1 : Math.round((rupees[n] || 0) / least * 100) / 100 })
  } else {
    var T = mode === "percent" ? 10000 : Math.round(A * 100)
    var parts = spreadPaise(T, who, rupees)
    who.forEach(function (n) { vals[n] = parts[n] / 100 })
  }
  return { people: who, mode: mode, values: vals, locked: [] }
}

// Distinct colours for the people of one split: by their place in the split (me first), from 16 hues that
// are easy to tell apart on a dark background. A name not in `order` falls back to personColor.
export function splitColor(name, order) {
  var i = (order || []).indexOf(name)
  return i >= 0 ? SPLIT_PALETTE[i % SPLIT_PALETTE.length] : personColor(name)
}
