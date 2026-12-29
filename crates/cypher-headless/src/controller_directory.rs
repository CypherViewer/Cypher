//! Social and place directory pages. Directory replies can arrive as several
//! packets and late replies must never be appended to the next search.
use super::{AgentAccess, Duration, HashMap, Instant, NetClient, NetCommand, NetEvent, ResultValue, Value, json};

use aurora_net::{
    profile::classified_flags,
    search::{self, DirRows, EventsMode, LandFilter, LandKind, LandSort, PeopleSearch, RESULT_PAGE_SIZE, Ratings},
};
use glam::DVec3;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Directory {
    query: Uuid,
    ticket: Uuid,
    classifieds: Vec<(u32, String)>,
    started: Option<Instant>,
    answered: bool,
    received: usize,
    land: Option<LandFilter>,
    rows: Vec<Value>,
    actions: HashMap<Uuid, Location>,
    details: HashMap<Location, Value>,
    selected: Option<(Uuid, Instant)>,
    error: Option<&'static str>,
    ratings: Ratings,
}

#[derive(Hash, Clone, Copy, PartialEq, Eq)]
enum Location {
    Resident(Uuid),
    Group(Uuid),
    Classified(Uuid),
    Parcel(Uuid),
    Event(u32),
}

fn location(global: DVec3, region: &str, desc: &str) -> Option<Value> {
    if !global.is_finite() || global.x < 0. || global.y < 0. || region.is_empty() {
        return None;
    }
    let grid = [(global.x / 256.).floor() as u32, (global.y / 256.).floor() as u32];
    let p = [
        global.x.rem_euclid(256.).floor(),
        global.y.rem_euclid(256.).floor(),
        global.z.clamp(0., 4096.).round(),
    ];
    Some(json!({"region":region,"grid":grid,"position":p,"description":desc.chars().take(512).collect::<String>()}))
}

// Native Search's rating boxes only narrow AgentAccess. A request
// cannot increase account access or override the preferred maturity.
fn ratings(input: &Value, access: AgentAccess) -> Ratings {
    Ratings {
        pg: input["general"] != false,
        mature: input["moderate"] == true && access.can_access_mature(),
        adult: input["adult"] == true && access.can_access_adult(),
    }
}

fn land_filter(input: &Value) -> LandFilter {
    let limit = |value: &Value| value.as_i64().and_then(|n| i32::try_from(n).ok()).filter(|n| *n >= 0);
    let price = limit(&input["maxPrice"]);
    let area = limit(&input["minArea"]);
    LandFilter {
        kind: LandKind::from_setting(input["kind"].as_u64().and_then(|n| u8::try_from(n).ok()).unwrap_or_default()),
        sort: match input["order"].as_str() {
            Some("price") => LandSort::Price,
            Some("area") => LandSort::Area,
            Some("unit") => LandSort::PerMeter,
            _ => LandSort::Name,
        },
        ascending: input["ascending"] == true,
        limit_price: price.is_some(),
        limit_area: area.is_some(),
        price: price.unwrap_or_default(),
        area: area.unwrap_or_default(),
    }
}

impl Directory {
    fn add(&mut self, name: &str, info: &str, action: Location, stats: Value) {
        // Land replies can include auctions outside the normal page.
        // Keep the browser response bounded even on a malformed grid.
        let limit = if self.land.is_some() {
            2 * RESULT_PAGE_SIZE
        } else {
            RESULT_PAGE_SIZE
        };
        if name.trim().is_empty() || self.rows.len() >= limit {
            return;
        }
        let person = if let Location::Resident(id) = action { Some(id) } else { None };
        let token = Uuid::new_v4();
        self.actions.insert(token, action);
        self.rows.push(json!({"name":name.chars().take(255).collect::<String>(),"info":info.chars().take(256).collect::<String>(),"target":token,"person":person,"stats":stats}));
    }

    pub fn event(&mut self, event: &NetEvent) {
        match event {
            NetEvent::LoggedIn(login) => {
                *self = Self::default();
                // As in World::classified_categories, use the current grid's list.
                self.classifieds = login.raw["classified_categories"]
                    .as_array()
                    .iter()
                    .filter_map(|c| {
                        let id = c["category_id"].as_i32();
                        let name = c["category_name"].to_string_value();
                        (id > 0 && !name.trim().is_empty()).then(|| (id as u32, name.chars().take(96).collect()))
                    })
                    .take(128)
                    .collect();
                self.classifieds.sort();
            }
            NetEvent::LoggedOut | NetEvent::Disconnected { .. } | NetEvent::LoginCanceled => *self = Self::default(),
            NetEvent::DirReply(r) if !self.query.is_nil() && r.query_id == self.query => {
                self.answered = true;
                let status = r.status.unwrap_or_default();
                if status & (search::status::BANNED_WORD | search::status::SEARCH_DISABLED) != 0 {
                    self.error = Some("The directory declined this search.");
                    return;
                }
                if status & search::status::SHORT_STRING != 0 {
                    self.error = Some("Enter a longer search term.");
                    return;
                }
                // world::search::List::reply counts the extra row before
                // excluding invalid keys and applying local maturity filters.
                let keep = if matches!(&r.rows, DirRows::Land(_)) {
                    r.rows.len()
                } else {
                    RESULT_PAGE_SIZE.saturating_sub(self.received)
                };
                self.received = self.received.saturating_add(r.rows.len());
                match &r.rows {
                    DirRows::People(rows) => {
                        for v in rows.iter().take(keep) {
                            if !v.id.is_nil() {
                                let name = if v.last_name.is_empty() || v.last_name == "Resident" {
                                    v.first_name.clone()
                                } else {
                                    format!("{} {}", v.first_name, v.last_name)
                                };
                                self.add(&name, "Resident", Location::Resident(v.id), Value::Null);
                            }
                        }
                    }
                    DirRows::Groups(rows) => {
                        for v in rows.iter().take(keep) {
                            if !v.id.is_nil() {
                                self.add(
                                    &v.name,
                                    &format!("{} members", v.members),
                                    Location::Group(v.id),
                                    json!({"members":v.members}),
                                );
                            }
                        }
                    }
                    DirRows::Places(rows) => {
                        for v in rows.iter().take(keep) {
                            if !v.parcel.is_nil() {
                                self.add(
                                    &v.name,
                                    &format!("Traffic {:.0}", v.dwell),
                                    Location::Parcel(v.parcel),
                                    json!({"traffic":v.dwell.round(),"auction":v.auction,"sale":v.for_sale}),
                                );
                            }
                        }
                    }
                    DirRows::Land(rows) => {
                        for v in rows.iter().take(keep) {
                            if !v.parcel.is_nil()
                                && self
                                    .land
                                    .as_ref()
                                    .is_some_and(|filter| search::land_row_kept(filter, v.price, v.area))
                            {
                                self.add(
                                    &v.name,
                                    &format!("{} m² · L${}", v.area, v.price),
                                    Location::Parcel(v.parcel),
                                    json!({"area":v.area,"price":v.price,"auction":v.auction,"sale":v.for_sale}),
                                );
                            }
                        }
                    }
                    DirRows::Events(rows) => {
                        for v in rows.iter().take(keep) {
                            if search::event_row_kept(self.ratings, v.owner, v.flags) {
                                self.add(&v.name, &v.date, Location::Event(v.id), json!({"starts":v.unix_time,
                                    "rating":if v.flags & search::event_flags::ADULT!=0 {42}else if v.flags & search::event_flags::MATURE!=0 {21}else{13}}));
                            }
                        }
                    }
                    DirRows::Classifieds(rows) => {
                        for v in rows.iter().take(keep) {
                            if !v.id.is_nil() && self.classified_allowed(v.flags) {
                                self.add(
                                    &v.name,
                                    &format!("Classified · L${}", v.price),
                                    Location::Classified(v.id),
                                    json!({"price":v.price,"created":v.creation_date,"expires":v.expiration_date}),
                                );
                            }
                        }
                    }
                }
            }
            NetEvent::ParcelInfo(p) => {
                // ParcelSummary flags, as used by the native place card.
                // Show only summaries covered by the current rating boxes.
                let (rating, allowed) = if p.flags & 2 != 0 {
                    (42, self.ratings.adult)
                } else if p.flags & 1 != 0 {
                    (21, self.ratings.mature)
                } else {
                    (13, self.ratings.pg)
                };
                let key = Location::Parcel(p.id);
                if self.expected(key) {
                    if !allowed {
                        self.details.insert(key, Value::Null);
                    } else if let Some(details) = self.reply(key, p.global, &p.sim_name, &p.desc) {
                        details["parcel"] = json!({"rating":rating,"area":p.actual_area,"billable":p.billable_area,
                            "traffic":p.dwell.round(),"price":p.sale_price,"auction":p.auction_id>0});
                    }
                }
            }
            NetEvent::EventInfo(e) if search::event_row_kept(self.ratings, e.creator, e.flags) => {
                let key = Location::Event(e.id);
                if let Some(details) = self.reply(key, e.global, &e.sim_name, &e.desc) {
                    details["event"] = json!({"date":e.date.chars().take(100).collect::<String>(),"duration":e.duration,"fee":e.cover,"starts":e.date_utc,
                        "category":e.category.chars().take(100).collect::<String>()});
                }
            }
            NetEvent::ClassifiedInfo(c) if self.classified_allowed(c.flags) => {
                let key = Location::Classified(c.id);
                if self.expected(key) {
                    let category = self
                        .classifieds
                        .iter()
                        .find(|(id, _)| *id == c.category)
                        .map(|(_, name)| name.clone());
                    if let Some(details) = self.reply(key, c.pos_global, &c.sim_name, &c.desc) {
                        details["classified"] = json!({"category":category,"place":c.parcel_name.chars().take(128).collect::<String>(),
                            "created":c.creation_date,"expires":c.expiration_date,"rating":if classified_flags::is_mature(c.flags){21}else{13}});
                    }
                }
            }
            // Public directory previews only, never the profile's notes,
            // hidden age, online state, image IDs or membership powers.
            NetEvent::AvatarProfile(p) if self.expected(Location::Resident(p.id)) => {
                self.details.insert(
                    Location::Resident(p.id),
                    json!({"description":p.sl_about.chars().take(2048).collect::<String>()}),
                );
            }
            NetEvent::GroupProfile(g) if self.expected(Location::Group(g.id)) => {
                self.details.insert(
                    Location::Group(g.id),
                    json!({"description":g.charter.chars().take(2048).collect::<String>(),
                    "fee":g.membership_fee,"open":g.open_enrollment,"roles":g.roles}),
                );
            }
            _ => {}
        }
    }
    fn classified_allowed(&self, flags: u8) -> bool {
        if classified_flags::is_mature(flags) {
            self.ratings.mature
        } else {
            self.ratings.pg
        }
    }
    fn expected(&self, key: Location) -> bool {
        self.selected
            .is_some_and(|(token, at)| at.elapsed() < Duration::from_secs(8) && self.actions.get(&token) == Some(&key))
    }
    fn reply(&mut self, a: Location, p: DVec3, name: &str, desc: &str) -> Option<&mut Value> {
        if !self.expected(a) {
            return None;
        }
        self.details.insert(a, location(p, name, desc)?);
        self.details.get_mut(&a)
    }
    pub fn read(&mut self, net: &NetClient, args: &Value, access: AgentAccess) -> ResultValue {
        let input = &args["input"];
        if input["options"] == true {
            return Ok(json!({"moderate":access.can_access_mature(),"adult":access.can_access_adult(),"classifieds":self.classifieds}));
        }
        if let Some(ticket) = input["ticket"].as_str()
            && Uuid::parse_str(ticket).ok() != Some(self.ticket)
        {
            return Err("The directory search changed. Search again.");
        }
        if let Some(value) = args["target"].as_str() {
            let key = Uuid::parse_str(value).map_err(|_| "Invalid search selection")?;
            let action = *self.actions.get(&key).ok_or("Search changed. Select the location again.")?;
            if let Some(details) = self.details.get(&action) {
                return if matches!(action, Location::Resident(_) | Location::Group(_)) {
                    Ok(json!({"preview":details}))
                } else {
                    Ok(json!({"location":details}))
                };
            }
            if self.selected.is_none_or(|(token, _)| token != key) {
                // Same selected-item requests as world::search::Search::select.
                net.send(match action {
                    Location::Group(id) => NetCommand::GroupProfileRequest(id),
                    Location::Resident(id) => NetCommand::RequestProfile(id),
                    Location::Classified(id) => NetCommand::ClassifiedInfoRequest(id),
                    Location::Parcel(id) => NetCommand::ParcelInfoRequest(id),
                    Location::Event(id) => NetCommand::EventInfoRequest(id),
                });
                self.selected = Some((key, Instant::now()));
            }
            return Ok(json!({"pending":self.selected.is_some_and(|(_,t)|t.elapsed()<Duration::from_secs(6))}));
        }
        if args["refresh"] == true {
            if self.started.is_some_and(|t| t.elapsed() < Duration::from_millis(500)) {
                return Err("Wait a moment before starting another search");
            }
            let text = args["query"].as_str().unwrap_or("").trim();
            if text.len() > 180 || text.chars().any(char::is_control) {
                return Err("Invalid search");
            }
            let ratings = ratings(input, access);
            let category = input["category"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or_default();
            let place = if (1..=14).contains(&category) {
                category as i8
            } else {
                search::PLACE_CATEGORY_ANY
            };
            let event = if matches!(category,18..=20|22..=30) { category } else { 0 };
            let classified = if self.classifieds.iter().any(|(id, _)| *id == category) {
                category
            } else {
                0
            };
            let mode = input["day"]
                .as_i64()
                .filter(|n| (-30..=365).contains(n))
                .map_or(EventsMode::Current, |day| EventsMode::Day(day as i32));
            let maturity = match input["maturity"].as_u64() {
                Some(42) => search::SIM_ACCESS_ADULT,
                Some(21) => search::SIM_ACCESS_MATURE,
                _ => search::SIM_ACCESS_PG,
            };
            let query = match args["category"].as_str() {
                Some("people") => match search::people_query(text) {
                    Ok(PeopleSearch::Query(q)) => Ok(q),
                    _ => return Err("Enter a resident name with at least three characters"),
                },
                Some("groups") => search::groups_query(text, maturity, access),
                Some("places") => search::places_query(text, ratings, place, access),
                Some("land") => search::land_query(ratings, land_filter(input), access),
                Some("events") => search::events_query(text, ratings, mode, event, access),
                Some("classifieds") => search::classifieds_query(text, ratings, classified),
                _ => return Err("Select a directory category"),
            }
            .map_err(|e| match e {
                search::QueryError::NoContent => "Choose at least one available maturity rating.",
                search::QueryError::TooShort => "Use a search term of at least three characters",
            })?;
            let start = args["offset"].as_i64().unwrap_or_default().clamp(0, 10000) as i32;
            *self = Self {
                query: Uuid::new_v4(),
                ticket: Uuid::new_v4(),
                classifieds: std::mem::take(&mut self.classifieds),
                started: Some(Instant::now()),
                ratings,
                land: (args["category"] == "land").then(|| land_filter(input)),
                ..Self::default()
            };
            net.send(NetCommand::DirQuery {
                id: self.query,
                start,
                query,
            });
        }
        let pending = self
            .started
            .is_some_and(|t| t.elapsed() < Duration::from_secs(if self.answered { 2 } else { 7 }))
            && self.error.is_none();
        if !self.answered && !pending {
            self.error = Some("The directory did not reply.");
        }
        Ok(
            json!({"rows":self.rows,"ticket":self.ticket.to_string(),"pending":pending,"error":self.error,"next":self.received>RESULT_PAGE_SIZE}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_cannot_raise_maturity_or_send_invalid_land_limits() {
        let access = AgentAccess::default();
        assert_eq!(ratings(&json!({"moderate":true,"adult":true}), access), Ratings::default());
        assert!(!ratings(&json!({"general":false,"adult":true}), access).any());
        let filter = land_filter(&json!({"maxPrice":-1,"minArea":512,"order":"unit","kind":3}));
        assert!(!filter.limit_price && filter.limit_area);
        assert_eq!(filter.area, 512);
        assert_eq!(filter.kind, LandKind::Estate);
        assert_eq!(filter.sort, LandSort::PerMeter);
    }
    #[test]
    fn directory_pagination_counts_filtered_rows_without_showing_next_page() {
        let query = Uuid::new_v4();
        let mut directory = Directory {
            query,
            ..Directory::default()
        };
        let event = search::EventRow {
            owner: Uuid::new_v4(),
            name: "Example".into(),
            id: 9,
            date: "SLT".into(),
            unix_time: 1234,
            flags: 0,
        };
        let mut rows = vec![event.clone(); RESULT_PAGE_SIZE];
        rows[1].flags = search::event_flags::ADULT;
        directory.event(&NetEvent::DirReply(Box::new(search::DirReply {
            query_id: query,
            status: None,
            rows: DirRows::Events(rows),
        })));
        assert_eq!(directory.rows.len(), RESULT_PAGE_SIZE - 1);
        assert_eq!(directory.rows[0]["stats"]["starts"], 1234);
        directory.event(&NetEvent::DirReply(Box::new(search::DirReply {
            query_id: query,
            status: None,
            rows: DirRows::Events(vec![event]),
        })));
        assert_eq!(directory.received, RESULT_PAGE_SIZE + 1);
        assert_eq!(directory.rows.len(), RESULT_PAGE_SIZE - 1);
    }
    #[test]
    fn accepts_only_selected_parcel_and_converts_to_local_coordinates() {
        let mut search = Directory::default();
        let id = Uuid::new_v4();
        let point = DVec3::new(1285., 2067., 55.);
        let _ = search.reply(Location::Parcel(id), point, "Example", "Test");
        assert!(search.details.is_empty());
        search.add("Example", "", Location::Parcel(id), Value::Null);
        let _ = search.reply(Location::Parcel(id), point, "Example", "Test");
        assert!(search.details.is_empty());
        let token = *search.actions.keys().next().expect("selected");
        search.selected = Some((token, Instant::now()));
        let _ = search.reply(Location::Parcel(id), point, "Example", "Test");
        assert_eq!(search.details[&Location::Parcel(id)]["position"], json!([5., 19., 55.]));
        assert_eq!(search.details[&Location::Parcel(id)]["grid"], json!([5, 8]));
        assert!(!search.rows[0].to_string().contains(&id.to_string()));
        let parcel = aurora_net::ParcelSummary {
            id,
            global: point,
            sim_name: "Example".into(),
            actual_area: 512,
            flags: 0,
            snapshot: Uuid::new_v4(),
            ..Default::default()
        };
        search.event(&NetEvent::ParcelInfo(Box::new(parcel.clone())));
        let details = &search.details[&Location::Parcel(id)];
        assert_eq!(details["parcel"]["area"], 512);
        assert!(!details.to_string().contains(&parcel.snapshot.to_string()));
        search.event(&NetEvent::ParcelInfo(Box::new(aurora_net::ParcelSummary { flags: 2, ..parcel })));
        assert!(search.details[&Location::Parcel(id)].is_null());
    }
}
