//! Forecast from wttr.in, which finds the place by the caller's address.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    /// Year, month and day.
    pub date: String,
    pub low: i32,
    pub high: i32,
    pub code: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Weather {
    pub place: String,
    pub temp: i32,
    pub feels: i32,
    pub humidity: u32,
    /// Wind speed in km/h.
    pub wind: u32,
    pub code: u32,
    pub text: String,
    pub days: Vec<Day>,
}

fn number<T: std::str::FromStr>(v: &Value) -> Option<T> {
    v.as_str()?.parse().ok()
}

/// Short Russian name of a condition code.
fn russian(code: u32) -> &'static str {
    match code {
        113 => "Ясно",
        116 => "Переменная облачность",
        119 => "Облачно",
        122 => "Пасмурно",
        143 | 248 | 260 => "Туман",
        200 | 386..=395 => "Гроза",
        179 | 227 | 230 | 323..=338 | 350 | 368..=377 => "Снег",
        182 | 185 | 281 | 284 | 311..=320 | 362..=365 => "Мокрый снег",
        _ => "Дождь",
    }
}

pub fn parse(json: &str) -> Option<Weather> {
    let v: Value = serde_json::from_str(json).ok()?;
    let now = &v["current_condition"][0];
    let text = now["lang_ru"][0]["value"]
        .as_str()
        .or_else(|| now["weatherDesc"][0]["value"].as_str())?;
    let days = v["weather"]
        .as_array()?
        .iter()
        .filter_map(|d| {
            Some(Day {
                date: d["date"].as_str()?.to_owned(),
                low: number(&d["mintempC"])?,
                high: number(&d["maxtempC"])?,
                // The midday slot stands for the whole day.
                code: number(&d["hourly"][4]["weatherCode"])?,
            })
        })
        .collect();
    Some(Weather {
        place: v["nearest_area"][0]["areaName"][0]["value"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        temp: number(&now["temp_C"])?,
        feels: number(&now["FeelsLikeC"])?,
        humidity: number(&now["humidity"])?,
        wind: number(&now["windspeedKmph"])?,
        code: number(&now["weatherCode"])?,
        // Some conditions come back untranslated.
        text: match text.trim() {
            t if t.is_ascii() => russian(number(&now["weatherCode"])?).to_owned(),
            t => t.to_owned(),
        },
        days,
    })
}

/// City from `~/.config/lokibar/city`: the name wttr.in knows it by, then an
/// optional name to show.
pub fn parse_city(file: &str) -> Option<(&str, &str)> {
    let mut lines = file.lines().map(str::trim).filter(|l| !l.is_empty());
    let query = lines.next()?;
    Some((query, lines.next().unwrap_or(query)))
}

pub fn load() -> Option<Weather> {
    let home = std::env::var("HOME").unwrap_or_default();
    let file = std::fs::read_to_string(format!("{home}/.config/lokibar/city"));
    let file = file.unwrap_or_default();
    let city = parse_city(&file);
    let query = city.map_or("", |c| c.0).replace(' ', "+");
    let url = format!("https://wttr.in/{query}?format=j1&lang=ru");
    let mut weather = parse(&super::output("curl", &["-fsS", "-m", "10", &url])?)?;
    if let Some((_, label)) = city {
        weather.place = label.to_owned();
    }
    Some(weather)
}
