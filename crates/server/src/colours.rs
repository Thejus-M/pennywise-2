//! Studio pictures of an Indian car or two-wheeler, one for each colour, from
//! the public colour pages of BikeWale and CarWale. Part of the lookup in
//! vehicles.rs: only when the user presses the button, and only the maker and
//! the model go out.

use crate::vehicles::{encoded, get};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The one host of the pictures.
const PICTURES: &str = "https://imgd.aeplcdn.com/";
const BIKES: (&str, &str, &str) = ("BikeWale", "https://www.bikewale.com/", "-bikes");
const CARS: (&str, &str, &str) = ("CarWale", "https://www.carwale.com/", "-cars");
const PAGE: usize = 3 * 1024 * 1024;
/// Generations of one model that are opened, and colours that are shown of each.
const MODELS: usize = 4;
const COLOURS: usize = 8;

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// How the site may write the maker, with the words of the model that stay:
/// "Royal Enfield Classic" is `royalenfield`, "Maruti Swift" is `maruti-suzuki`.
fn makers(w: &[String]) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    if w.len() > 2 {
        out.push((format!("{}{}", w[0], w[1]), w[2..].to_vec()));
        out.push((format!("{}-{}", w[0], w[1]), w[2..].to_vec()));
    }
    if w.len() > 1 {
        let full = match w[0].as_str() {
            "maruti" => "maruti-suzuki",
            "mercedes" => "mercedes-benz",
            "vw" => "volkswagen",
            x => x,
        };
        out.push((full.to_string(), w[1..].to_vec()));
    }
    out
}

/// The models on a maker's page that fit the words, the best one first. Among
/// equals the site's own favourites (the models of today) come first.
fn models(html: &str, maker: &str, kind: &str, want: &[String]) -> Vec<String> {
    let start = format!("/{maker}{kind}/");
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for part in html.split(start.as_str()).skip(1) {
        let slug = part.split(['/', '"', '?', '#']).next().unwrap_or("");
        if !slug.is_empty()
            && slug.len() < 60
            && slug
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            *seen.entry(slug).or_default() += 1;
        }
    }
    let whole = want.concat();
    let mut fit: Vec<(u8, usize, &str)> = seen
        .into_iter()
        .filter_map(|(slug, n)| {
            let own = words(slug);
            let joined = own.concat();
            let rank = if joined == whole {
                0
            } else if own.starts_with(want) {
                1
            } else if want.iter().all(|w| own.contains(w)) {
                2
            } else if want.starts_with(&own) {
                3 // "Swift VXi 2019": the page is the one of the Swift
            } else {
                return None;
            };
            Some((rank, usize::MAX - n, slug))
        })
        .collect();
    fit.sort();
    // Words after the model say nothing when a page fits all of them.
    let best = fit.first().map_or(0, |f| f.0);
    fit.into_iter()
        .filter(|f| f.0 < 3 || best == 3)
        .take(MODELS)
        .map(|f| f.2.to_string())
        .collect()
}

/// The colours that a model's page lists: name, colour code, picture.
fn colours(html: &str) -> Vec<(String, String, String)> {
    for part in html.split("\"colors\":").skip(1) {
        let Some(Ok(Value::Array(all))) = serde_json::Deserializer::from_str(part)
            .into_iter::<Value>()
            .next()
        else {
            continue;
        };
        let got: Vec<_> = all
            .iter()
            .filter_map(|c| {
                let (name, url) = (c["name"].as_str()?, c["imagePath"].as_str()?);
                let hex = c["hexCode"].as_str().unwrap_or("");
                let plain = url
                    .bytes()
                    .all(|b| b.is_ascii_graphic() && !b"\"\\<>#@".contains(&b));
                (url.starts_with(PICTURES) && plain && !name.trim().is_empty()).then(|| {
                    let hex = if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                        format!("#{hex}")
                    } else {
                        String::new()
                    };
                    (name.trim().chars().take(60).collect(), hex, url.to_string())
                })
            })
            .take(COLOURS)
            .collect();
        if !got.is_empty() {
            return got;
        }
    }
    Vec::new()
}

/// "activa-6g" for people: "Activa 6G".
fn title(slug: &str) -> String {
    words(slug)
        .iter()
        .map(|w| {
            if w.bytes().any(|b| b.is_ascii_digit()) {
                return w.to_ascii_uppercase();
            }
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a page is a colour page of these sites (the picture keeps where it came from).
pub(crate) fn is_page(url: &str) -> bool {
    [BIKES, CARS]
        .iter()
        .any(|(_, site, _)| url.starts_with(site))
        && url.contains("/colours/")
}

/// Every colour of the models that fit, each with the address of its picture.
pub(crate) async fn find(pass: crate::tune::Out, model: &str, kind: &str) -> Vec<(Value, String)> {
    let sites: &[(&str, &str, &str)] = match kind {
        "car" => &[CARS],
        "bike" | "scooter" => &[BIKES],
        _ => &[BIKES, CARS],
    };
    let asked = words(model);
    let mut tries = tokio::task::JoinSet::new();
    let mut order = 0;
    for &(site, address, ending) in sites {
        for (maker, rest) in makers(&asked) {
            tries.spawn(async move {
                let page = get(pass, &format!("{address}{}{ending}/", slug(&maker)), PAGE).await?;
                let fit = models(&String::from_utf8_lossy(&page), &maker, ending, &rest);
                (!fit.is_empty()).then_some((order, site, address, ending, maker, fit))
            });
            order += 1;
        }
    }
    let mut hits: Vec<_> = tries.join_all().await.into_iter().flatten().collect();
    hits.sort();
    let Some((_, site, address, ending, maker, fit)) = hits.into_iter().next() else {
        return Vec::new();
    };
    let mut pages = tokio::task::JoinSet::new();
    for (i, m) in fit.into_iter().enumerate() {
        let url = format!("{address}{maker}{ending}/{m}/colours/");
        pages.spawn(async move {
            let html = get(pass, &url, PAGE).await?;
            Some((i, m, url, colours(&String::from_utf8_lossy(&html))))
        });
    }
    let mut all: Vec<_> = pages.join_all().await.into_iter().flatten().collect();
    all.sort_by_key(|p| p.0);
    all.into_iter()
        .flat_map(|(_, m, url, list)| {
            list.into_iter()
                .enumerate()
                .map(move |(n, (name, hex, picture))| {
                    (
                        json!({ "title": name, "what": title(&m), "colour": hex,
                        "about": format!("{}, {name}. Picture: {site}", title(&m)),
                        "source_url": format!("{url}#{}", n + 1) }),
                        picture,
                    )
                })
        })
        .collect()
}

/// A maker's name keeps its dash and nothing else that is not a letter or a digit.
fn slug(maker: &str) -> String {
    maker.split('-').map(encoded).collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        words(s)
    }

    #[test]
    fn the_maker_is_written_as_the_site_writes_it() {
        let first = |s: &str| makers(&w(s)).into_iter().map(|m| m.0).collect::<Vec<_>>();
        assert_eq!(
            first("Royal Enfield Classic 350"),
            ["royalenfield", "royal-enfield", "royal"]
        );
        assert_eq!(first("Maruti Swift"), ["maruti-suzuki"]);
        assert_eq!(first("Honda Activa"), ["honda"]);
        assert!(first("Activa").is_empty());
        assert_eq!(slug("a/../b?x-c"), "a%2F%2E%2E%2Fb%3Fx-c");
    }

    #[test]
    fn the_models_that_fit_come_best_first() {
        let page = r#"<a href="/demo-bikes/swift-old/"> <a href="/demo-bikes/swift/"> <a href="/demo-bikes/swift-new/">
            <a href="/demo-bikes/swift-new/images/"> <a href="/demo-bikes/other/"> <a href="/demo-bikes/news/">"#;
        let m = |s: &str| models(page, "demo", "-bikes", &w(s));
        assert_eq!(m("Swift"), ["swift", "swift-new", "swift-old"]);
        assert_eq!(m("Swift VXi 2019"), ["swift"]);
        assert!(m("Comet").is_empty());
    }

    #[test]
    fn only_pictures_of_the_one_host_are_taken() {
        let page = r#"x"colors":[] y"colors":[
            {"name":"Red","imagePath":"https://imgd.aeplcdn.com/664x374/a.jpg?q=80","hexCode":"AB1601"},
            {"name":"Odd","imagePath":"https://imgd.aeplcdn.com/b.jpg","hexCode":"red;}"},
            {"name":"Bad","imagePath":"https://evil.example/https://imgd.aeplcdn.com/c.jpg","hexCode":"000000"},
            {"name":"","imagePath":"https://imgd.aeplcdn.com/d.jpg"}],"more":1"#;
        let got = colours(page);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].0.as_str(), got[0].1.as_str()), ("Red", "#AB1601"));
        assert_eq!(got[1].1, "");
        assert!(colours("nothing here").is_empty());
        assert_eq!(title("activa-6g"), "Activa 6G");
        assert!(is_page(
            "https://www.bikewale.com/honda-bikes/activa-6g/colours/#1"
        ));
        assert!(!is_page("https://www.bikewale.com.evil.example/colours/"));
    }

    /// Asks the real sites: `cargo test -p pennywise-server real_sites -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn real_sites() {
        for (model, kind) in [
            ("Honda Activa", "scooter"),
            ("Maruti Swift", "car"),
            ("Royal Enfield Classic 350", "bike"),
            ("Hyundai Creta", "car"),
            ("Bajaj Pulsar 150", "bike"),
            ("Suzuki Access 125", "scooter"),
            ("Tata Nexon", "car"),
            ("Ola S1 Pro", ""),
        ] {
            let got = find(crate::tune::Out::TEST, model, kind).await;
            let mut kinds: Vec<&str> = got.iter().filter_map(|g| g.0["what"].as_str()).collect();
            kinds.dedup();
            println!("{model}: {} pictures, {kinds:?}", got.len());
            assert!(!got.is_empty(), "{model}");
        }
    }
}
