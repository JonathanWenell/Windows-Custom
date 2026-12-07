//! Bounded iCalendar expansion. Imported HTML and alarms are never executed.
use chrono::{DateTime, Days, TimeDelta, Utc};
use ical::property::Property;
use rrule::{RRuleSet, Tz};
use std::{
    collections::{HashMap, HashSet},
    io::BufReader,
    time::Instant,
};
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub uid: String,
    pub title: String,
    pub location: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub join: Option<String>,
    pub source: u64,
}
pub struct Parsed {
    pub events: Vec<Event>,
    pub skipped: usize,
}
fn prop<'a>(p: &'a [Property], name: &str) -> Option<&'a Property> {
    p.iter().find(|p| p.name == name)
}
fn value<'a>(p: &'a [Property], name: &str) -> &'a str {
    prop(p, name).and_then(|p| p.value.as_deref()).unwrap_or("")
}
fn zone(input: &str) -> &str {
    match input.trim_matches('"') {
        "W. Europe Standard Time" => "Europe/Stockholm",
        "Romance Standard Time" => "Europe/Paris",
        "Central Europe Standard Time" => "Europe/Prague",
        "GMT Standard Time" => "Europe/London",
        "Eastern Standard Time" => "America/New_York",
        "Central Standard Time" => "America/Chicago",
        "Mountain Standard Time" => "America/Denver",
        "Pacific Standard Time" => "America/Los_Angeles",
        other => other,
    }
}
fn line(p: &Property, name: &str) -> Result<String, String> {
    let value = p.value.as_deref().ok_or("Missing calendar date.")?;
    if value.contains(['\n', '\r']) {
        return Err("Invalid calendar date.".into());
    }
    let mut result = name.to_owned();
    for (key, values) in p.params.iter().flatten() {
        if key == "VALUE" || key == "TZID" {
            let v = values.first().ok_or("Missing calendar date parameter.")?;
            let v = if key == "TZID" { zone(v) } else { v };
            if v.contains(['\n', '\r', ';']) {
                return Err("Invalid calendar date parameter.".into());
            }
            result.push_str(&format!(";{key}={v}"));
        }
    }
    result.push(':');
    result.push_str(value);
    Ok(result)
}
fn date(p: &Property) -> Result<DateTime<Tz>, String> {
    let set: RRuleSet = format!("{}\nRRULE:FREQ=DAILY;COUNT=1", line(p, "DTSTART")?)
        .parse()
        .map_err(|_| "Unsupported calendar date or time zone.")?;
    Ok(*set.get_dt_start())
}
fn text(input: &str) -> String {
    let mut result = String::new();
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n' | 'N') => result.push('\n'),
                Some(c) => result.push(c),
                None => result.push('\\'),
            }
        } else {
            result.push(c);
        }
    }
    result
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .take(8192)
        .collect()
}
pub fn safe_join(input: &str) -> Option<String> {
    if input.len() > 4096 {
        return None;
    }
    let u = url::Url::parse(
        input
            .trim()
            .trim_end_matches(['.', ',', ';', ')', ']', '>', '"']),
    )
    .ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    u.host_str()?;
    Some(u.into())
}
fn join(p: &[Property]) -> Option<String> {
    for name in [
        "X-GOOGLE-CONFERENCE",
        "CONFERENCE",
        "X-MICROSOFT-SKYPETEAMSMEETINGURL",
    ] {
        if let Some(link) = safe_join(value(p, name)) {
            return Some(link);
        }
    }
    for name in ["URL", "LOCATION", "DESCRIPTION"] {
        for token in
            value(p, name).split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
        {
            if let Some(link) = safe_join(token) {
                let u = url::Url::parse(&link).ok()?;
                let host = u.host_str()?;
                if [
                    "teams.microsoft.com",
                    "teams.live.com",
                    "meet.google.com",
                    "zoom.us",
                    "webex.com",
                    "whereby.com",
                ]
                .iter()
                .any(|d| host == *d || host.ends_with(&format!(".{d}")))
                {
                    return Some(link);
                }
            }
        }
    }
    None
}
fn duration(input: &str) -> Option<(u64, i64)> {
    let mut days = 0_u64;
    let mut seconds = 0_i64;
    let mut num = String::new();
    let mut time = false;
    let rest = input.strip_prefix('P')?;
    for c in rest.chars() {
        if c.is_ascii_digit() {
            num.push(c);
            continue;
        }
        if c == 'T' {
            if !num.is_empty() {
                return None;
            }
            time = true;
            continue;
        }
        let n = num.parse::<u64>().ok()?;
        num.clear();
        match (c, time) {
            ('W', false) => days = days.checked_add(n.checked_mul(7)?)?,
            ('D', false) => days = days.checked_add(n)?,
            ('H', true) => {
                seconds = seconds.checked_add(i64::try_from(n).ok()?.checked_mul(3600)?)?
            }
            ('M', true) => {
                seconds = seconds.checked_add(i64::try_from(n).ok()?.checked_mul(60)?)?
            }
            ('S', true) => seconds = seconds.checked_add(i64::try_from(n).ok()?)?,
            _ => return None,
        }
    }
    if !num.is_empty() || days > 366 || seconds > 366 * 86400 {
        return None;
    }
    Some((days, seconds))
}
pub fn parse(input: &str, source: u64, now: i64) -> Result<Parsed, String> {
    if input.len() > 5 * 1024 * 1024 {
        return Err("Calendar files are limited to 5 MB.".into());
    }
    let mut unique: HashMap<(String, String), (u64, Vec<Property>)> = HashMap::new();
    let mut skipped = 0;
    let started = Instant::now();
    let mut saw = false;
    for calendar in ical::IcalParser::new(BufReader::new(input.as_bytes())).take(8) {
        let calendar = calendar.map_err(|_| "The calendar file isn't valid iCalendar.")?;
        saw = true;
        for event in calendar.events.into_iter().take(10000) {
            let p = event.properties;
            let uid = value(&p, "UID").to_owned();
            if uid.is_empty() || uid.len() > 1024 {
                skipped += 1;
                continue;
            }
            let rid = value(&p, "RECURRENCE-ID").to_owned();
            let seq = value(&p, "SEQUENCE").parse().unwrap_or(0);
            let key = (uid, rid);
            if unique.get(&key).is_none_or(|(old, _)| seq >= *old) {
                unique.insert(key, (seq, p));
            }
        }
    }
    if !saw {
        return Err("The file contains no iCalendar data.".into());
    }
    let mut overrides = HashSet::new();
    for ((uid, _), (_, p)) in &unique {
        if let Some(recur) = prop(p, "RECURRENCE-ID") {
            if let Ok(date) = date(recur) {
                overrides.insert((uid.clone(), date.timestamp()));
            } else {
                skipped += 1;
            }
        }
    }
    let mut events = vec![];
    let mut seen = HashSet::new();
    for ((uid, rid), (_, p)) in unique {
        if started.elapsed().as_secs_f32() > 3. {
            skipped += 1;
            break;
        }
        if value(&p, "STATUS").eq_ignore_ascii_case("CANCELLED") {
            continue;
        }
        if prop(&p, "RECURRENCE-ID")
            .is_some_and(|p| p.params.iter().flatten().any(|(k, _)| k == "RANGE"))
        {
            skipped += 1;
            continue;
        }
        let Some(start_prop) = prop(&p, "DTSTART") else {
            skipped += 1;
            continue;
        };
        let Ok(start) = date(start_prop) else {
            skipped += 1;
            continue;
        };
        let all_day = start_prop.value.as_deref().is_some_and(|v| v.len() == 8);
        let (days, seconds) = if let Some(end) = prop(&p, "DTEND") {
            let Ok(end) = date(end) else {
                skipped += 1;
                continue;
            };
            let n = end.timestamp() - start.timestamp();
            if n < 0 || n > 366 * 86400 {
                skipped += 1;
                continue;
            }
            if all_day {
                (
                    (end.date_naive() - start.date_naive()).num_days().max(0) as u64,
                    0,
                )
            } else {
                (0, n)
            }
        } else if !value(&p, "DURATION").is_empty() {
            let Some(d) = duration(value(&p, "DURATION")) else {
                skipped += 1;
                continue;
            };
            d
        } else {
            (u64::from(all_day), 0)
        };
        let mut dates = vec![start];
        if rid.is_empty() && (prop(&p, "RRULE").is_some() || prop(&p, "RDATE").is_some()) {
            let mut lines = vec![line(start_prop, "DTSTART")?];
            for property in &p {
                if ["RRULE", "RDATE", "EXDATE", "EXRULE"].contains(&property.name.as_str()) {
                    match line(property, &property.name) {
                        Ok(v) => lines.push(v),
                        Err(_) => {
                            skipped += 1;
                        }
                    }
                }
            }
            let Ok(set) = lines.join("\n").parse::<RRuleSet>() else {
                skipped += 1;
                continue;
            };
            let lower = DateTime::<Utc>::from_timestamp(
                now - ((days as i64) * 86400 + seconds).max(86400) - 1,
                0,
            )
            .ok_or("Invalid calendar range.")?
            .with_timezone(&Tz::UTC);
            let upper = DateTime::<Utc>::from_timestamp(now + 32 * 86400, 0)
                .ok_or("Invalid calendar range.")?
                .with_timezone(&Tz::UTC);
            let result = set.rdate(start).after(lower).before(upper).all(512);
            if result.limited {
                skipped += 1;
            }
            dates = result.dates;
        }
        let title: String = text(value(&p, "SUMMARY")).chars().take(240).collect();
        let title = if title.is_empty() {
            "Untitled event".into()
        } else {
            title
        };
        let location = text(value(&p, "LOCATION"))
            .chars()
            .take(512)
            .collect::<String>();
        let join = join(&p);
        for occurrence in dates {
            if rid.is_empty() && overrides.contains(&(uid.clone(), occurrence.timestamp())) {
                continue;
            }
            let Some(end) = occurrence
                .checked_add_days(Days::new(days))
                .and_then(|d| d.checked_add_signed(TimeDelta::seconds(seconds)))
            else {
                skipped += 1;
                continue;
            };
            if end.timestamp() < now || occurrence.timestamp() > now + 31 * 86400 {
                continue;
            }
            if seen.insert((uid.clone(), occurrence.timestamp())) {
                events.push(Event {
                    uid: uid.clone(),
                    title: title.clone(),
                    location: location.clone(),
                    start: occurrence.timestamp(),
                    end: end.timestamp(),
                    all_day,
                    join: join.clone(),
                    source,
                });
            }
            if events.len() >= 4096 {
                skipped += 1;
                break;
            }
        }
        if events.len() >= 4096 {
            break;
        }
    }
    events.sort_by_key(|e| (e.start, e.all_day));
    Ok(Parsed { events, skipped })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn calendar(events: &str) -> String {
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{events}END:VCALENDAR\r\n")
    }
    #[test]
    fn weekly_meetings_keep_local_time_across_daylight_saving_and_exceptions() {
        let ics = calendar(
            "BEGIN:VEVENT\r\nUID:weekly\r\nDTSTART;TZID=Europe/Stockholm:20260323T090000\r\nDTEND;TZID=Europe/Stockholm:20260323T100000\r\nRRULE:FREQ=WEEKLY;COUNT=4\r\nEXDATE;TZID=Europe/Stockholm:20260406T090000\r\nSUMMARY:Standup\r\nEND:VEVENT\r\n",
        );
        let now = DateTime::parse_from_rfc3339("2026-03-22T00:00:00Z")
            .unwrap()
            .timestamp();
        let p = parse(&ics, 1, now).unwrap();
        assert_eq!(p.events.len(), 3);
        assert_eq!(p.events[1].start - p.events[0].start, 7 * 86400 - 3600);
        assert_eq!(p.events[1].end - p.events[1].start, 3600);
    }
    #[test]
    fn moved_and_cancelled_occurrences_replace_the_originals() {
        let ics = calendar(
            "BEGIN:VEVENT\r\nUID:a\r\nDTSTART:20261207T090000Z\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=3\r\nSUMMARY:Meeting\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID:20261208T090000Z\r\nDTSTART:20261208T110000Z\r\nDURATION:PT1H\r\nSUMMARY:Moved\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID:20261209T090000Z\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\n",
        );
        let now = DateTime::parse_from_rfc3339("2026-12-07T08:00:00Z")
            .unwrap()
            .timestamp();
        let p = parse(&ics, 1, now).unwrap();
        assert_eq!(p.events.len(), 2);
        assert_eq!(p.events[1].title, "Moved");
        assert_eq!(p.events[1].start - p.events[0].start, 26 * 3600);
    }
    #[test]
    fn all_day_dates_folded_text_and_join_links_are_read_safely() {
        let ics = calendar(
            "BEGIN:VEVENT\r\nUID:day\r\nDTSTART;VALUE=DATE:20261208\r\nDTEND;VALUE=DATE:20261209\r\nSUMMARY:A long\r\n  title\\, here\r\nDESCRIPTION:Join https://meet.google.com/abc-defg-hij\r\nEND:VEVENT\r\n",
        );
        let now = DateTime::parse_from_rfc3339("2026-12-07T00:00:00Z")
            .unwrap()
            .timestamp();
        let p = parse(&ics, 1, now).unwrap();
        assert!(p.events[0].all_day);
        assert!(p.events[0].title.contains(", here"));
        assert!(
            p.events[0]
                .join
                .as_deref()
                .unwrap()
                .starts_with("https://meet.google.com/")
        );
        for bad in [
            "javascript:alert(1)",
            "file:///C:/test.exe",
            "https://user:pass@example.com",
        ] {
            assert!(safe_join(bad).is_none());
        }
    }
}
