//! The poster of a film on a movie ticket: from the media server on this computer
//! (`PW_MEDIA`, which asks TMDB), else from Wikipedia. Only the name of the film
//! leaves this computer. The picture is kept in the user's vault.

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tenancy::UserDb;
use crate::tune::Out;
use crate::vehicles::{encoded, get, get_here};
use axum::Json;
use axum::extract::{Path, State};
use pennywise_store::bill;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    /// Another name to look for, typed by the user. Else the one on the ticket.
    #[serde(default)]
    film: Option<String>,
    /// The user wants another poster: always the list.
    #[serde(default)]
    list: bool,
    /// The page the user picked from the list.
    #[serde(default)]
    take: Option<String>,
    /// The page asks by itself: only when the user wants that.
    #[serde(default)]
    auto: bool,
}

/// A ticket that was read just now: save its film's poster when one film surely has this name.
pub(crate) async fn by_itself(st: &AppState, db: &UserDb, id: &str) -> bool {
    let ask = Ask {
        film: None,
        list: false,
        take: None,
        auto: true,
    };
    let r = look(st, db, id.to_string(), ask, true).await;
    r.is_ok_and(|r| r["saved"] == json!(true))
}

/// `POST /api/v1/bills/{id}/poster`: `{saved}` when one film has this name, else
/// `{found}`: up to four pages with their pictures, for the user to pick from.
pub async fn find(
    State(st): State<AppState>,
    db: UserDb,
    Path(id): Path<String>,
    Json(a): Json<Ask>,
) -> ApiResult<Json<Value>> {
    Ok(Json(look(&st, &db, id, a, false).await?))
}

/// `only_sure`: nobody is there to pick from a list.
async fn look(st: &AppState, db: &UserDb, id: String, a: Ask, only_sure: bool) -> ApiResult<Value> {
    let id2 = id.clone();
    let (kind, film, year, has) = db
        .with(move |v| {
            let Some((film, year)) = bill::film(&v.main, &id2)? else {
                return Ok(None);
            };
            let has = bill::item_photo(&v.main, &v.blobs, &id2, bill::POSTER)?.is_some();
            Ok(Some((bill::cut_kind(&v.main, &id2)?, film, year, has)))
        })
        .await?
        .ok_or_else(ApiError::not_found)?;
    if db.demo {
        return Err(ApiError::invalid("the demo does not ask the internet"));
    }
    // One that is there stays: the user may have picked it.
    if a.auto && (has || !crate::tune::mine(db).await?.on("poster_auto")) {
        return Ok(json!({ "saved": has }));
    }
    // Nothing goes out before the user said yes.
    let pass = match crate::tune::out(db, "net_films").await {
        Err(_) if a.auto => return Ok(json!({ "saved": false })),
        p => p?,
    };
    if kind != "movie" {
        return Err(ApiError::invalid("only a movie ticket has a poster"));
    }
    let film = a.film.or(film).unwrap_or_default();
    let name = film.trim();
    if name.is_empty() || name.chars().count() > 120 || name.chars().any(char::is_control) {
        return Err(ApiError::invalid("type the name of the film first"));
    }
    let away = || ApiError::invalid("No poster source answered. Try again later.");
    let mut films = from_media(pass, &st.tune().text("poster_media"), name).await;
    if films.is_empty() {
        let raw = get(pass, &search_url(name), 512 * 1024)
            .await
            .ok_or_else(away)?;
        let answer: Value = serde_json::from_slice(&raw).map_err(|_| away())?;
        films = self::films(&answer);
    }
    let one = match &a.take {
        Some(t) => films.iter().find(|f| f.title == *t),
        None if a.list => None,
        None => sure(&films, name, year),
    };
    let Some(f) = one else {
        if only_sure {
            return Ok(json!({ "saved": false }));
        }
        let mut out = Vec::new();
        for f in &films {
            if let Some(b) = get(pass, &f.picture, 2 * 1024 * 1024).await
                && let Some(mime) = crate::bills::sniff(&b)
            {
                out.push(json!({ "title": f.title, "what": f.what, "mime": mime,
                    "image_b64": data_encoding::BASE64.encode(&b) }));
            }
        }
        return Ok(json!({ "saved": false, "found": out }));
    };
    let bytes = get(pass, &f.picture, 2 * 1024 * 1024)
        .await
        .ok_or_else(away)?;
    let mime = crate::bills::sniff(&bytes).ok_or_else(away)?;
    // The cutter does not have to look for a poster on the photo any more.
    let cut = crate::bills::cutter(st);
    db.with(move |v| {
        let blob = bill::put_photo(&v.blobs, &bytes, mime)?;
        let args = json!({ "id": id, "photos": [{ "line": 0, "poster": true, "blob_id": blob }], "cut": cut });
        UserDb::server_cmd(v, "bill.item_photos", &args)
    })
    .await?;
    db.changed().await;
    Ok(json!({ "saved": true, "title": f.title }))
}

struct Film {
    title: String,
    what: String,
    picture: String,
}

fn search_url(name: &str) -> String {
    format!(
        "https://en.wikipedia.org/w/api.php?action=query&format=json&generator=search&gsrsearch={}%20film\
         &gsrlimit=6&prop=pageimages%7Cdescription&piprop=thumbnail&pilicense=any&pithumbsize=400",
        encoded(name.split(['(', '[']).next().unwrap_or(name).trim())
    )
}

/// The films the media server on this computer knows by this name. None when it is off.
async fn from_media(pass: Out, base: &str, name: &str) -> Vec<Film> {
    if base.is_empty() {
        return Vec::new();
    }
    let name = name.split(['(', '[']).next().unwrap_or(name).trim();
    let url = format!(
        "{}/api/tmdb/search-movies?query={}",
        base.trim_end_matches('/'),
        encoded(name)
    );
    get_here(pass, &url, 512 * 1024)
        .await
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .map(|v| tmdb_films(&v, name))
        .unwrap_or_default()
}

/// Films with this very name first and alone; else the first ones that look like it.
fn tmdb_films(found: &Value, name: &str) -> Vec<Film> {
    let all = found.as_array().map(Vec::as_slice).unwrap_or_default();
    let films: Vec<Film> = all
        .iter()
        .filter_map(|p| {
            let (title, url) = (p["title"].as_str()?, p["posterUrl"].as_str()?);
            let year = p["year"].as_str().unwrap_or_default();
            url.starts_with("https://image.tmdb.org/").then(|| Film {
                title: if year.is_empty() {
                    title.to_string()
                } else {
                    format!("{title} ({year})")
                },
                what: format!("{year} film").trim().to_string(),
                picture: url.to_string(),
            })
        })
        .collect();
    let want = plain(name);
    let (same, other): (Vec<_>, Vec<_>) = films.into_iter().partition(|f| plain(&f.title) == want);
    let pick = if same.is_empty() { other } else { same };
    pick.into_iter().take(4).collect()
}

/// The films of an answer that have a picture, in its own order.
fn films(found: &Value) -> Vec<Film> {
    let mut all: Vec<&Value> = found["query"]["pages"]
        .as_object()
        .map(|m| m.values().collect())
        .unwrap_or_default();
    all.sort_by_key(|p| p["index"].as_i64().unwrap_or(i64::MAX));
    all.into_iter()
        .filter_map(|p| {
            let what = p["description"].as_str()?;
            let low = what.to_lowercase();
            // "2010 film by …", not "film director" and not "soundtrack album".
            let film = low
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| w == "film")
                && ![
                    "actor",
                    "actress",
                    "director and",
                    "film director",
                    "festival",
                    "soundtrack",
                    "album",
                ]
                .iter()
                .any(|w| low.contains(w));
            let url = p["thumbnail"]["source"].as_str()?;
            (film && crate::vehicles::on_wikimedia(url)).then(|| Film {
                title: p["title"].as_str().unwrap_or_default().to_string(),
                what: what.to_string(),
                picture: url.to_string(),
            })
        })
        .take(4)
        .collect()
}

/// "Dune: Part Two (2024 film)" and "DUNE PART TWO (UA) - English" are one name.
fn plain(name: &str) -> String {
    let cut = name.split(['(', '[']).next().unwrap_or(name);
    cut.to_lowercase()
        .replace('&', " and ")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The one film with this very name. Of several, the one of the ticket's year.
fn sure<'a>(films: &'a [Film], name: &str, year: Option<i32>) -> Option<&'a Film> {
    let want = plain(name);
    let same: Vec<&Film> = films.iter().filter(|f| plain(&f.title) == want).collect();
    let of_year = |f: &&&Film| {
        year.is_some_and(|y| {
            [y, y - 1]
                .iter()
                .any(|y| f.what.contains(&y.to_string()) || f.title.contains(&y.to_string()))
        })
    };
    // A remake has the name of the old film: a year that does not fit is a question.
    let other_year = |f: &Film| {
        let said = format!("{} {}", f.what, f.title);
        let mut years = said
            .split(|c: char| !c.is_ascii_digit())
            .filter(|w| w.len() == 4)
            .filter_map(|w| w.parse::<i32>().ok())
            .filter(|y| (1900..2100).contains(y))
            .peekable();
        year.is_some_and(|y| years.peek().is_some() && !years.any(|x| (y - 1..=y + 1).contains(&x)))
    };
    match same.as_slice() {
        [one] => (!other_year(one)).then_some(*one),
        many => {
            let mut hit = many.iter().filter(of_year);
            let first = hit.next()?;
            hit.next().is_none().then_some(*first)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(i: i64, title: &str, what: &str) -> Value {
        json!({ "index": i, "title": title, "description": what,
            "thumbnail": { "source": "https://upload.wikimedia.org/x.jpg" } })
    }

    #[test]
    fn the_film_with_the_name_and_no_soundtrack() {
        let a = json!({ "query": { "pages": {
            "1": page(2, "Paper Lighthouse (soundtrack)", "2026 soundtrack album"),
            "2": page(1, "Paper: Lighthouse", "2026 Indian film by A. Person"),
            "3": page(3, "A. Person", "Indian film director"),
            "4": { "index": 4, "title": "No picture", "description": "2020 film" },
        } } });
        let f = films(&a);
        assert_eq!(f.len(), 1);
        assert!(sure(&f, "PAPER LIGHTHOUSE (UA16+)", None).is_some());
        assert!(sure(&f, "Paper", None).is_none());
    }

    #[test]
    fn the_media_server_gives_films_of_that_name_and_the_year_tells() {
        let p = |t: &str, y: &str, u: &str| json!({ "tmdbId": 1, "title": t, "year": y, "overview": "", "posterUrl": u });
        let ok = "https://image.tmdb.org/t/p/w500/x.jpg";
        let a = json!([
            p("Lighthouse", "2026", ok),
            p("The Other Lighthouse", "2015", ok),
            p("Lighthouse", "1984", ok),
            p("Lighthouse", "2025", "https://evil.example/x.jpg"),
            p("Lighthouse", "2020", "")
        ]);
        let f = tmdb_films(&a, "LIGHTHOUSE");
        assert_eq!(
            f.iter().map(|f| &*f.title).collect::<Vec<_>>(),
            ["Lighthouse (2026)", "Lighthouse (1984)"]
        );
        assert_eq!(
            sure(&f, "LIGHTHOUSE (UA16+)", Some(2026)).unwrap().title,
            "Lighthouse (2026)"
        );
        assert!(sure(&f, "Lighthouse", Some(2005)).is_none());
        assert_eq!(tmdb_films(&a, "Other").len(), 3);
        assert!(tmdb_films(&json!({ "error": "no key" }), "x").is_empty());
    }

    #[test]
    fn of_two_with_one_name_the_year_tells() {
        let a = json!({ "query": { "pages": {
            "1": page(1, "Lighthouse (1990 film)", "1990 film"),
            "2": page(2, "Lighthouse (2026 film)", "2026 film"),
        } } });
        let f = films(&a);
        assert_eq!(
            sure(&f, "Lighthouse", Some(2026)).unwrap().title,
            "Lighthouse (2026 film)"
        );
        assert!(sure(&f, "Lighthouse", None).is_none());
        // Only the old film of that name: not sure either.
        let old = &f[..1];
        assert!(sure(old, "Lighthouse", Some(2026)).is_none());
        assert!(sure(old, "Lighthouse", None).is_some());
        // Only the name is in the address, without the rating and the language of the ticket.
        assert!(
            search_url("Lighthouse (UA16+) - English").contains("gsrsearch=Lighthouse%20film&")
        );
        assert!(search_url("Lighthouse & Co").contains("gsrsearch=Lighthouse%20%26%20Co%20film&"));
    }
}
