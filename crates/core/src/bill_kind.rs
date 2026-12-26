//! What a bill photo is, and the rules of each kind that is not a shop bill:
//! which payment it belongs to, and which of its figures agree.
//!
//! A wrong link is worse than none, so every pick here says whether it is
//! sure. One that is not is only suggested.

use crate::bill::{MAX_DAYS, Txn, tokens};
use crate::calendar::Date;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bill,
    Movie,
    Upi,
    Train,
    Salary,
    Petrol,
}

impl Kind {
    pub const ALL: [&'static str; 6] = ["bill", "movie", "upi", "train", "salary", "petrol"];

    /// Bills read before there were kinds are shop bills.
    pub fn of(s: Option<&str>) -> Kind {
        match s {
            Some("movie") => Kind::Movie,
            Some("upi") => Kind::Upi,
            Some("train") => Kind::Train,
            Some("salary") => Kind::Salary,
            Some("petrol") => Kind::Petrol,
            _ => Kind::Bill,
        }
    }
}

/// A payment and whether it is certainly the one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub txn_id: String,
    pub sure: bool,
}

fn pick(t: &Txn, sure: bool) -> Option<Pick> {
    Some(Pick {
        txn_id: t.id.clone(),
        sure,
    })
}

/// The most days a ticket is booked before the day it is for (railways: 120, then 60).
pub const BOOK_AHEAD: i64 = 120;

/// The payment of a UPI screen: the bank text holds its 12-digit id and the
/// amount is the same. Without that proof the payment of that amount on the
/// nearest day is sure, unless its bank text has another id: then it is suggested.
pub fn upi(
    total_minor: i64,
    day: Option<Date>,
    reference: Option<&str>,
    txns: &[Txn],
) -> Option<Pick> {
    let same: Vec<&Txn> = txns
        .iter()
        .filter(|t| t.amount_minor == -total_minor)
        .collect();
    if let Some(r) = reference
        && let Some(t) = same.iter().find(|t| t.words.contains(r))
    {
        return pick(t, true);
    }
    let day = day?;
    let near = crate::bill::nearest_exact(total_minor, day, 1, same.into_iter())?;
    let other_id = near
        .words
        .split(|c: char| !c.is_ascii_digit())
        .any(|w| w.len() == 12);
    pick(near, reference.is_none() || !other_id)
}

/// Words a ticket seller's payment has in the bank text.
const RAIL: &[&str] = &["IRCTC", "RAIL", "RAILWAY", "RAILWAYS", "UTS", "UTSONMOBILE"];
const CINEMA: &[&str] = &[
    "BOOKMYSHOW",
    "BIGTREE",
    "PVR",
    "INOX",
    "CINEPOLIS",
    "CINEMA",
    "CINEMAS",
    "THEATRE",
    "MULTIPLEX",
];

/// The payment of a ticket for `travel` (the day of the journey or the show),
/// bought up to [`BOOK_AHEAD`] days before. Exact amount only. Sure when it is
/// the only one and the bank text names the seller.
pub fn ticket(
    kind: Kind,
    total_minor: i64,
    travel: Date,
    merchant: Option<&str>,
    txns: &[Txn],
) -> Option<Pick> {
    let sellers = if kind == Kind::Train { RAIL } else { CINEMA };
    let named = |t: &Txn| {
        let up = t.words.to_uppercase();
        let shop = merchant.map(tokens).unwrap_or_default();
        sellers.iter().any(|w| up.contains(w))
            || tokens(&t.words).intersection(&shop).next().is_some()
    };
    let hits: Vec<&Txn> = txns
        .iter()
        .filter(|t| {
            t.amount_minor == -total_minor && (-1..=BOOK_AHEAD).contains(&t.day.days_until(travel))
        })
        .collect();
    let by_name: Vec<&&Txn> = hits.iter().filter(|t| named(t)).collect();
    match (by_name.as_slice(), hits.as_slice()) {
        ([one], _) => pick(one, true),
        ([], [one]) => pick(one, false),
        // Two of the same price: the one nearest before the day, as a suggestion.
        ([], many) | (_, many) => many
            .iter()
            .min_by_key(|t| t.day.days_until(travel).abs())
            .and_then(|t| pick(t, false)),
    }
}

/// The days a salary for `month` ("2026-03") can arrive: from the 20th of the
/// month to the 15th of the next.
pub fn salary_days(month: &str) -> Option<(Date, Date)> {
    let first = Date::parse(&format!("{month}-01"))?;
    let next = first.add_days(32)?.to_string();
    Some((
        first.add_days(19)?,
        Date::parse(&format!("{}-15", next.get(..7)?))?,
    ))
}

/// The credit of a salary slip: money in, exactly the net pay.
pub fn salary(net_minor: i64, days: (Date, Date), txns: &[Txn]) -> Option<Pick> {
    let hits: Vec<&Txn> = txns
        .iter()
        .filter(|t| t.amount_minor == net_minor && t.day >= days.0 && t.day <= days.1)
        .collect();
    match hits.as_slice() {
        [] => None,
        [one] => pick(one, true),
        [first, ..] => pick(first, false),
    }
}

/// Minutes since midnight of "HH:MM".
pub fn minutes(t: &str) -> Option<i64> {
    let (h, m) = t.split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.get(..2).unwrap_or(m).parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

/// The petrol payment of a dashboard photo: that day's fuel payments with the
/// minute each was made, if known. One is sure. Of several, the nearest in time
/// is, when every time is known and no other is as near; else the user is asked.
pub fn petrol(photo: Option<i64>, fuel: &[(String, Option<i64>)]) -> Option<Pick> {
    let sure = |id: &String, sure| {
        Some(Pick {
            txn_id: id.clone(),
            sure,
        })
    };
    match fuel {
        [] => None,
        [(id, _)] => sure(id, true),
        many => {
            let Some(at) = photo else {
                return sure(&many[0].0, false);
            };
            let mut near: Vec<(i64, &String)> = many
                .iter()
                .filter_map(|(id, t)| t.map(|t| ((t - at).abs(), id)))
                .collect();
            near.sort();
            match near.as_slice() {
                [] => sure(&many[0].0, false),
                [(_, id)] => sure(id, false),
                [(a, id), (b, _), ..] => sure(id, near.len() == many.len() && a < b),
            }
        }
    }
}

/// One sum on a paper, and whether its parts reach it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub what: &'static str,
    pub got_minor: i64,
    pub says_minor: i64,
    pub ok: bool,
}

/// The sums of a salary slip that can be checked. A rupee off is rounding.
pub fn salary_checks(
    earnings: &[i64],
    deductions: &[i64],
    gross: Option<i64>,
    total_deductions: Option<i64>,
    net: Option<i64>,
) -> Vec<Check> {
    let mut out = Vec::new();
    let mut add = |what, got: i64, says: i64| {
        out.push(Check {
            what,
            got_minor: got,
            says_minor: says,
            ok: (got - says).abs() <= 100,
        });
    };
    if let (Some(g), false) = (gross, earnings.is_empty()) {
        add("earnings", earnings.iter().sum(), g);
    }
    if let (Some(d), false) = (total_deductions, deductions.is_empty()) {
        add("deductions", deductions.iter().sum(), d);
    }
    if let (Some(g), Some(n)) = (gross, net) {
        let d =
            total_deductions.or_else(|| (!deductions.is_empty()).then(|| deductions.iter().sum()));
        if let Some(d) = d {
            add("net", g - d, n);
        }
    }
    out
}

/// A dashboard at a fill, for [`since_last`].
#[derive(Debug, Clone, Copy)]
pub struct Fill {
    pub trip_tenths: Option<i64>,
    pub trip_sure: bool,
    pub odometer_km: Option<i64>,
}

/// What a kilometre of petrol costs, in paise: outside this a reading is wrong.
const PER_KM: std::ops::RangeInclusive<i64> = 50..=2_000;

/// Tenths of a km driven since the last fill, and paise per km, when that is
/// certain: from the odometer, else from the trip meter. A trip meter can have
/// been set to zero in between; only one of the two readings may make sense.
pub fn since_last(now: Fill, last: Fill, paid_minor: i64) -> Option<(i64, i64)> {
    let cost = |tenths: i64| (tenths > 0).then(|| (tenths, paid_minor * 10 / tenths));
    let fits = |x: &(i64, i64)| PER_KM.contains(&x.1);
    if let (Some(a), Some(b)) = (now.odometer_km, last.odometer_km) {
        return cost((a - b) * 10).filter(fits);
    }
    let (Some(a), Some(b)) = (now.trip_tenths, last.trip_tenths) else {
        return None;
    };
    if !now.trip_sure || !last.trip_sure {
        return None;
    }
    let ran_on = cost(a - b).filter(fits);
    let from_zero = cost(a).filter(fits);
    match (ran_on, from_zero) {
        (Some(x), None) | (None, Some(x)) => Some(x),
        _ => None,
    }
}

/// Tenths of a km for each litre, over the km since the last fill. Those km
/// used the petrol of that fill when the gauge stands at the same block again;
/// two gauges that differ say nothing. Outside 5 to 120 km a reading is wrong.
pub fn per_litre(
    km_tenths: i64,
    last_ml: i64,
    now_bars: Option<i64>,
    last_bars: Option<i64>,
) -> Option<i64> {
    if last_ml <= 0 || matches!((now_bars, last_bars), (Some(a), Some(b)) if a != b) {
        return None;
    }
    let out = km_tenths.checked_mul(1_000)? / last_ml;
    (50..=1_200).contains(&out).then_some(out)
}

/// Days a payment may be from the date a UPI screen or a train ticket prints.
pub const NEAR: i64 = MAX_DAYS;

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }
    fn t(id: &str, day: &str, amount: i64, words: &str) -> Txn {
        Txn {
            id: id.into(),
            day: d(day),
            amount_minor: amount,
            words: words.into(),
            card: false,
        }
    }
    fn got(p: Option<Pick>) -> Option<(String, bool)> {
        p.map(|p| (p.txn_id, p.sure))
    }
    fn is(id: &str, sure: bool) -> Option<(String, bool)> {
        Some((id.into(), sure))
    }

    #[test]
    fn upi_by_its_id() {
        let txns = [
            t("a", "2026-04-02", -24_000, "UPI/DR/000011112222/DEMO"),
            t("b", "2026-04-02", -24_000, "UPI/DR/000011113333/DEMO"),
            t("c", "2026-04-02", -9_900, "UPI/DR/000011114444/DEMO"),
        ];
        let day = Some(d("2026-04-02"));
        assert_eq!(
            got(upi(24_000, day, Some("000011113333"), &txns)),
            is("b", true)
        );
        // The right id with another amount is no proof.
        assert_eq!(upi(24_100, day, Some("000011113333"), &txns), None);
        assert_eq!(upi(24_000, day, None, &txns), None);
        assert_eq!(got(upi(9_900, day, None, &txns)), is("c", true));
        // An id the bank text does not have: only a suggestion.
        assert_eq!(
            got(upi(9_900, day, Some("999911112222"), &txns)),
            is("c", false)
        );
        assert_eq!(upi(9_900, None, None, &txns), None);
    }

    #[test]
    fn tickets_booked_before() {
        let show = d("2026-04-20");
        let a = t("a", "2026-03-01", -45_000, "UPI/DR/1/IRCTC");
        let b = t("b", "2026-04-18", -45_000, "UPI/DR/2/DEMO SHOP");
        assert_eq!(
            got(ticket(
                Kind::Train,
                45_000,
                show,
                None,
                &[a.clone(), b.clone()]
            )),
            is("a", true)
        );
        assert_eq!(
            got(ticket(
                Kind::Train,
                45_000,
                show,
                None,
                std::slice::from_ref(&b)
            )),
            is("b", false)
        );
        assert_eq!(
            got(ticket(
                Kind::Movie,
                45_000,
                show,
                None,
                &[a.clone(), b.clone()]
            )),
            is("b", false)
        );
        let late = t("l", "2026-04-25", -45_000, "IRCTC");
        let early = t("e", "2025-12-01", -45_000, "IRCTC");
        assert_eq!(
            ticket(Kind::Train, 45_000, show, None, &[late, early]),
            None
        );
        assert_eq!(ticket(Kind::Train, 45_100, show, None, &[a]), None);
    }

    #[test]
    fn salaries() {
        let days = salary_days("2026-12").unwrap();
        assert_eq!((days.0, days.1), (d("2026-12-20"), d("2027-01-15")));
        assert_eq!(salary_days("2026-13"), None);
        let a = t("a", "2026-12-31", 3_820_000, "NEFT DEMO WORKS");
        let b = t("b", "2027-01-10", 3_820_000, "NEFT DEMO WORKS");
        let out = t("o", "2026-12-31", -3_820_000, "RENT");
        assert_eq!(
            got(salary(3_820_000, days, &[a.clone(), out.clone()])),
            is("a", true)
        );
        assert_eq!(got(salary(3_820_000, days, &[a, b])), is("a", false));
        assert_eq!(salary(3_820_000, days, &[out]), None);
    }

    #[test]
    fn petrol_by_time() {
        let f = |id: &str, m: Option<i64>| (id.to_string(), m);
        assert_eq!(petrol(Some(600), &[]), None);
        assert_eq!(got(petrol(None, &[f("a", None)])), is("a", true));
        let two = [f("a", Some(540)), f("b", Some(1_000))];
        assert_eq!(got(petrol(Some(950), &two)), is("b", true));
        assert_eq!(got(petrol(None, &two)), is("a", false));
        assert_eq!(got(petrol(Some(770), &two)), is("a", false));
        // One of the times is not known: the user is asked.
        assert_eq!(
            got(petrol(Some(950), &[f("a", None), f("b", Some(1_000))])),
            is("b", false)
        );
        assert_eq!(
            got(petrol(
                Some(950),
                &[f("a", None), f("b", None), f("c", None)]
            )),
            is("a", false)
        );
        assert_eq!(
            (minutes("09:05"), minutes("24:00"), minutes("x")),
            (Some(545), None, None)
        );
    }

    #[test]
    fn slip_sums() {
        let c = salary_checks(
            &[3_000_000, 1_200_000],
            &[360_000, 20_000],
            Some(4_200_000),
            Some(380_000),
            Some(3_820_000),
        );
        assert!(c.len() == 3 && c.iter().all(|c| c.ok));
        let c = salary_checks(&[3_000_000], &[], Some(4_200_000), None, Some(3_820_000));
        assert_eq!(
            c.iter().map(|c| (c.what, c.ok)).collect::<Vec<_>>(),
            [("earnings", false)]
        );
    }

    #[test]
    fn km_since_the_last_fill() {
        let f = |t: i64, sure| Fill {
            trip_tenths: Some(t),
            trip_sure: sure,
            odometer_km: None,
        };
        // 300 rupees after 150 km on a meter that ran on from 5,000.0 km.
        assert_eq!(
            since_last(f(51_500, true), f(50_000, true), 30_000),
            Some((1_500, 200))
        );
        // Set to zero at the fill: the reading itself is the distance.
        assert_eq!(
            since_last(f(1_500, true), f(1_577, true), 30_000),
            Some((1_500, 200))
        );
        // Both could be right, or the point is not sure: nothing is said.
        assert_eq!(since_last(f(3_000, true), f(1_500, true), 30_000), None);
        assert_eq!(since_last(f(1_500, false), f(1_577, true), 30_000), None);
        let o = |km| Fill {
            trip_tenths: None,
            trip_sure: false,
            odometer_km: Some(km),
        };
        assert_eq!(since_last(o(12_150), o(12_000), 30_000), Some((1_500, 200)));
        assert_eq!(since_last(o(12_000), o(12_000), 30_000), None);
    }

    #[test]
    fn km_for_each_litre() {
        // 120.0 km on 3 litres.
        assert_eq!(per_litre(1_200, 3_000, Some(1), Some(1)), Some(400));
        assert_eq!(per_litre(1_200, 3_000, None, Some(1)), Some(400));
        assert_eq!(per_litre(1_200, 3_000, Some(1), Some(3)), None);
        assert_eq!(per_litre(12_000, 3_000, None, None), None);
        assert_eq!(per_litre(1_200, 0, None, None), None);
    }
}
