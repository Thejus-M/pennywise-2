//! Category and split by bill item: one rule for what each item of a bill
//! costs out of the payment, who pays it and which category it is.
//!
//! The payment is what was really paid, so it is the total. Tax, fees,
//! discounts and any rounding between the bill and the payment spread over the
//! items in proportion to their printed price (largest remainder, so the parts
//! sum exactly). Each item's cost then splits among the people on it, evenly or
//! by their weights, in their order. Lines that are not items (a discount line, a zero line) take
//! no share and carry no cost.

use crate::money::largest_remainder;

/// One bill item as the payer assigned it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item<C> {
    /// The printed price in paise. Zero or less: not an item (a discount).
    pub price_minor: i64,
    /// The category of the payer's part of this item (`None`: the payment's).
    pub category: Option<C>,
    /// Who shares it, as indexes into the people list; 0 is the payer. Empty
    /// means the payer alone.
    pub parties: Vec<usize>,
    /// How much of it each of them has, in the same order (percent, rupees or
    /// shares, all as weights). Empty: evenly.
    pub weights: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Itemized<C> {
    /// Each item's cost out of the payment (0 for a line that is not an item).
    pub cost_minor: Vec<i64>,
    /// The payer's part by category, in the order the categories first appear.
    pub mine: Vec<(Option<C>, i64)>,
    /// What each person owes, by index (index 0, the payer, is always 0).
    pub owed: Vec<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemizeError {
    /// The payment is not money paid out (paise must be more than 0).
    NothingPaid,
    /// No line on the bill has a price.
    NoItems,
    /// An item names a person past the people list.
    NoSuchPerson(usize),
    /// A person is on one item twice.
    Twice(usize),
    /// An item's weights do not fit its people, or are all 0.
    BadWeights,
}

/// Spread `paid_minor` over `items`; `people` counts the payer (index 0) too.
pub fn itemize<C: Clone + PartialEq>(
    paid_minor: i64,
    items: &[Item<C>],
    people: usize,
) -> Result<Itemized<C>, ItemizeError> {
    if paid_minor <= 0 {
        return Err(ItemizeError::NothingPaid);
    }
    let weights: Vec<u64> = items
        .iter()
        .map(|i| u64::try_from(i.price_minor.max(0)).unwrap_or(0))
        .collect();
    let cost = largest_remainder(paid_minor, &weights).ok_or(ItemizeError::NoItems)?;
    let mut owed = vec![0i64; people.max(1)];
    let mut mine: Vec<(Option<C>, i64)> = Vec::new();
    for (item, &c) in items.iter().zip(&cost) {
        let parties: Vec<usize> = if item.parties.is_empty() {
            vec![0]
        } else {
            item.parties.clone()
        };
        for (k, &p) in parties.iter().enumerate() {
            if p >= owed.len() {
                return Err(ItemizeError::NoSuchPerson(p));
            }
            if parties[..k].contains(&p) {
                return Err(ItemizeError::Twice(p));
            }
        }
        if c == 0 {
            continue;
        }
        let parts = if item.weights.is_empty() {
            largest_remainder(c, &vec![1; parties.len()]).unwrap_or_default()
        } else if item.weights.len() == parties.len() {
            largest_remainder(c, &item.weights).ok_or(ItemizeError::BadWeights)?
        } else {
            return Err(ItemizeError::BadWeights);
        };
        for (&p, part) in parties.iter().zip(parts) {
            if p == 0 {
                match mine.iter_mut().find(|(k, _)| *k == item.category) {
                    Some((_, v)) => *v += part,
                    None => mine.push((item.category.clone(), part)),
                }
            } else {
                owed[p] += part;
            }
        }
    }
    mine.retain(|(_, v)| *v != 0);
    Ok(Itemized {
        cost_minor: cost,
        mine,
        owed,
    })
}

/// Like [`itemize`], but what the payment has beyond the printed prices (tax, fees; a discount is
/// less than nothing) is the same part for everyone who has an item. Where a discount would leave
/// somebody with less than nothing, it spreads by the prices.
pub fn itemize_equal<C: Clone + PartialEq>(
    paid_minor: i64,
    items: &[Item<C>],
    people: usize,
) -> Result<Itemized<C>, ItemizeError> {
    let by_price = itemize(paid_minor, items, people)?;
    let sum: i64 = items.iter().map(|i| i.price_minor.max(0)).sum();
    let mut out = itemize(sum, items, people)?;
    let mine: i64 = out.mine.iter().map(|(_, v)| *v).sum();
    let mut part = out.owed.clone();
    if let Some(p) = part.first_mut() {
        *p = mine;
    }
    let on: Vec<u64> = part.iter().map(|v| u64::from(*v > 0)).collect();
    let rest = paid_minor - sum;
    let Some(each) = largest_remainder(rest.abs(), &on) else {
        return Ok(by_price);
    };
    for (p, e) in part.iter_mut().zip(each) {
        *p += e * rest.signum();
    }
    if part.iter().any(|v| *v < 0) {
        return Ok(by_price);
    }
    let w: Vec<u64> = out
        .mine
        .iter()
        .map(|(_, v)| u64::try_from(*v).unwrap_or(0))
        .collect();
    if let Some(all) = largest_remainder(part.first().copied().unwrap_or(0), &w) {
        for ((_, v), n) in out.mine.iter_mut().zip(all) {
            *v = n;
        }
    }
    out.mine.retain(|(_, v)| *v != 0);
    out.owed = part;
    if let Some(p) = out.owed.first_mut() {
        *p = 0;
    }
    out.cost_minor = by_price.cost_minor;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(price: i64, cat: Option<&'static str>, parties: &[usize]) -> Item<&'static str> {
        Item {
            price_minor: price,
            category: cat,
            parties: parties.to_vec(),
            weights: vec![],
        }
    }

    #[test]
    fn weights_divide_one_item_and_the_rest_stays_even() {
        let mut a = item(10_000, Some("food"), &[0, 1]);
        a.weights = vec![7_000, 3_000];
        let out = itemize(22_000, &[a.clone(), item(10_000, None, &[0, 1])], 2).unwrap();
        assert_eq!(out.owed, vec![0, 3_300 + 5_500], "tax follows the item");
        a.weights = vec![0, 0];
        assert_eq!(itemize(100, &[a.clone()], 2), Err(ItemizeError::BadWeights));
        a.weights = vec![1];
        assert_eq!(itemize(100, &[a], 2), Err(ItemizeError::BadWeights));
    }

    #[test]
    fn tax_and_rounding_spread_by_price_and_sum_exactly() {
        // Bill 300 + 100 = 400, paid 420 (tax): items cost 315 and 105.
        let out = itemize(
            42_000,
            &[
                item(30_000, Some("food"), &[]),
                item(10_000, Some("home"), &[]),
            ],
            1,
        )
        .unwrap();
        assert_eq!(out.cost_minor, vec![31_500, 10_500]);
        assert_eq!(
            out.mine,
            vec![(Some("food"), 31_500), (Some("home"), 10_500)]
        );
        assert_eq!(out.owed, vec![0]);
    }

    #[test]
    fn shared_items_split_evenly_and_my_part_keeps_its_category() {
        // 100 shared by me and Karan, 50 Karan's alone, 50 mine. Paid 200.
        let out = itemize(
            20_000,
            &[
                item(10_000, Some("food"), &[0, 1]),
                item(5_000, None, &[1]),
                item(5_000, Some("home"), &[0]),
            ],
            2,
        )
        .unwrap();
        assert_eq!(out.owed, vec![0, 10_000]);
        assert_eq!(out.mine, vec![(Some("food"), 5_000), (Some("home"), 5_000)]);
        let total: i64 = out.owed.iter().sum::<i64>() + out.mine.iter().map(|m| m.1).sum::<i64>();
        assert_eq!(total, 20_000);
    }

    #[test]
    fn odd_paise_go_to_the_first_on_the_item() {
        let out = itemize(100, &[item(100, None, &[1, 0, 2])], 3).unwrap();
        assert_eq!(out.owed, vec![0, 34, 33]);
        assert_eq!(out.mine, vec![(None, 33)]);
    }

    #[test]
    fn discount_lines_take_no_share() {
        let out = itemize(
            9_000,
            &[item(10_000, Some("a"), &[]), item(-1_000, Some("b"), &[1])],
            2,
        )
        .unwrap();
        assert_eq!(out.cost_minor, vec![9_000, 0]);
        assert_eq!(out.owed, vec![0, 0]);
        assert_eq!(out.mine, vec![(Some("a"), 9_000)]);
    }

    #[test]
    fn bad_input_is_refused() {
        assert_eq!(
            itemize::<&str>(0, &[item(1, None, &[])], 1),
            Err(ItemizeError::NothingPaid)
        );
        assert_eq!(
            itemize::<&str>(100, &[item(0, None, &[])], 1),
            Err(ItemizeError::NoItems)
        );
        assert_eq!(
            itemize::<&str>(100, &[item(1, None, &[2])], 2),
            Err(ItemizeError::NoSuchPerson(2))
        );
        assert_eq!(
            itemize::<&str>(100, &[item(1, None, &[1, 1])], 2),
            Err(ItemizeError::Twice(1))
        );
    }

    #[test]
    fn tax_in_equal_parts_or_by_price() {
        let item = |price, who: &[usize]| Item::<u8> {
            price_minor: price,
            category: None,
            parties: who.to_vec(),
            weights: vec![],
        };
        let items = [item(10_000, &[0]), item(30_000, &[1])];
        assert_eq!(itemize(48_000, &items, 2).unwrap().owed, [0, 36_000]);
        let eq = itemize_equal(48_000, &items, 2).unwrap();
        assert_eq!((eq.owed, eq.mine), (vec![0, 34_000], vec![(None, 14_000)]));
        // Tax inside the prices: both say the same. Who has no item pays no tax.
        assert_eq!(itemize_equal(40_000, &items, 2).unwrap().owed, [0, 30_000]);
        let all = itemize_equal(45_000, &[item(40_000, &[1])], 3).unwrap();
        assert_eq!((all.owed, all.mine), (vec![0, 45_000, 0], vec![]));
        // A discount bigger than one part goes by the prices. Every paisa is somebody's.
        let d = itemize_equal(10_000, &[item(1_000, &[0]), item(30_000, &[1])], 2).unwrap();
        assert_eq!(d.owed[1] + d.mine[0].1, 10_000);
        assert!(d.mine[0].1 > 0);
        let odd = itemize_equal(10_001, &[item(9_000, &[0, 1, 2])], 3).unwrap();
        assert_eq!(odd.owed.iter().sum::<i64>() + odd.mine[0].1, 10_001);
    }
}
