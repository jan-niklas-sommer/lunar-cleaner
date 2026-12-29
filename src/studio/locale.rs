//! E170 read-only Studio catalogue proposals and strict preview formatter.
//! No locale Resource, Preferences write, main registration or network behavior.
//! E120 owns active language and authoritative formatting; callers choose locale.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA: u32 = 1;
pub const PROPOSALS: &str = include_str!("../../tools/studio/locale/catalog.toml");

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Language {
    #[default]
    De,
    En,
}
impl Language {
    pub fn from_code(code: &str) -> Result<Self, String> {
        match code {
            "de" => Ok(Self::De),
            "en" => Ok(Self::En),
            _ => Err(format!("Unsupported language {code}")),
        }
    }
    pub const fn code(self) -> &'static str {
        match self {
            Self::De => "de",
            Self::En => "en",
        }
    }
    pub const fn text<'a>(self,de:&'a str,en:&'a str)->&'a str{
        match self{Self::De=>de,Self::En=>en}
    }
    pub const fn other(self)->Self{match self{Self::De=>Self::En,Self::En=>Self::De}}
    /// Existing HUD numbers have no thousands separator; keep that exact
    /// readout shape while translating only the decimal punctuation.
    pub fn plain_decimal(self,value:f64,places:usize)->String{
        let places=places.min(12);
        group_num(&format!("{value:.places$}"),self,false)
    }
    /// Translate a *stable* catalogue identity, not an arbitrary message or
    /// a guessed name. Keep the actual canonical German supplied by the
    /// owner, and use the accepted E170 catalogue for English. Unknown keys
    /// never invent an item, price or translated gameplay identity.
    pub fn equipment_name(self,id:&str,canonical:&str)->String{
        if self==Self::De{return canonical.to_owned();}
        static NAMES:std::sync::OnceLock<BTreeMap<String,String>>=std::sync::OnceLock::new();
        let names=NAMES.get_or_init(||Catalog::proposals().map(|catalog|catalog.messages()
            .filter_map(|m|m.key.strip_prefix("catalog.").filter(|_|m.variables.is_empty())
                .map(|key|(key.to_owned(),m.en.clone()))).collect()).unwrap_or_default());
        names.get(id).cloned().unwrap_or_else(||canonical.to_owned())
    }
}
#[derive(Clone, Copy, Debug)]
pub enum MoneyStyle {
    Ledger,
    Balance,
    ExactPrice,
}
#[derive(Clone, Copy, Debug)]
pub enum Value<'a> {
    Text(&'a str), // localized word/phrase, provided by caller
    Raw(&'a str),  // opaque code, address, ID, or semantically formatted unit
    Int(i64),
    Number(f64),
    Money(f64, MoneyStyle),
}
#[derive(Deserialize, Debug)]
struct SourceCatalog {
    schema: u32,
    messages: Vec<Message>,
}
#[derive(Deserialize, Debug)]
pub struct Message {
    pub key: String,
    pub source_path: String,
    pub source_text: String,
    pub context: String,
    pub de: String,
    pub en: String,
    pub variables: BTreeMap<String, String>,
    pub control: bool,
    pub max_control_px: Option<f32>,
}
#[derive(Debug)]
pub struct Catalog {
    entries: BTreeMap<String, Message>,
}
fn valid_kind(kind: &str) -> bool {
    matches!(
        kind,
        "text"
            | "raw"
            | "int"
            | "money"
            | "decimal0"
            | "decimal1"
            | "decimal2"
            | "decimal3"
            | "signed1"
    )
}
fn identifier(k: &str) -> bool {
    let mut chars = k.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}
fn template_fields(template: &str) -> Result<BTreeSet<String>, String> {
    let mut rest = template;
    let mut result = BTreeSet::new();
    while let Some(at) = rest.find(['{', '}']) {
        if rest.as_bytes()[at] == b'}' {
            return Err("unexpected closing brace".into());
        }
        let (key, next) = rest[at + 1..]
            .split_once('}')
            .ok_or("unclosed placeholder")?;
        if !identifier(key) {
            return Err(format!("invalid placeholder {{{key}}}"));
        }
        result.insert(key.to_owned());
        rest = next;
    }
    Ok(result)
}
impl Catalog {
    pub fn proposals() -> Result<Self, String> {
        Self::parse(PROPOSALS)
    }
    pub fn parse(source: &str) -> Result<Self, String> {
        let file: SourceCatalog = toml::from_str(source).map_err(|e| e.to_string())?;
        if file.schema != SCHEMA {
            return Err(format!("Unsupported schema {}", file.schema));
        }
        let mut entries = BTreeMap::new();
        for row in file.messages {
            let k = &row.key;
            if !k.contains('.') || !k.split('.').all(identifier) {
                return Err(format!("Invalid key {k}"));
            }
            if !row.source_path.starts_with("src/")
                || row.source_path.contains("..")
                || row.source_text.is_empty()
                || row.context.is_empty()
                || !row.key.starts_with(&format!("{}.", row.context))
            {
                return Err(format!("{k}: missing or invalid source provenance"));
            }
            let declared: BTreeSet<_> = row.variables.keys().cloned().collect();
            if row.variables.values().any(|t| !valid_kind(t)) {
                return Err(format!("{k}: unknown value kind"));
            }
            for (lang, pattern) in [("de", &row.de), ("en", &row.en)] {
                let actual = template_fields(pattern).map_err(|e| format!("{k}/{lang}: {e}"))?;
                if actual != declared {
                    return Err(format!(
                        "{k}/{lang}: missing {:?}; undeclared {:?}",
                        declared.difference(&actual).collect::<Vec<_>>(),
                        actual.difference(&declared).collect::<Vec<_>>()
                    ));
                }
            }
            if row.control != row.max_control_px.is_some()
                || row
                    .max_control_px
                    .is_some_and(|v| !v.is_finite() || v < 44.)
            {
                return Err(format!("{k}: invalid control width"));
            }
            if entries.contains_key(k) {
                return Err(format!("Duplicate key {k}"));
            }
            entries.insert(k.to_owned(), row);
        }
        Ok(Self { entries })
    }
    pub fn messages(&self) -> impl Iterator<Item = &Message> {
        self.entries.values()
    }
    pub fn get(&self, key: &str) -> Result<&Message, String> {
        self.entries
            .get(key)
            .ok_or_else(|| format!("Missing locale key {key}"))
    }
    pub fn text(&self, key: &str, lang: Language) -> Result<String, String> {
        self.render(key, lang, &[])
    }
    pub fn render(
        &self,
        key: &str,
        lang: Language,
        args: &[(&str, Value<'_>)],
    ) -> Result<String, String> {
        let row = self.get(key)?;
        let mut actual = BTreeMap::new();
        for &(name, val) in args {
            if actual.insert(name, val).is_some() {
                return Err(format!("{key}: duplicate argument {name}"));
            }
        }
        let missing: Vec<_> = row
            .variables
            .keys()
            .filter(|n| !actual.contains_key(n.as_str()))
            .cloned()
            .collect();
        let extra: Vec<_> = actual
            .keys()
            .filter(|n| !row.variables.contains_key(**n))
            .copied()
            .collect();
        if !missing.is_empty() || !extra.is_empty() {
            return Err(format!(
                "{key}: missing variables {missing:?}; extra variables {extra:?}"
            ));
        }
        let formatted: BTreeMap<String, String> = row
            .variables
            .iter()
            .map(|(n, kind)| {
                format_value(actual[n.as_str()], kind, lang)
                    .map(|s| (n.clone(), s))
                    .map_err(|e| format!("{key}/{n}: {e}"))
            })
            .collect::<Result<_, _>>()?;
        let mut rest = match lang {
            Language::De => row.de.as_str(),
            Language::En => row.en.as_str(),
        };
        let mut out = String::new();
        while let Some(at) = rest.find('{') {
            out.push_str(&rest[..at]);
            let (name, next) = rest[at + 1..].split_once('}').ok_or("unclosed variable")?;
            out.push_str(formatted.get(name).ok_or("unresolved variable")?);
            rest = next;
        }
        out.push_str(rest);
        Ok(out)
    }
    /// A single event names the actual field; a batch event reports its count.
    /// No fabricated zero-field celebration.
    pub fn completed(&self, lang: Language, count: u32, field_id: u64) -> Result<String, String> {
        match count {
            0 => Err("completion notice requires at least one field".into()),
            1 => self.render(
                "hud.field.complete_one",
                lang,
                &[(
                    "id",
                    Value::Int(i64::try_from(field_id).map_err(|_| "field ID outside range")?),
                )],
            ),
            n => self.render(
                "hud.field.complete_many",
                lang,
                &[("count", Value::Int(n.into()))],
            ),
        }
    }
}
/// Presentation only: metric units and actual amounts are not converted across languages.
fn group_num(canonical: &str, lang: Language, group: bool) -> String {
    let (whole, frac) = canonical.split_once('.').unwrap_or((canonical, ""));
    let (sign, whole) = if whole.starts_with('-') || whole.starts_with('+') {
        whole.split_at(1)
    } else {
        ("", whole)
    };
    let mut result = sign.to_owned();
    for (i, c) in whole.chars().enumerate() {
        if group && i > 0 && (whole.len() - i) % 3 == 0 {
            result.push(if lang == Language::De { '.' } else { ',' })
        }
        result.push(c)
    }
    if !frac.is_empty() {
        result.push(if lang == Language::De { ',' } else { '.' });
        result.push_str(frac)
    }
    result
}
pub fn number(value: f64, places: usize, lang: Language) -> Result<String, String> {
    if !value.is_finite() || places > 12 {
        return Err("non-finite number or invalid precision".into());
    }
    Ok(group_num(&format!("{value:.places$}"), lang, true))
}
pub fn money(value: f64, style: MoneyStyle, lang: Language) -> Result<String, String> {
    if !value.is_finite() {
        return Err("non-finite money".into());
    }
    let amount = value.abs();
    // Distinct display semantics: the original ledger rounds for display, balance
    // must not advertise more funds than available, shop quote keeps fractions.
    // These are formatting adapters, not replacements for the host's affordability logic.
    let mut canonical = match style {
        MoneyStyle::Ledger => {
            let p = if amount >= 999.995 {
                0
            } else if amount >= 0.1 || amount < 1e-9 {
                2
            } else {
                (1. - amount.log10().floor()) as usize
            };
            let mut s = format!("{value:.p$}");
            if let Some(i) = s.find('.') {
                while s.len() > i + 3 && s.ends_with('0') {
                    s.pop();
                }
            }
            s
        }
        MoneyStyle::Balance => {
            let x = value.max(0.);
            let p = if x > 0. && x < 0.01 {
                ((-x.log10()).ceil() as usize + 1).clamp(4, 10)
            } else if x >= 100000. {
                0
            } else {
                2
            };
            let scale = 10f64.powi(p as i32);
            format!("{:.p$}", (x * scale + 1e-9).floor() / scale)
        }
        MoneyStyle::ExactPrice => {
            let p = if amount > 0. && amount < 0.01 {
                4.max((1. - amount.log10().floor()) as usize).min(10)
            } else {
                2
            };
            format!("{value:.p$}")
        }
    };
    if canonical.starts_with('-') && !canonical.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        canonical.remove(0);
    }
    Ok(group_num(&canonical, lang, true))
}
#[derive(Debug, Clone, Copy)]
pub enum MetricUnit {
    Area,
    Volume,
    Depth,
}
pub fn quantity(value: f64, unit: MetricUnit, lang: Language) -> Result<String, String> {
    if !value.is_finite() || value < 0. {
        return Err("invalid nonnegative quantity".into());
    }
    let (v, p, u) = match unit {
        MetricUnit::Area => {
            let cm2 = value * 10000.;
            if cm2 < 9999.5 {
                (cm2, usize::from(cm2 > 0. && cm2 < 9.95), "cm²")
            } else if value < 1_000_000. {
                (
                    value,
                    if value < 1000. {
                        2
                    } else if value < 10000. {
                        1
                    } else {
                        0
                    },
                    "m²",
                )
            } else {
                (value / 1_000_000., 4, "km²")
            }
        }
        MetricUnit::Volume => {
            let cm3 = value * 1_000_000.;
            if value == 0. {
                (0., 0, "m³")
            } else if cm3 < 1. {
                (value * 1_000_000_000., 0, "mm³")
            } else if cm3 < 999.5 {
                (cm3, usize::from(cm3 < 10.), "cm³")
            } else if value < 1. {
                (value * 1000., if value < 0.01 { 2 } else { 1 }, "L")
            } else if value < 1000. {
                (value, 2, "m³")
            } else {
                (value, 0, "m³")
            }
        }
        MetricUnit::Depth => {
            if value == 0. {
                (0., 0, "m")
            } else if value < 0.01 {
                (value * 1000., 0, "mm")
            } else if value < 1. {
                (value * 100., 1, "cm")
            } else {
                (value, 2, "m")
            }
        }
    };
    Ok(format!("{} {u}", number(v, p, lang)?))
}
fn format_value(v: Value<'_>, kind: &str, l: Language) -> Result<String, String> {
    match (kind, v) {
        ("text", Value::Text(v)) | ("raw", Value::Raw(v)) => Ok(v.to_owned()),
        ("int", Value::Int(v)) => Ok(v.to_string()), // IDs never get digit separators
        ("money", Value::Money(v, s)) => money(v, s, l),
        ("signed1", Value::Number(v)) if v.is_finite() => {
            Ok(group_num(&format!("{v:+.1}"), l, false))
        }
        (k, Value::Number(v)) if k.starts_with("decimal") => {
            number(v, k[7..].parse().map_err(|_| "invalid decimal kind")?, l)
        }
        _ => Err(format!("wrong value type: expected {kind}")),
    }
}

mod tests {
    use super::*;
    #[cfg_attr(test, test)]
    pub(super) fn all_keys_and_placeholders() {
        let c = Catalog::proposals().unwrap();
        assert!(c.messages().count() >= 350);
        for m in c.messages() {
            for l in [Language::De, Language::En] {
                let args = m
                    .variables
                    .iter()
                    .map(|(k, t)| {
                        (
                            k.as_str(),
                            match t.as_str() {
                                "raw" => Value::Raw("AB-12.345"),
                                "text" => Value::Text("Feuerstein und Stahl"),
                                "int" => Value::Int(1234),
                                "money" => Value::Money(1234.125, MoneyStyle::Ledger),
                                _ => Value::Number(12.25),
                            },
                        )
                    })
                    .collect::<Vec<_>>();
                assert!(c.render(&m.key, l, &args).is_ok(), "{}", m.key);
                if !args.is_empty() {
                    assert!(
                        c.render(&m.key, l, &args[1..])
                            .unwrap_err()
                            .contains("missing variables")
                    );
                }
            }
        }
    }
    #[cfg_attr(test, test)]
    pub(super) fn exact_missing_extra_duplicate_and_type() {
        let c = Catalog::proposals().unwrap();
        let key = "coop.invite.code";
        assert!(
            c.render(key, Language::En, &[])
                .unwrap_err()
                .contains("code")
        );
        assert!(
            c.render(key, Language::De, &[("code", Value::Text("AA"))])
                .is_err()
        );
        assert!(
            c.render(
                key,
                Language::De,
                &[("code", Value::Raw("AA")), ("code", Value::Raw("AB"))]
            )
            .is_err()
        );
        assert!(
            c.render(
                key,
                Language::En,
                &[("code", Value::Raw("X")), ("bogus", Value::Raw("X"))]
            )
            .is_err()
        );
        assert_eq!(
            c.render(
                key,
                Language::En,
                &[("code", Value::Raw("aB-_12.3{other}"))]
            )
            .unwrap(),
            "CODE  aB-_12.3{other}"
        );
        assert!(c.text("not.a.key", Language::En).is_err());
    }
    #[cfg_attr(test, test)]
    pub(super) fn plurals_and_unit_semantics() {
        let c = Catalog::proposals().unwrap();
        assert_eq!(c.completed(Language::De, 1, 77).unwrap(), "Feld 77 fertig!");
        assert_eq!(
            c.completed(Language::En, 1, 77).unwrap(),
            "Field 77 completed!"
        );
        assert_eq!(
            c.completed(Language::En, 2, 77).unwrap(),
            "2 fields completed!"
        );
        assert!(c.completed(Language::En, 0, 77).is_err());
        assert_eq!(number(9652.1, 1, Language::De).unwrap(), "9.652,1");
        assert_eq!(number(9652.1, 1, Language::En).unwrap(), "9,652.1");
        assert_eq!(
            quantity(0.0002, MetricUnit::Volume, Language::En).unwrap(),
            "200 cm³"
        );
        assert_eq!(
            quantity(0.000000625, MetricUnit::Volume, Language::En).unwrap(),
            "625 mm³"
        );
        assert_eq!(
            quantity(0.01, MetricUnit::Area, Language::En).unwrap(),
            "100 cm²"
        );
        assert_eq!(
            quantity(0.001, MetricUnit::Depth, Language::De).unwrap(),
            "1 mm"
        );
        assert_eq!(
            money(0.299, MoneyStyle::Balance, Language::En).unwrap(),
            "0.29"
        );
        assert_ne!(
            money(0.0002, MoneyStyle::ExactPrice, Language::De).unwrap(),
            "0,00"
        );
        assert!(quantity(f64::NAN, MetricUnit::Depth, Language::De).is_err());
    }
}

/// Runs the pure catalogue audit from the native example without creating a GPU window.
pub fn run_self_tests() {
    tests::all_keys_and_placeholders();
    tests::exact_missing_extra_duplicate_and_type();
    tests::plurals_and_unit_semantics();
    println!(
        "E170 Rust catalog self-test: all keys, exact missing/extra/duplicate/type, plural/quantity/number invariants passed"
    );
}

#[cfg(test)]
mod forest_language_regression{
    use super::*;
    #[test]
    fn actual_fourteen_catalogue_names_and_legacy_decimal_shape(){
        let catalogue=Catalog::proposals().unwrap();
        for id in ["atem","feuerstock","feuerzeug","sturmfeuerzeug","bunsenbrenner","unkrautbrenner",
            "doppel_unkrautbrenner","flammenwerfer","grosser_flammenwerfer","lava_gun","lavawerfer",
            "plasmapistole","plasmagewehr","plasmawerfer"]{
            let key=format!("catalog.{id}");
            let expected=catalogue.text(&key,Language::En).unwrap();
            assert_eq!(Language::En.equipment_name(id,"canonical"),expected);
            assert_eq!(Language::De.equipment_name(id,"canonical"),"canonical");
        }
        assert_eq!(Language::En.equipment_name("unknown-id","Original label"),"Original label");
        assert_eq!(Language::default(),Language::De);
        assert_eq!(Language::De.other().other(),Language::De);
        assert_eq!(Language::De.plain_decimal(9652.1,2),"9652,10");
        assert_eq!(Language::En.plain_decimal(9652.1,2),"9652.10");
    }
}
