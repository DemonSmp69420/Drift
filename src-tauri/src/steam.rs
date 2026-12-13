use crate::Res;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, time::Duration};

pub const WALLPAPER_ENGINE: u32 = 431960;
const API: &str = "https://api.steampowered.com";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub app: u32,
    pub title: String,
    pub author: String,
    pub size: u64,
    pub thumb: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub preview: String,
}
#[derive(Serialize, Default)]
pub struct Page {
    items: Vec<Entry>,
    more: bool,
    warnings: Vec<String>,
}
pub(crate) fn tags(v: &Value) -> Vec<String> {
    v["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["tag"].as_str())
        .take(64)
        .map(str::to_owned)
        .collect()
}
fn number(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0)
}
fn parse(json: &Value, app: u32, page: u32, count: u32) -> Res<Page> {
    let data = json.get("response").ok_or("Invalid Workshop response")?;
    let mut result = Page::default();
    if let Some(list) = data["publishedfiledetails"].as_array() {
        result.more = if data.get("total").is_some() {
            number(&data["total"]) > u64::from(page) * u64::from(count)
        } else {
            list.len() >= count as usize
        };
        for v in list {
            let id = number(&v["publishedfileid"]);
            if id == 0
                || v.get("result").is_some() && number(&v["result"]) != 1
                || v.get("consumer_appid").is_some() && number(&v["consumer_appid"]) != app as u64
            {
                continue;
            }
            let thumb = v["preview_url"]
                .as_str()
                .filter(|s| s.starts_with("https://"))
                .unwrap_or("")
                .to_owned();
            result.items.push(Entry {
                id: id.to_string(),
                app,
                title: v["title"].as_str().unwrap_or("Untitled").to_owned(),
                author: number(&v["creator"]).to_string(),
                size: number(&v["file_size"]),
                tags: tags(v),
                preview: v["previews"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| p["url"].as_str())
                    .find(|url| {
                        url.starts_with("https://")
                            && reqwest::Url::parse(url).ok().is_some_and(|u| {
                                u.host_str().is_some_and(|h| {
                                    h.ends_with(".steamusercontent.com")
                                        || h.ends_with(".steamstatic.com")
                                }) && (u.path().ends_with(".mp4") || u.path().ends_with(".webm"))
                            })
                    })
                    .unwrap_or(&thumb)
                    .to_owned(),
                thumb,
            })
        }
    } else if number(&data["total"]) > 0 {
        return Err("Missing Workshop item details".into());
    }
    Ok(result)
}
fn params(app: u32, query: &str, sort: u32, page: u32, count: u32) -> Vec<(&'static str, String)> {
    let mut pairs = vec![
        ("appid", app.to_string()),
        ("query_type", sort.to_string()),
        ("page", page.to_string()),
        ("numperpage", count.to_string()),
        ("filetype", "0".into()),
        ("return_metadata", "true".into()),
        ("return_tags", "true".into()),
        ("return_previews", "true".into()),
    ];
    if sort == 3 {
        pairs.push(("days", "7".into()))
    }
    if !query.trim().is_empty() {
        pairs.push(("search_text", query.trim().into()))
    }
    pairs
}

const PUBLIC_ERROR: &str =
    "Steam didn't return a readable public Workshop page. Retry later or use Import link.";

// Read only the JSON that Steam embeds for the public grid. Never run page scripts.
fn public_page(html: &str, app: u32, page: u32) -> Res<Page> {
    let payload = html
        .split_once(r#"id="valve-ssr-data""#)
        .and_then(|(_, s)| s.split_once('>'))
        .and_then(|(_, s)| s.split_once("</script>"))
        .ok_or(PUBLIC_ERROR)?
        .0;
    let root: Value = serde_json::from_str(payload).map_err(|_| PUBLIC_ERROR)?;
    let mut state: Value = serde_json::from_str(
        root["renderContext"]["queryData"]
            .as_str()
            .ok_or(PUBLIC_ERROR)?,
    )
    .map_err(|_| PUBLIC_ERROR)?;
    let query = state["queries"]
        .as_array_mut()
        .ok_or(PUBLIC_ERROR)?
        .iter_mut()
        .find(|q| {
            q["queryKey"][0] == "workshop_browse"
                && number(&q["queryKey"][1]["appid"]) == u64::from(app)
        })
        .ok_or(PUBLIC_ERROR)?;
    let data = &mut query["state"]["data"];
    if data["eresult"] != 1 || !data["results"].is_array() || !data["total_pages"].is_u64() {
        return Err(PUBLIC_ERROR.into());
    }
    let pages = number(&data["total_pages"]);
    if u64::from(page) > pages && pages != 0 {
        return Ok(Page::default());
    }
    if number(&data["current_page"]) != u64::from(page) {
        return Err(PUBLIC_ERROR.into());
    }
    let mut out = parse(
        &serde_json::json!({"response":{"publishedfiledetails":data["results"].take()}}),
        app,
        page,
        30,
    )?;
    out.more = u64::from(page) < pages;
    let names: HashMap<_, _> = data["creator_player_link_details"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| &d["public_data"])
        .filter_map(|p| Some((p["steamid"].as_str()?, p["persona_name"].as_str()?)))
        .collect();
    for item in &mut out.items {
        if let Some(name) = names.get(item.author.as_str()) {
            item.author = name.to_string();
        }
        if item
            .thumb
            .starts_with("https://images.steamusercontent.com/")
            && !item.thumb.contains('?')
        {
            item.thumb.push_str("?imw=480&ima=fit&impolicy=Letterbox");
        }
    }
    Ok(out)
}

async fn public_source(
    c: &Client,
    app: u32,
    query: &str,
    sort: u32,
    page: u32,
    filters: &[String],
) -> Res<Page> {
    let order = match sort {
        1 => "mostrecent",
        12 => "totaluniquesubscribers",
        _ => "trend",
    };
    let mut request = c
        .get("https://steamcommunity.com/workshop/browse/")
        .query(&[
            ("appid", app.to_string()),
            ("browsesort", order.to_string()),
            ("p", page.to_string()),
        ]);
    for (n, tag) in filters.iter().enumerate() {
        request = request.query(&[(format!("requiredtags[{n}]"), tag)]);
    }
    if sort == 3 {
        request = request.query(&[("days", "7")]);
    }
    if !query.trim().is_empty() {
        request = request.query(&[("searchtext", query.trim())]);
    }
    let mut response = request
        .send()
        .await
        .map_err(|_| "Could not reach Steam Community. Check your connection.")?;
    match response.status().as_u16() {
        200 => (),
        429 => return Err("Steam rate limit reached. Try again later.".into()),
        n => {
            return Err(format!(
                "Public Workshop unavailable (HTTP {n}). Try again later."
            ));
        }
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Steam interrupted the page download.")?
    {
        if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
            return Err(PUBLIC_ERROR.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    public_page(
        std::str::from_utf8(&bytes).map_err(|_| PUBLIC_ERROR)?,
        app,
        page,
    )
}

async fn source(
    c: &Client,
    key: &str,
    app: u32,
    query: &str,
    sort: u32,
    page: u32,
    count: u32,
    filters: &[String],
) -> Res<Page> {
    let response = c
        .get(format!("{API}/IPublishedFileService/QueryFiles/v1/"))
        .query(&[("key", key)])
        .query(&params(app, query, sort, page, count))
        .query(
            &filters
                .iter()
                .enumerate()
                .map(|(n, t)| (format!("requiredtags[{n}]"), t))
                .collect::<Vec<_>>(),
        )
        .send()
        .await
        .map_err(|e| {
            #[cfg(test)]
            eprintln!("{:?}", e.without_url());
            #[cfg(not(test))]
            let _ = e;
            "Cannot reach Steam. Check your connection."
        })?;
    match response.status().as_u16() {
        200 => (),
        401 | 403 => {
            return Err(
                "Steam rejected the Web API key. Check Settings and your account access.".into(),
            );
        }
        429 => return Err("Steam rate limit reached. Try again later.".into()),
        n => return Err(format!("Workshop request failed (HTTP {n})")),
    }
    let json: Value = response
        .json()
        .await
        .map_err(|_| "Invalid Steam response")?;
    parse(&json, app, page, count)
}
async fn authors(c: &Client, key: &str, results: &mut [Entry]) -> Option<()> {
    let ids = results
        .iter()
        .map(|i| i.author.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let v: Value = c
        .get(format!("{API}/ISteamUser/GetPlayerSummaries/v2/"))
        .query(&[("key", key), ("steamids", &ids)])
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let names: HashMap<_, _> = v["response"]["players"]
        .as_array()?
        .iter()
        .filter_map(|p| Some((p["steamid"].as_str()?, p["personaname"].as_str()?)))
        .collect();
    for item in results {
        if let Some(name) = names.get(&item.author.as_str()) {
            item.author = name.to_string()
        }
    }
    Some(())
}
pub async fn probe(key: &str) -> Res<()> {
    let c = Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "HTTP client unavailable")?;
    source(&c, key, WALLPAPER_ENGINE, "", 3, 1, 1, &[])
        .await
        .map(|_| ())
}
#[tauri::command]
pub async fn workshop(
    data: tauri::State<'_, crate::Data>,
    query: String,
    sort: u32,
    page: u32,
    filters: Option<Vec<String>>,
) -> Res<Page> {
    let filters = filters.unwrap_or_default();
    if filters.len() > 3
        || filters
            .iter()
            .any(|t| t.len() > 64 || t.chars().any(char::is_control))
    {
        return Err("Invalid Workshop tags.".into());
    }
    let secret = data.secrets.lock().unwrap().key.clone();
    let key = secret.trim();

    if !matches!(sort, 1 | 3 | 12) || page == 0 || query.len() > 512 {
        return Err("Invalid Workshop filters".into());
    }
    let c = Client::builder()
        .timeout(Duration::from_secs(18))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "HTTP client unavailable")?;
    if key.is_empty() {
        return public_source(&c, WALLPAPER_ENGINE, &query, sort, page, &filters).await;
    }
    let mut out = source(&c, key, WALLPAPER_ENGINE, &query, sort, page, 24, &filters).await?;
    if !out.items.is_empty() {
        authors(&c, key, &mut out.items).await;
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn public_results() {
        let queries = json!({"queries":[{"queryKey":["workshop_browse",{"appid":WALLPAPER_ENGINE}],
            "state":{"data":{"eresult":1,"current_page":1,"total_pages":2,
            "results":[{"publishedfileid":"12","creator":"88","title":"Rain"}],
            "creator_player_link_details":[{"public_data":{"steamid":"88","persona_name":"Sky"}}]}}}]});
        let root = json!({"renderContext":{"queryData":queries.to_string()}});
        let html = format!(r#"<script id="valve-ssr-data">{root}</script>"#);
        let result = public_page(&html, WALLPAPER_ENGINE, 1).unwrap();
        assert!(result.more);
        assert_eq!(result.items[0].author, "Sky");
        assert!(public_page(&html, 999, 1).is_err());
        assert!(public_page(&html, WALLPAPER_ENGINE, 2).is_err());
        assert!(public_page("rate limit", WALLPAPER_ENGINE, 1).is_err());
    }
    #[test]
    fn excludes_other_apps_and_preserves_ids() {
        let response = json!({"response":{"total":32,"publishedfiledetails":[
            {"publishedfileid":"18446744073709551614","creator":"123","file_size":"42","consumer_appid":WALLPAPER_ENGINE},
            {"publishedfileid":5,"consumer_appid":999},
            {"result":9,"publishedfileid":"6"}
        ]}});
        let out = parse(&response, WALLPAPER_ENGINE, 1, 24).unwrap();
        assert!(out.more);
        assert_eq!(out.items.len(), 1);
        assert_eq!(out.items[0].size, 42);
        assert_eq!(out.items[0].id, "18446744073709551614");
    }
    #[test]
    fn filters() {
        for s in [1, 3, 12] {
            let v: HashMap<_, _> = params(WALLPAPER_ENGINE, " blue sky ", s, 3, 24)
                .into_iter()
                .collect();
            assert_eq!(v["appid"], "431960");
            assert_eq!(v["search_text"], "blue sky");
            assert_eq!(v["query_type"], s.to_string());
            assert_eq!(v["page"], "3");
        }
    }
    #[test]
    fn empty_response() {
        assert!(
            parse(&json!({"response":{"total":0}}), 431960, 2, 8)
                .unwrap()
                .items
                .is_empty()
        );
        assert!(parse(&json!({}), 431960, 1, 8).is_err())
    }
    #[test]
    #[ignore = "contacts Steam without credentials"]
    fn unauthenticated() {
        let e = tauri::async_runtime::block_on(async {
            source(&Client::new(), "", 431960, "", 3, 1, 1, &[]).await
        })
        .err()
        .unwrap();
        assert!(e.contains("rejected"), "{e}")
    }
}
