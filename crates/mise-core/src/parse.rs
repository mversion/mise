use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Quantity {
    pub min: f64,
    pub max: Option<f64>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Ingredient {
    pub raw: String,
    pub qty: Option<Quantity>,
    pub unit: Option<String>,
    pub item: String,
    pub note: Option<String>,
    /// The same amount in another measure, when the line gives one:
    /// "¾ cup (180mL) warm milk" keeps 180 ml here.
    pub alt: Option<Amount>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Amount {
    pub qty: Quantity,
    pub unit: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Timer {
    pub label: String,
    pub min_seconds: u32,
    pub max_seconds: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Temperature {
    pub value: f64,
    /// "C" or "F"
    pub unit: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Repeat {
    pub min: u32,
    pub max: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Step {
    pub text: String,
    /// Component this step belongs to (by name), if known.
    pub section: Option<String>,
    pub timers: Vec<Timer>,
    pub temperature: Option<Temperature>,
    pub repeat: Option<Repeat>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Component {
    pub name: String,
    /// false when the parser made the name up ("Ingredients 1")
    pub named: bool,
    pub ingredients: Vec<Ingredient>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Link {
    pub url: String,
    pub title: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct ParsedRecipe {
    pub title: Option<String>,
    pub components: Vec<Component>,
    pub steps: Vec<Step>,
    pub equipment: Vec<String>,
    pub prep: Vec<String>,
    pub links: Vec<Link>,
}

// ---------------------------------------------------------------- patterns

const QTY: &str = r"(?:\d+\s+\d+/\d+|\d+/\d+|\d+(?:[.,]\d+)?|an?|one|two|three|four|five|six|half)";

const UNIT: &str = r"(?:table\s*spoons?|tablespoons?|tbsps?|tbs|tbl|tea\s*spoons?|teaspoons?|tsps?|bar\s*spoons?|barspoons?|kilograms?|kg|milligrams?|mg|grams?|gr|g|millilit(?:re|er)s?|ml|centilit(?:re|er)s?|cl|lit(?:re|er)s?|l|cups?|fl\.?\s*oz|ounces?|oz|pounds?|lbs?|pinch(?:es)?|dash(?:es)?|splash(?:es)?|drops?|bulbs?|cloves?|slices?|sprigs?|leaves|leaf|handfuls?|cans?|tins?|bunch(?:es)?|sticks?|pieces?|parts?|shots?)";

static RE_QTY_FIRST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^(?P<q1>{QTY})(?:\s*(?:-|–|to)\s*(?P<q2>{QTY}))?\s*(?:(?P<unit>{UNIT})\.?\b)?\s*(?:of\s+)?(?P<rest>.+)$"
    ))
    .unwrap()
});

static RE_ITEM_FIRST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^(?P<item>[a-z][a-z' ]{{1,30}}?)\s+(?P<q1>{QTY})(?:\s*(?:-|–|to)\s*(?P<q2>{QTY}))?\s*(?P<unit>{UNIT})\.?\b\s*(?P<note>.*)$"
    ))
    .unwrap()
});

static RE_TO_TASTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?P<item>.+?)[,\s]+(?P<note>to taste|as needed|for garnish|to garnish|to serve|for serving|optional)\.?$").unwrap()
});

static RE_DURATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?P<a>\d+(?:[.,]\d+)?|half an?|an?|one|two|three)\s*(?:(?:-|–|to)\s*(?P<b>\d+(?:[.,]\d+)?))?\s*(?P<u>seconds?|secs?|minutes?|mins?|hours?|hrs?|hr)\b").unwrap()
});

static RE_TEMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?P<v>\d{2,3})\s*(?:°\s*(?P<u1>[cf])\b|degrees?(?:\s+(?P<u2>celsius|fahrenheit|c|f)\b)?|(?P<u3>celsius|fahrenheit)\b)").unwrap()
});

static RE_REPEAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?P<a>\d+)\s*(?:(?:-|–|to)\s*(?P<b>\d+)\s*)?times\b|(?:^|\s)[x×]\s*(?P<c>\d+)\b").unwrap()
});

static RE_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"https?://\S+").unwrap());

static RE_DATE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:mon|tues|wednes|thurs|fri|satur|sun)day,?\s+)?\d{1,2}\s+(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*,?\s+\d{4}(?:\s+\d{1,2}:\d{2}\s*(?:am|pm)?)?$|^\d{1,2}:\d{2}\s*(?:am|pm)?$").unwrap()
});

static RE_SECTION_HINT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<name>[A-Za-z][A-Za-z ]{1,24}?)\s+[-–:]\s+(?P<rest>.+)$").unwrap()
});

const VERBS: &[&str] = &[
    "add", "allow", "bake", "beat", "blend", "boil", "bring", "brush", "build", "chill", "chop",
    "combine", "cook", "cool", "cover", "cut", "dimple", "dissolve", "divide", "drain", "drizzle",
    "dust", "fill", "fold", "fry", "garnish", "grate", "grease", "grill", "heat", "knead", "layer",
    "leave", "let", "line", "melt", "mix", "muddle", "oil", "place", "pour", "preheat", "press",
    "prove", "proof", "put", "remove", "rest", "roast", "roll", "rub", "season", "serve", "set",
    "shake", "shape", "sift", "simmer", "slice", "spoon", "spread", "sprinkle", "squeeze", "stir",
    "strain", "stretch", "swirl", "take", "toss", "top", "transfer", "turn", "wait", "whisk", "wrap",
];

const PREP_WORDS: &[&str] = &[
    "chopped", "minced", "diced", "sliced", "grated", "softened", "melted", "crushed", "fresh",
    "finely", "roughly", "peeled", "zested", "juiced", "toasted", "ground",
];

const EQUIPMENT: &[(&str, &str)] = &[
    (r"\btrays?\b", "Baking tray"),
    (r"\b(?:tin\s*foil|tinfoil|alu(?:minium|minum)?\s*foil|foil)\b", "Tin foil"),
    (r"\bblend(?:er|ed|ing)?\b", "Blender"),
    (r"\b(?:oven|bake|baking|preheat|roast)\b", "Oven"),
    (r"\bbowl\b|^mix\b|\band mix\b", "Mixing bowl"),
    (r"\bwhisk\b", "Whisk"),
    (r"\b(?:stand\s*)?mixer\b", "Stand mixer"),
    (r"\b(?:sift|sifting|sieve)\b", "Sieve"),
    (r"\b(?:frying\s*pan|skillet|pan)\b", "Pan"),
    (r"\b(?:pot|saucepan)\b", "Saucepan"),
    (r"\b(?:baking|parchment)\s*paper\b", "Baking paper"),
    (r"\brolling\s*pin\b", "Rolling pin"),
    (r"\bshake\b|\bshaker\b", "Cocktail shaker"),
    (r"\bstrain(?:er)?\b", "Strainer"),
    (r"\bjigger\b", "Jigger"),
    (r"\bmuddl(?:e|er)\b", "Muddler"),
    (r"\bbar\s*spoon\b|\bstir\b.*\bice\b", "Bar spoon"),
    (r"\bcoupe\b", "Coupe glass"),
    (r"\b(?:rocks|old fashioned)\s*glass\b", "Rocks glass"),
    (r"\bhighball\b", "Highball glass"),
    (r"\bmartini\s*glass\b", "Martini glass"),
];

static RE_EQUIPMENT: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    EQUIPMENT
        .iter()
        .map(|(p, name)| (Regex::new(&format!("(?i){p}")).unwrap(), *name))
        .collect()
});

// ---------------------------------------------------------------- helpers

fn normalise(text: &str) -> String {
    text.replace('\u{a0}', " ")
        .replace('½', " 1/2")
        .replace('⅓', " 1/3")
        .replace('⅔', " 2/3")
        .replace('¼', " 1/4")
        .replace('¾', " 3/4")
        .replace('⅛', " 1/8")
        .replace('\r', "")
}

fn first_word(line: &str) -> String {
    let lower = line.to_lowercase();
    let mut words = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let mut w = words.next().unwrap_or("").to_string();
    if w == "and" || w == "then" || w == "now" {
        w = words.next().unwrap_or("").to_string();
    }
    w
}

fn starts_with_verb(line: &str) -> bool {
    VERBS.contains(&first_word(line).as_str())
}

fn parse_number(s: &str) -> Option<f64> {
    let s = s.trim().to_lowercase();
    match s.as_str() {
        "a" | "an" | "one" => return Some(1.0),
        "two" => return Some(2.0),
        "three" => return Some(3.0),
        "four" => return Some(4.0),
        "five" => return Some(5.0),
        "six" => return Some(6.0),
        "half" | "half a" | "half an" => return Some(0.5),
        _ => {}
    }
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() == 2 {
        return Some(parse_number(parts[0])? + parse_number(parts[1])?);
    }
    if let Some((n, d)) = s.split_once('/') {
        let (n, d): (f64, f64) = (n.trim().parse().ok()?, d.trim().parse().ok()?);
        return (d != 0.0).then(|| (n / d * 1000.0).round() / 1000.0);
    }
    s.replace(',', ".").parse().ok()
}

fn canonical_unit(u: &str) -> String {
    let u = u.to_lowercase().replace(['.', ' '], "");
    let c = match u.as_str() {
        x if x.starts_with("tablesp") || x.starts_with("tbs") || x == "tbl" => "tbsp",
        x if x.starts_with("teasp") || x.starts_with("tsp") => "tsp",
        x if x.starts_with("barsp") => "barspoon",
        x if x.starts_with("kilogram") || x == "kg" => "kg",
        x if x.starts_with("milligram") || x == "mg" => "mg",
        x if x.starts_with("gram") || x == "gr" || x == "g" => "g",
        x if x.starts_with("millilit") || x == "ml" => "ml",
        x if x.starts_with("centilit") || x == "cl" => "cl",
        x if x.starts_with("lit") || x == "l" => "l",
        x if x.starts_with("cup") => "cup",
        x if x.starts_with("floz") => "fl oz",
        x if x.starts_with("ounce") || x == "oz" => "oz",
        x if x.starts_with("pound") || x.starts_with("lb") => "lb",
        x if x.starts_with("pinch") => "pinch",
        x if x.starts_with("dash") => "dash",
        x if x.starts_with("splash") => "splash",
        x if x.starts_with("drop") => "drop",
        x if x.starts_with("bulb") => "bulb",
        x if x.starts_with("clove") => "clove",
        x if x.starts_with("slice") => "slice",
        x if x.starts_with("sprig") => "sprig",
        "leaf" | "leaves" => "leaf",
        x if x.starts_with("handful") => "handful",
        x if x.starts_with("can") || x.starts_with("tin") => "can",
        x if x.starts_with("bunch") => "bunch",
        x if x.starts_with("stick") => "stick",
        x if x.starts_with("piece") => "piece",
        x if x.starts_with("part") => "part",
        x if x.starts_with("shot") => "shot",
        other => other,
    };
    c.to_string()
}

/// Split "chopped Parsley (fresh), finely" into item "Parsley" and a note.
fn split_item_note(rest: &str, extra_note: Option<&str>) -> (String, Option<String>) {
    let mut notes: Vec<String> = Vec::new();
    let mut item = rest.trim().to_string();

    // parenthetical notes, one group at a time: "(180mL) warm milk (110-120F)"
    // is two notes around the item, not one note from the first "(" to the last ")".
    while let Some(open) = item.find('(') {
        let mut depth = 0;
        let mut close = None;
        for (i, ch) in item[open..].char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(open + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else { break };
        let inner = item[open + 1..close].trim().trim_matches(|c| c == '(' || c == ')').trim().to_string();
        notes.push(inner);
        item = format!("{} {}", &item[..open], &item[close + 1..]);
    }
    // ", finely chopped"
    if let Some((head, tail)) = item.split_once(',') {
        notes.push(tail.trim().to_string());
        item = head.to_string();
    }
    // trailing "at room temperature"
    let lower = item.to_lowercase();
    if let Some(pos) = lower.find(" at room temp") {
        notes.push(item[pos..].trim().to_string());
        item = item[..pos].to_string();
    }
    // leading prep adjectives
    let mut words: Vec<&str> = item.split_whitespace().collect();
    let mut lead = Vec::new();
    while words.len() > 1 && PREP_WORDS.contains(&words[0].to_lowercase().as_str()) {
        lead.push(words.remove(0));
    }
    if !lead.is_empty() {
        notes.insert(0, lead.join(" ").to_lowercase());
    }
    if let Some(e) = extra_note {
        if !e.trim().is_empty() {
            notes.push(e.trim().to_string());
        }
    }
    let notes: Vec<String> = notes.into_iter().filter(|n| !n.is_empty()).collect();
    let item = words.join(" ").trim_matches(|c: char| c == '.' || c == ',' || c.is_whitespace()).to_string();
    (item, (!notes.is_empty()).then(|| notes.join(", ")))
}

static RE_AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)^(?P<q1>{QTY})(?:\s*(?:-|–|to)\s*(?P<q2>{QTY}))?\s*(?P<unit>{UNIT})\.?$")).unwrap()
});

/// Weights and volumes a recipe may give twice ("1 cup (240 ml)").
pub fn is_measure(unit: &str) -> bool {
    ["g", "kg", "mg", "ml", "cl", "l", "cup", "tbsp", "tsp", "fl oz", "oz", "lb"].contains(&unit)
}

fn is_metric(unit: &str) -> bool {
    ["g", "kg", "mg", "ml", "cl", "l"].contains(&unit)
}

/// Pull the other-measure amount out of the notes: "300g" next to "2½ cups".
fn take_alt(note: Option<String>, unit: Option<&str>) -> (Option<String>, Option<Amount>) {
    let Some(note) = note else { return (None, None) };
    let mut alt = None;
    let mut rest = Vec::new();
    for part in note.split(", ") {
        if alt.is_none() {
            if let Some(c) = RE_AMOUNT.captures(part.trim()) {
                let u = canonical_unit(c.name("unit").unwrap().as_str());
                let differs = unit.is_none_or(|m| !is_measure(m) || is_metric(m) != is_metric(&u));
                if is_measure(&u) && differs {
                    if let Some(qty) = qty_from(c.name("q1"), c.name("q2")) {
                        alt = Some(Amount { qty, unit: u });
                        continue;
                    }
                }
            }
        }
        rest.push(part);
    }
    let rest = rest.join(", ");
    ((!rest.is_empty()).then_some(rest), alt)
}

fn is_time_unit(word: &str) -> bool {
    let w = word.to_lowercase();
    ["sec", "min", "hour", "hr", "time", "degree", "°"].iter().any(|p| w.starts_with(p))
}

fn qty_from(q1: Option<regex::Match>, q2: Option<regex::Match>) -> Option<Quantity> {
    let min = parse_number(q1?.as_str())?;
    let max = q2.and_then(|m| parse_number(m.as_str()));
    Some(Quantity { min, max })
}

/// Try to read a line as an ingredient. `in_list` allows bare item names
/// ("Ice", "Olive oil") when the surrounding block is an ingredient list.
pub fn parse_ingredient(line: &str, in_list: bool) -> Option<Ingredient> {
    let raw = normalise(line).trim().trim_start_matches(['-', '•', '*', '·']).trim().to_string();
    if raw.is_empty() || starts_with_verb(&raw) {
        return None;
    }

    if let Some(c) = RE_QTY_FIRST.captures(&raw) {
        let rest = c.name("rest").map(|m| m.as_str()).unwrap_or("");
        let first_rest_word = rest.split_whitespace().next().unwrap_or("");
        let number_led = c.name("q1").map(|m| m.as_str().chars().next().unwrap().is_ascii_digit()).unwrap_or(false);
        // "a" / "one" only count as quantities when a unit follows ("a pinch of salt")
        if !rest.is_empty() && !is_time_unit(first_rest_word) && (number_led || c.name("unit").is_some()) {
            let (item, note) = split_item_note(rest, None);
            if !item.is_empty() {
                let unit = c.name("unit").map(|u| canonical_unit(u.as_str()));
                let (note, alt) = take_alt(note, unit.as_deref());
                return Some(Ingredient {
                    qty: qty_from(c.name("q1"), c.name("q2")),
                    unit,
                    item,
                    note,
                    alt,
                    raw,
                });
            }
        }
    }

    if let Some(c) = RE_ITEM_FIRST.captures(&raw) {
        let (item, note) = split_item_note(c.name("item").unwrap().as_str(), c.name("note").map(|m| m.as_str()));
        let unit = c.name("unit").map(|u| canonical_unit(u.as_str()));
        let (note, alt) = take_alt(note, unit.as_deref());
        return Some(Ingredient { qty: qty_from(c.name("q1"), c.name("q2")), unit, item, note, alt, raw });
    }

    if let Some(c) = RE_TO_TASTE.captures(&raw) {
        let (item, _) = split_item_note(c.name("item").unwrap().as_str(), None);
        if item.split_whitespace().count() <= 5 {
            return Some(Ingredient {
                qty: None,
                unit: None,
                item,
                note: Some(c.name("note").unwrap().as_str().to_lowercase()),
                alt: None,
                raw,
            });
        }
    }

    // A bare item, maybe with a note in brackets: "Ice", "Egg wash (1 egg, beaten)".
    if in_list && !raw.ends_with(':') {
        let (item, note) = split_item_note(&raw, None);
        let words = item.split_whitespace().count();
        if (1..=4).contains(&words) && !RE_DURATION.is_match(&item) && !RE_TEMP.is_match(&item) {
            return Some(Ingredient { qty: None, unit: None, item, note, alt: None, raw });
        }
    }
    None
}

fn duration_seconds(amount: &str, unit: &str) -> Option<u32> {
    let a = parse_number(amount)?;
    let u = unit.to_lowercase();
    let mult = if u.starts_with('h') {
        3600.0
    } else if u.starts_with('m') {
        60.0
    } else {
        1.0
    };
    Some((a * mult).round() as u32)
}

fn short_label(text: &str) -> String {
    let t = text.trim().trim_end_matches('.');
    if t.chars().count() <= 48 {
        t.to_string()
    } else {
        format!("{}…", t.chars().take(46).collect::<String>().trim_end())
    }
}

/// Find timers, an oven temperature and repeats in one step's text.
pub fn parse_step(text: &str, section: Option<String>) -> Step {
    let label = short_label(text);
    let timers = RE_DURATION
        .captures_iter(text)
        .filter_map(|c| {
            let unit = c.name("u")?.as_str();
            let min = duration_seconds(c.name("a")?.as_str(), unit)?;
            let max = c.name("b").and_then(|b| duration_seconds(b.as_str(), unit));
            Some(Timer { label: label.clone(), min_seconds: min, max_seconds: max })
        })
        .collect();
    let temperature = RE_TEMP.captures(text).and_then(|c| {
        let v: f64 = c.name("v")?.as_str().parse().ok()?;
        let u = c
            .name("u1")
            .or(c.name("u2"))
            .or(c.name("u3"))
            .map(|m| m.as_str().to_lowercase());
        let unit = match u.as_deref() {
            Some(x) if x.starts_with('f') => "F",
            Some(_) => "C",
            None if v > 300.0 => "F",
            None => "C",
        };
        Some(Temperature { value: v, unit: unit.to_string() })
    });
    let repeat = RE_REPEAT.captures(text).and_then(|c| {
        if let Some(a) = c.name("a") {
            Some(Repeat {
                min: a.as_str().parse().ok()?,
                max: c.name("b").and_then(|b| b.as_str().parse().ok()),
            })
        } else {
            Some(Repeat { min: c.name("c")?.as_str().parse().ok()?, max: None })
        }
    });
    Step { text: text.trim().to_string(), section, timers, temperature, repeat }
}

fn looks_like_heading(line: &str) -> bool {
    let words = line.split_whitespace().count();
    let t = line.trim_end_matches(':');
    (1..=6).contains(&words)
        && t.len() <= 40
        && !starts_with_verb(t)
        && !RE_DURATION.is_match(t)
        && !t.chars().next().is_some_and(|c| c.is_ascii_digit())
}

fn push_unique(list: &mut Vec<String>, value: String) {
    if !list.iter().any(|v| v.eq_ignore_ascii_case(&value)) {
        list.push(value);
    }
}

// ---------------------------------------------------------------- parser

pub fn parse_recipe(text: &str) -> ParsedRecipe {
    let mut out = ParsedRecipe::default();
    let text = normalise(text);

    // 1. Lines, with URLs pulled out into links and date stamps dropped.
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if RE_DATE_LINE.is_match(line) {
            continue;
        }
        if let Some(m) = RE_URL.find(line) {
            let url = m.as_str().trim_end_matches([')', '.', ',']).to_string();
            let rest = RE_URL.replace_all(line, "").trim().trim_matches(['(', ')', '-', ':']).trim().to_string();
            let is_title = !rest.is_empty() && parse_ingredient(&rest, false).is_none() && !starts_with_verb(&rest);
            if !out.links.iter().any(|l| l.url == url) {
                out.links.push(Link { url, title: is_title.then(|| rest.clone()) });
            }
            if is_title || rest.is_empty() {
                continue;
            }
            lines.push(rest);
        } else {
            lines.push(line.to_string());
        }
    }

    // 2. Blocks separated by blank lines.
    let mut blocks: Vec<Vec<String>> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    for l in lines {
        if l.is_empty() {
            if !cur.is_empty() {
                blocks.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(l);
        }
    }
    if !cur.is_empty() {
        blocks.push(cur);
    }

    // 3. Title: a lone short line at the top that isn't an ingredient or step.
    if let Some(first) = blocks.first() {
        let candidate = &first[0];
        if first.len() == 1
            && candidate.split_whitespace().count() <= 8
            && parse_ingredient(candidate, false).is_none()
            && !starts_with_verb(candidate)
            && !RE_DURATION.is_match(candidate)
        {
            out.title = Some(candidate.trim_end_matches(':').to_string());
            blocks.remove(0);
        }
    }

    // 4. Walk the blocks.
    let mut unnamed = 0;
    let mut prev_block_had_ingredients = false;
    // (step index, hint name) for "Dough - stretch and fold" style lines
    let mut hints: Vec<(usize, String)> = Vec::new();
    // step index at which each component was created
    let mut component_created_at: Vec<usize> = Vec::new();

    for block in &blocks {
        let ingredient_count = block.iter().filter(|l| parse_ingredient(l, false).is_some()).count();
        let heading = (ingredient_count > 0
            && parse_ingredient(&block[0], false).is_none()
            && looks_like_heading(&block[0]))
        .then(|| block[0].trim_end_matches(':').trim().to_string());

        if ingredient_count > 0 {
            let body = if heading.is_some() { &block[1..] } else { &block[..] };
            let mostly_ingredients = ingredient_count * 2 >= body.len();
            let comp_idx = if let Some(name) = heading.clone() {
                out.components.push(Component { name, named: true, ingredients: vec![] });
                component_created_at.push(out.steps.len());
                out.components.len() - 1
            } else if prev_block_had_ingredients && !out.components.is_empty() {
                out.components.len() - 1
            } else {
                unnamed += 1;
                out.components.push(Component { name: format!("Ingredients {unnamed}"), named: false, ingredients: vec![] });
                component_created_at.push(out.steps.len());
                out.components.len() - 1
            };
            for line in body {
                if let Some(ing) = parse_ingredient(line, mostly_ingredients) {
                    out.components[comp_idx].ingredients.push(ing);
                } else {
                    let name = out.components[comp_idx].name.clone();
                    out.steps.push(parse_step(line, Some(name)));
                }
            }
            prev_block_had_ingredients = true;
        } else {
            let mut section = None;
            for (i, line) in block.iter().enumerate() {
                let mut text = line.as_str();
                if i == 0 {
                    if let Some(c) = RE_SECTION_HINT.captures(line) {
                        let name = c.name("name").unwrap().as_str().trim().to_string();
                        if !starts_with_verb(&name) {
                            hints.push((out.steps.len(), name.clone()));
                            section = Some(name);
                            text = c.name("rest").unwrap().as_str();
                        }
                    }
                }
                out.steps.push(parse_step(text, section.clone()));
            }
            prev_block_had_ingredients = false;
        }
    }

    // 5. A hint like "Dough - ..." names the latest unnamed component before it.
    for (step_idx, name) in hints {
        if out.components.iter().any(|c| c.name.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let target = (0..out.components.len())
            .rev()
            .find(|&i| !out.components[i].named && component_created_at[i] <= step_idx);
        if let Some(i) = target {
            let old = std::mem::replace(&mut out.components[i].name, name.clone());
            out.components[i].named = true;
            for s in out.steps.iter_mut() {
                if s.section.as_deref() == Some(old.as_str()) {
                    s.section = Some(name.clone());
                }
            }
        }
    }

    // 6. Before-you-start: equipment from steps, prep from ingredient notes.
    for s in &out.steps {
        for (re, name) in RE_EQUIPMENT.iter() {
            if re.is_match(&s.text) {
                push_unique(&mut out.equipment, name.to_string());
            }
        }
        if let (Some(t), true) = (&s.temperature, s.text.to_lowercase().contains("oven")) {
            if s.text.to_lowercase().contains("preheat") {
                push_unique(&mut out.prep, format!("Preheat oven to {}°{}", t.value, t.unit));
            }
        }
    }
    for c in &out.components {
        for i in &c.ingredients {
            let note = i.note.as_deref().unwrap_or("").to_lowercase();
            if note.contains("room temp") || note.contains("softened") {
                push_unique(&mut out.prep, format!("Take the {} out early so it's at room temperature", i.item.to_lowercase()));
            }
        }
    }

    out
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    const FOCACCIA: &str = "Garlic Focaccia
Tuesday, 21 April 2026 12:09 AM

This Garlic Butter Focaccia Will Change The Way You Bake Bread Forever! https://www.youtube.com/watch?v=abc123XYZ00

 500gr water
2 tea spoons yeast
1tbsp honey
1 teaspoon salt
3 table spoon extra virgin olive oil
Mix above

550gr flour
And mix

Cover rest for 30 minutes

Garlic sauce
2 bulbs of garlic (20-25 cloves)
Cover with olive oil. Tinfoil and cook for 180 Celsius for 1 hour

Dough - stretch and fold (4 to 5 times)
Rest 30 minutes
Stretch and fold
Rest 30 minutes
Stretch and fold
Rest for 30 minutes

Butter 100 grams at room temperature
Add garlic cloves after sifting the garlic from the oil
1 teaspoon garlic powder
Salt to taste
1/3 tea spoon black pepper
1 teaspoon chili flakes
2 tablespoon chopped Parsley
Pour garlic infused oil
Blend till smooth and creamy

Pour dough in well oiled tray and spread it out
Cover tray and let it rest for 1 hour
Drizzle Olive oil and dimple
Spread the garlic butter and dimple again
Preheat oven for 230 degrees
Bake it in oven 18-20 minutes
Brush more of the garlic butter";

    fn comp<'a>(r: &'a ParsedRecipe, name: &str) -> &'a Component {
        r.components.iter().find(|c| c.name == name).unwrap_or_else(|| {
            panic!("no component {name}: {:?}", r.components.iter().map(|c| &c.name).collect::<Vec<_>>())
        })
    }

    #[test]
    fn focaccia_title_and_link() {
        let r = parse_recipe(FOCACCIA);
        assert_eq!(r.title.as_deref(), Some("Garlic Focaccia"));
        assert_eq!(r.links.len(), 1);
        assert!(r.links[0].url.contains("youtube.com"));
        assert!(r.links[0].title.as_deref().unwrap().starts_with("This Garlic Butter Focaccia"));
    }

    #[test]
    fn focaccia_components() {
        let r = parse_recipe(FOCACCIA);
        let names: Vec<&str> = r.components.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["Dough", "Garlic sauce", "Ingredients 2"], "{}", serde_json::to_string_pretty(&r).unwrap());

        let dough = comp(&r, "Dough");
        let items: Vec<&str> = dough.ingredients.iter().map(|i| i.item.as_str()).collect();
        assert_eq!(items, vec!["water", "yeast", "honey", "salt", "extra virgin olive oil", "flour"]);
        assert_eq!(dough.ingredients[0].qty, Some(Quantity { min: 500.0, max: None }));
        assert_eq!(dough.ingredients[0].unit.as_deref(), Some("g"));
        assert_eq!(dough.ingredients[1].unit.as_deref(), Some("tsp"));
        assert_eq!(dough.ingredients[2].unit.as_deref(), Some("tbsp"));
        assert_eq!(dough.ingredients[4].unit.as_deref(), Some("tbsp"));

        let garlic = comp(&r, "Garlic sauce");
        assert_eq!(garlic.ingredients.len(), 1);
        assert_eq!(garlic.ingredients[0].item, "garlic");
        assert_eq!(garlic.ingredients[0].unit.as_deref(), Some("bulb"));
        assert_eq!(garlic.ingredients[0].note.as_deref(), Some("20-25 cloves"));

        let butter = comp(&r, "Ingredients 2");
        let items: Vec<&str> = butter.ingredients.iter().map(|i| i.item.as_str()).collect();
        assert_eq!(items, vec!["Butter", "garlic powder", "Salt", "black pepper", "chili flakes", "Parsley"]);
        assert_eq!(butter.ingredients[0].qty, Some(Quantity { min: 100.0, max: None }));
        assert_eq!(butter.ingredients[0].note.as_deref(), Some("at room temperature"));
        assert_eq!(butter.ingredients[2].note.as_deref(), Some("to taste"));
        assert_eq!(butter.ingredients[3].qty, Some(Quantity { min: 0.333, max: None }));
        assert_eq!(butter.ingredients[5].note.as_deref(), Some("chopped"));
    }

    #[test]
    fn focaccia_steps_timers_temps() {
        let r = parse_recipe(FOCACCIA);
        let find = |needle: &str| r.steps.iter().find(|s| s.text.contains(needle)).unwrap_or_else(|| panic!("no step {needle}"));

        assert_eq!(find("Cover rest").timers[0].min_seconds, 1800);
        let confit = find("Tinfoil");
        assert_eq!(confit.timers[0].min_seconds, 3600);
        assert_eq!(confit.temperature, Some(Temperature { value: 180.0, unit: "C".into() }));
        assert_eq!(confit.section.as_deref(), Some("Garlic sauce"));

        let fold = find("stretch and fold (4 to 5 times)");
        assert_eq!(fold.repeat, Some(Repeat { min: 4, max: Some(5) }));
        assert_eq!(fold.section.as_deref(), Some("Dough"));

        let bake = find("Bake it");
        assert_eq!(bake.timers[0].min_seconds, 18 * 60);
        assert_eq!(bake.timers[0].max_seconds, Some(20 * 60));
        assert_eq!(find("Preheat").temperature, Some(Temperature { value: 230.0, unit: "C".into() }));
        assert_eq!(find("let it rest for 1 hour").timers[0].min_seconds, 3600);

        let rests = r.steps.iter().filter(|s| s.timers.first().map(|t| t.min_seconds) == Some(1800)).count();
        assert_eq!(rests, 4, "cover-rest plus three fold rests");
    }

    #[test]
    fn focaccia_before_you_start() {
        let r = parse_recipe(FOCACCIA);
        for e in ["Mixing bowl", "Tin foil", "Oven", "Baking tray", "Blender", "Sieve"] {
            assert!(r.equipment.iter().any(|x| x == e), "missing {e}: {:?}", r.equipment);
        }
        assert!(r.prep.iter().any(|p| p.contains("butter") && p.contains("room temperature")), "{:?}", r.prep);
        assert!(r.prep.iter().any(|p| p.contains("230")), "{:?}", r.prep);
    }

    #[test]
    fn cocktail() {
        let r = parse_recipe(
            "Margarita\n\n50 ml tequila\n25ml Cointreau\n25 ml fresh lime juice\nSalt, for garnish\nIce\n\nShake hard with ice and strain into a chilled coupe",
        );
        assert_eq!(r.title.as_deref(), Some("Margarita"));
        let c = &r.components[0];
        let items: Vec<&str> = c.ingredients.iter().map(|i| i.item.as_str()).collect();
        assert_eq!(items, vec!["tequila", "Cointreau", "lime juice", "Salt", "Ice"]);
        assert_eq!(c.ingredients[2].note.as_deref(), Some("fresh"));
        for e in ["Cocktail shaker", "Strainer", "Coupe glass"] {
            assert!(r.equipment.iter().any(|x| x == e), "missing {e}: {:?}", r.equipment);
        }
    }

    #[test]
    fn quantities() {
        let i = parse_ingredient("1 1/2 cups plain flour", false).unwrap();
        assert_eq!(i.qty, Some(Quantity { min: 1.5, max: None }));
        assert_eq!(i.unit.as_deref(), Some("cup"));
        let i = parse_ingredient("½ tsp salt", false).unwrap();
        assert_eq!(i.qty, Some(Quantity { min: 0.5, max: None }));
        assert_eq!(i.unit.as_deref(), Some("tsp"));
        let i = parse_ingredient("a pinch of saffron", false).unwrap();
        assert_eq!(i.unit.as_deref(), Some("pinch"));
        assert_eq!(i.item, "saffron");
        let i = parse_ingredient("2-3 cloves garlic, minced", false).unwrap();
        assert_eq!(i.qty, Some(Quantity { min: 2.0, max: Some(3.0) }));
        assert_eq!(i.note.as_deref(), Some("minced"));
        assert!(parse_ingredient("Rest 30 minutes", false).is_none());

        // Two bracketed notes around the item, and the metric amount kept aside.
        let i = parse_ingredient("¾ cup (180mL) warm milk (110-120F)", true).unwrap();
        assert_eq!(i.qty, Some(Quantity { min: 0.75, max: None }));
        assert_eq!(i.unit.as_deref(), Some("cup"));
        assert_eq!(i.item, "warm milk");
        assert_eq!(i.note.as_deref(), Some("110-120F"));
        assert_eq!(i.alt, Some(Amount { qty: Quantity { min: 180.0, max: None }, unit: "ml".into() }));
        let i = parse_ingredient("4 tablespoons (57g) unsalted butter (room temp)", true).unwrap();
        assert_eq!((i.unit.as_deref(), i.item.as_str(), i.note.as_deref()), (Some("tbsp"), "unsalted butter", Some("room temp")));
        assert_eq!(i.alt.unwrap().unit, "g");
        let i = parse_ingredient("2½ cups (300g) bread flour, plus more for dusting", true).unwrap();
        assert_eq!(i.note.as_deref(), Some("plus more for dusting"));
        assert_eq!(i.alt.unwrap().qty.min, 300.0);
        // Same system twice is just a note.
        let i = parse_ingredient("200 g (7 oz) butter", true).unwrap();
        assert_eq!(i.alt.map(|a| a.unit), Some("oz".into()));
        let i = parse_ingredient("1 tbsp (15 ml) oil", true).unwrap();
        assert_eq!(i.alt.map(|a| a.unit), Some("ml".into()));
        let i = parse_ingredient("Egg wash (1 large egg plus 1 tablespoon water or milk, beaten)", true).unwrap();
        assert_eq!(i.item, "Egg wash");
        assert_eq!(i.note.as_deref(), Some("1 large egg plus 1 tablespoon water or milk, beaten"));
        assert!(parse_ingredient("30 minutes later, fold again", false).is_none());
    }
}
