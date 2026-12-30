// The bill splitter's maths, the same code as the widget's Model.js (home.transactions), so the
// widget and pennywise compute every split, share and import to the paisa alike. Copied as is:
// change both together (tests: split/maths.test.ts and the widget's tests/test_split_shares_js.py).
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

// "Aadesh K" -> "AK", "riya" -> "R".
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
  items = clubItems(items, detail)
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
      // a gap of up to ₹0.10 is rounding (Cashew gives 11 people ₹15.45 of a ₹170 line): mine, not an error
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
  // extras can follow each person's share of the items instead of being equal: detail.extras = {mode: "percent"}
  // (a person who has 30% of the item total pays 30% of the tax, charges and discount)
  var exMode = (detail && detail.extras && detail.extras.mode) === "percent" ? "percent" : "equal"
  // a discount bigger than somebody's items goes by the prices, as on the server (itemize_equal)
  if (exMode === "equal" && on.some(function (n) { return c[n] + each < 0 })) exMode = "percent"
  var exPct = {}, exErr = false, extraOf = {}
  if (exMode === "percent") {
    var itemsP = 0
    everyone.forEach(function (n) { itemsP += Math.max(0, c[n]) })
    if (itemsP <= 0) { exMode = "equal"; on.forEach(function (n) { c[n] += each; extraOf[n] = each }) }
    else {
      everyone.forEach(function (n) { exPct[n] = Math.round(Math.max(0, c[n]) / itemsP * 1000) / 10 })
      var base = {}
      everyone.forEach(function (n) { base[n] = Math.max(0, c[n]) })
      everyone.forEach(function (n) { extraOf[n] = extras * base[n] / itemsP })
      everyone.forEach(function (n) { c[n] += extraOf[n] })
      on = everyone.filter(function (n) { return base[n] > 0 })
      if (!on.length) on = ["You"]
    }
    each = 0
  } else {
    on.forEach(function (n) { c[n] += each; extraOf[n] = each })
  }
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
  // I am not in this split (no line, no extra, no typed total): I carry nothing. The paise the rounding
  // leaves over go to the largest other share, so the others add up to the payment and mine is exactly 0.
  var youOut = unassigned === 0 && !sharing.You && !(on.indexOf("You") >= 0 && people.length === 0)
    && !(ov.You !== undefined && ov.You !== null && ov.You !== "") && people.length > 0
  if (youOut && paidP - others !== 0) {
    var big = null
    people.forEach(function (n) { if (big === null || shares[n] >= shares[big]) big = n })
    if (big !== null) { var d = paidP - others; shares[big] = Math.round(shares[big] * 100 + d) / 100; others += d }
  }
  var mine = paidP - others
  return {
    shares: shares, mine: mine / 100, computed: computed, unassigned: unassigned,
    extras: extras / 100, extraEach: Math.round(each) / 100, sharing: on,
    youOut: youOut, extrasMode: exMode, extrasPct: exPct, extrasError: exErr,
    extraOf: (function () { var o = {}; everyone.forEach(function (n) { o[n] = Math.round(extraOf[n] || 0) / 100 }); return o })(),
    lineErrors: lineErrors, total: (mine + others) / 100,
    // when every other person has a fixed amount (an imported split), the lines only explain it: a line
    // that does not add up changes no amount, so it is shown but never blocks saving
    allFixed: people.length > 0 && people.every(function (n) { return fixed[n] !== undefined }),
    ok: !exErr && rest >= 0 && mine >= 0 && (Object.keys(lineErrors).length === 0
      || (people.length > 0 && people.every(function (n) { return fixed[n] !== undefined })))
  }
}

// Who paid what of ONE bill line in a saved split (txn.split.detail): [{name, amount, pct}] in the
// line's own rupees (tax and charges not included), largest first. "You" is me. [] when the split does
// not cover the line. Same rules as splitShares (even, percent, shares, amount).
export function lineShares(detail, line, amount) {
  var club = clubOf(detail, line)
  var key = club ? club.id : line
  var t = detail ? (detail.items || []).find(function (x) { return x.line === key }) : null
  var who = t ? (t.people || []) : []
  if (!who.length) return []
  var A = Math.max(0, Number(amount) || 0)
  var mode = t.mode || (t.percents ? "percent" : "even")
  var vals = t.values || t.percents || {}
  var out = []
  if (mode === "amount" && !club) {
    who.forEach(function (n) { out.push({ name: n, amount: Math.max(0, Number(vals[n]) || 0) }) })
  } else {
    // a line of a club gets the club's split in proportion (₹ values of the club are its weights)
    var w = {}, total = 0
    who.forEach(function (n) { w[n] = mode === "even" ? 1 : Math.max(0, Number(vals[n]) || 0); total += w[n] })
    if (total <= 0) return []
    who.forEach(function (n) { if (w[n] > 0) out.push({ name: n, amount: A * w[n] / total }) })
  }
  var sum = out.reduce(function (s, x) { return s + x.amount }, 0) || 1
  return out.map(function (x) { return { name: x.name, amount: Math.round(x.amount * 100) / 100, pct: Math.round(x.amount * 1000 / sum) / 10 } })
    .sort(function (a, b) { return b.amount - a.amount })
}

// ---- clubs: bill lines put together and split as one (half + quarter mandi shared by three).
// detail.clubs = [{id: "c1", name, lines: [line, ...]}]; the club's tick in detail.items has line = its id.

// The club a bill line is in (or null). A club id is its own club.
export function clubOf(detail, line) {
  var clubs = (detail && detail.clubs) || []
  for (var i = 0; i < clubs.length; i++) {
    var c = clubs[i]
    if (c && c.id && (c.id === line || (c.lines || []).indexOf(line) >= 0)) return c
  }
  return null
}

// The items with each club's lines replaced by one line at the first member's place: {line: club id,
// amount: their sum, club, members: [lines]}. No clubs: the items as they are.
export function clubItems(items, detail) {
  var clubs = ((detail && detail.clubs) || []).filter(function (c) { return c && c.id && (c.lines || []).length })
  if (!clubs.length) return items || []
  var of = {}
  clubs.forEach(function (c) { c.lines.forEach(function (l) { if (of[l] === undefined) of[l] = c }) })
  var out = [], at = {}
  ;(items || []).forEach(function (it) {
    var c = of[it.line]
    if (!c) { out.push(it); return }
    if (at[c.id] === undefined) { at[c.id] = out.length; out.push({ line: c.id, amount: 0, paise: 0, club: c, members: [] }) }
    var v = out[at[c.id]]
    v.paise += Math.round(Math.max(0, Number(it.amount) || 0) * 100)
    v.amount = v.paise / 100
    v.members.push(it.line)
  })
  return out
}

// One person's part of a split, line by line (the bill splitter's maths, for showing it).
// `extraLines`: [{label, amount}] the bill's tax, discount (negative), charges and round off; the
// person's equal part of the extras is shown spread over them (one "Tax & charges" row when they do
// not add up to the extras). Returns {lines: [{line, members, amount, of}], extras: [{label, amount}],
// extraEach, adjust (a typed total or rounding: final minus lines and extras), total}. "You" is me.
export function splitBreakdown(items, detail, paid, name, extraLines) {
  var r = splitShares(items, detail, paid)
  var lines = [], sumP = 0
  clubItems(items, detail).forEach(function (it) {
    var parts = lineShares(detail, it.line, it.amount)
    var a = 0
    if (!parts.length) { if (name === "You") a = Number(it.amount) || 0 }
    else parts.forEach(function (p) { if (p.name === name) a = p.amount })
    if (a > 0) { lines.push({ line: it.line, members: it.members || null, amount: a, of: Number(it.amount) || 0 }); sumP += Math.round(a * 100) }
  })
  var eachP = Math.round(((r.extraOf || {})[name] || 0) * 100)
  var extras = []
  var xs = (extraLines || []).filter(function (x) { return x && Math.round((Number(x.amount) || 0) * 100) !== 0 })
  var xsP = 0
  xs.forEach(function (x) { xsP += Math.round(Number(x.amount) * 100) })
  if (eachP !== 0) {
    if (xs.length && Math.abs(xsP - Math.round(r.extras * 100)) <= 5) {
      var given = 0
      xs.forEach(function (x, i) {
        var p = i === xs.length - 1 ? eachP - given : Math.round(eachP * Math.round(Number(x.amount) * 100) / xsP)
        given += p
        extras.push({ label: x.label, amount: p / 100 })
      })
    } else extras.push({ label: "Tax & charges", amount: eachP / 100 })
  }
  var totalP = Math.round((name === "You" ? r.mine : (r.shares[name] || 0)) * 100)
  var adjP = totalP - sumP - eachP
  // a few paise of rounding (the total is worked out over everyone) go into the last extra row; only a
  // typed total, or a bigger gap, is shown as its own row
  var typed = ((detail && detail.overrides) || {})[name]
  if (adjP !== 0 && Math.abs(adjP) < 5 && (typed === undefined || typed === null || typed === "") && extras.length) {
    var last = extras[extras.length - 1]
    last.amount = Math.round(last.amount * 100 + adjP) / 100
    adjP = 0
  }
  return { lines: lines, extras: extras, extraEach: eachP / 100, adjust: adjP / 100, total: totalP / 100 }
}

// ---- import a split exported from Cashew's Bill Splitter (its "Summary" text)
//   Total  •  ₹3,420
//   Meera  •  ₹305.64
//   Pepsi 750ml: ₹15.45 / ₹170          (this person's share / the line's full price)
// Returns {total, people: [{name, total, items: [{name, share, of}]}]}, or null when it is not that text.
export function parseCashewSplit(text) {
  var num = function (s) { var n = Number(String(s || "").replace(/[,\s₹]/g, "")); return isFinite(n) ? n : null }
  var head = /^(.+?)\s*[•·]\s*₹?\s*([\d,]+(?:\.\d+)?)\s*$/
  var item = /^(.+?)\s*:\s*₹?\s*([\d,]+(?:\.\d+)?)(?:\s*\/\s*₹?\s*([\d,]+(?:\.\d+)?))?\s*$/
  var out = { total: null, people: [] }, cur = null
  String(text || "").split(/\r?\n/).forEach(function (raw) {
    var line = raw.trim()
    if (!line || /^summary$/i.test(line) || /^[-\s]+$/.test(line)) { if (/^[-\s]+$/.test(line) && line) cur = null; return }
    var h = head.exec(line)
    if (h) {
      if (/^total$/i.test(h[1].trim())) { out.total = num(h[2]); cur = null; return }
      cur = { name: h[1].trim(), total: num(h[2]), items: [] }
      out.people.push(cur)
      return
    }
    var m = item.exec(line)
    if (m && cur) cur.items.push({ name: m[1].trim(), share: num(m[2]), of: m[3] ? num(m[3]) : num(m[2]) })
  })
  return out.people.length ? out : null
}

// Same item, different spelling ("Simple Arabian Mandi (Spl) (Half)" on both sides, any case or spacing).
export function splitItemKey(name) {
  return String(name || "").toLowerCase().replace(/[^a-z0-9]+/g, " ").trim()
}

// The bill splitter's state from an imported Cashew split: `lines` are the bill's lines ({line,
// description, amount}), `me` the imported name that is me ("" = none of them). Every other person
// keeps exactly their total (overrides), so the split matches Cashew to the paisa; the lines that match
// an imported item get its people with their ₹ shares. Lines nobody claims stay mine.
// Returns {people, overrides, items: [{line, people, mode, values}], matched, unmatched: [item names]}.
export function cashewSplitToDetail(parsed, lines, me) {
  var who = function (n) { return n === me ? "You" : n }
  var people = parsed.people.filter(function (p) { return p.name !== me }).map(function (p) { return p.name })
  var overrides = {}
  parsed.people.forEach(function (p) { if (p.name !== me) overrides[p.name] = p.total })
  var byKey = {}
  parsed.people.forEach(function (p) {
    p.items.forEach(function (it) {
      var k = splitItemKey(it.name)
      ;(byKey[k] = byKey[k] || []).push({ person: who(p.name), share: it.share })
    })
  })
  var used = {}, matched = 0
  var items = (lines || []).map(function (l) {
    var k = splitItemKey(l.description)
    var got = byKey[k] || []
    if (!got.length) return { line: l.line, people: ["You"], mode: "even", values: {} }
    used[k] = true
    matched++
    var values = {}
    got.forEach(function (g) { values[g.person] = Math.round(((values[g.person] || 0) + g.share) * 100) / 100 })
    return { line: l.line, people: Object.keys(values), mode: "amount", values: values }
  })
  var unmatched = Object.keys(byKey).filter(function (k) { return !used[k] && !/^(c|s|i)gst|tax|service|round/.test(k) })
  return { people: people, overrides: overrides, items: items, matched: matched, unmatched: unmatched }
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

// Distinct colours for the people of one split: by their place in the split (me first), from 16 hues that
// are easy to tell apart on a dark background. A name not in `order` falls back to personColor.
export function splitColor(name, order) {
  var i = (order || []).indexOf(name)
  return i >= 0 ? SPLIT_PALETTE[i % SPLIT_PALETTE.length] : personColor(name)
}
