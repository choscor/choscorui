use crate::dates::{date, time};
use crate::live::Place;
use crate::parse::{self, Parsed};
use crate::problem::Problem;
use crate::script::{Script, site_of};
use choscorui::Property;
use choscorui::compose::view::{Env, Live};
use choscorui::controls::format_number;
use choscorui::core::{Catalog, CatalogIssue, Locale, LocaleError, Localizer, PluralCategory};
use choscorui_luau::mlua::{self, Lua, Table, Value};
use std::cell::RefCell;
use std::rc::Rc;

const DEFAULT: &str = "default";

const PLURALS: [(&str, PluralCategory); 6] = [
    ("zero", PluralCategory::Zero),
    ("one", PluralCategory::One),
    ("two", PluralCategory::Two),
    ("few", PluralCategory::Few),
    ("many", PluralCategory::Many),
    ("other", PluralCategory::Other),
];

pub(crate) struct Translations {
    catalog: Rc<Catalog>,
    locale: Option<Live<Locale>>,
}

pub(crate) struct Language {
    now: RefCell<Rc<Translations>>,
    changes: Property<u64>,
}

fn locale(value: &Value) -> Parsed<Locale> {
    let tag = parse::text(value)?;
    if tag == DEFAULT {
        return Ok(Locale::root());
    }
    Locale::parse(&tag)
        .map_err(|_| format!("\"{tag}\" is not a language; write it like \"vi\" or \"en-GB\""))
}

fn plurals(value: &Value) -> Parsed<Vec<(PluralCategory, String)>> {
    let Value::Table(forms) = value else {
        return Err("expected text, or a table with the plural forms".to_owned());
    };
    parse::only(forms, &PLURALS.map(|(name, _)| name))?;
    let mut found = Vec::new();
    for (name, category) in PLURALS {
        if let Some(text) = parse::field(forms, name, parse::text)? {
            found.push((category, text));
        }
    }
    if !found
        .iter()
        .any(|(category, _)| *category == PluralCategory::Other)
    {
        return Err("the plural forms need \"other\"".to_owned());
    }
    Ok(found)
}

fn catalog(value: &Value) -> Parsed<Catalog> {
    let Value::Table(languages) = value else {
        return Err("expected a table with one table for each language".to_owned());
    };
    let mut catalog = Catalog::new();
    for (tag, messages) in languages.pairs::<Value, Value>().flatten() {
        let (tag, language) = (parse::text(&tag)?, locale(&tag)?);
        let Value::Table(messages) = messages else {
            return Err(format!("{tag}: expected a table of texts"));
        };
        for (key, message) in messages.pairs::<Value, Value>().flatten() {
            let key = parse::text(&key)?;
            match &message {
                Value::String(text) => catalog.insert(&language, key, text.to_string_lossy()),
                forms => {
                    let forms = plurals(forms).map_err(|error| format!("{tag}: {key}: {error}"))?;
                    catalog.insert_plural(&language, key, forms);
                }
            }
        }
    }
    Ok(catalog)
}

fn issue(issue: &CatalogIssue) -> Option<String> {
    Some(match issue {
        CatalogIssue::MissingMessage { locale, id } if !locale.contains('-') => {
            format!("{locale} has no \"{id}\"")
        }
        CatalogIssue::MissingMessage { .. } => return None,
        CatalogIssue::PlaceholderMismatch { locale, id } => {
            format!("{locale}: \"{id}\" has other names in braces than the default")
        }
        CatalogIssue::MissingPluralCategory {
            locale,
            id,
            category,
        } => {
            let name = PLURALS
                .iter()
                .find(|(_, known)| known == category)
                .map_or("other", |(name, _)| name);
            format!("{locale}: \"{id}\" has no form for \"{name}\"")
        }
        CatalogIssue::UnknownMessage { locale, id } => {
            format!("{locale}: \"{id}\" is not in the default")
        }
    })
}

impl Translations {
    pub fn parse(place: &Place, content: &Table) -> Parsed<Self> {
        let catalog = parse::field(content, "translations", catalog)?.unwrap_or_default();
        if catalog.locales().any(|tag| tag == Locale::root().tag()) {
            let issues: Vec<String> = catalog
                .validate(&Locale::root())
                .iter()
                .filter_map(issue)
                .collect();
            if !issues.is_empty() {
                let message = format!("translations: {}", issues.join("; "));
                place.script.report(Problem::warning(&place.site, message));
            }
        }
        let given = content.raw_get("locale").unwrap_or(Value::Nil);
        Ok(Self {
            catalog: Rc::new(catalog),
            locale: (!given.is_nil())
                .then(|| place.part("locale").live(&given, Locale::root(), locale)),
        })
    }
}

impl Language {
    pub fn new(reactive: &choscorui::Runtime) -> Self {
        let none = Translations {
            catalog: Rc::default(),
            locale: None,
        };
        Self {
            now: RefCell::new(Rc::new(none)),
            changes: reactive.property(0),
        }
    }

    pub fn set(&self, translations: &Rc<Translations>) {
        self.now.replace(translations.clone());
        self.changes.update(|changes| *changes += 1);
    }

    fn now(&self) -> Rc<Translations> {
        self.changes.with(|_| ());
        self.now.borrow().clone()
    }

    fn locale(&self) -> Locale {
        match &self.now().locale {
            Some(locale) => locale.get(),
            None => Locale::root(),
        }
    }

    pub fn speak(script: &Rc<Script>, env: &mut Env) {
        let now = script.language.now.borrow().clone();
        if now.locale.is_some() {
            let script = script.clone();
            env.set_locale(move || script.language.locale());
        }
        env.set_catalog(now.catalog.clone());
    }

    fn translate(&self, key: &str, values: &Table) -> Result<String, LocaleError> {
        let locale = self.locale();
        let mut texts = Vec::new();
        let mut count = None;
        for (name, value) in values.pairs::<String, Value>().flatten() {
            let number = parse::number(&value).ok();
            if name == "count" {
                count = number.filter(|number| *number >= 0.0 && number.fract() == 0.0);
            }
            let text = match number {
                Some(number) => format_number(&locale, number),
                None => parse::text(&value).unwrap_or_else(|_| {
                    if let Value::Boolean(on) = value {
                        on.to_string()
                    } else {
                        String::new()
                    }
                }),
            };
            texts.push((name, text));
        }
        let texts: Vec<(&str, &str)> = texts
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str()))
            .collect();
        let localizer = Localizer::new(locale, Catalog::clone(&self.now().catalog));
        match count {
            Some(count) => localizer.plural(key, count as u64, &texts),
            None => localizer.text(key, &texts),
        }
    }
}

pub(crate) fn native(script: &Rc<Script>, lua: &Lua) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    let speaking = script.clone();
    table.raw_set(
        "translate",
        lua.create_function(move |_, (key, values, site): (String, Table, Table)| {
            Ok(speaking
                .language
                .translate(&key, &values)
                .unwrap_or_else(|error| {
                    let message = match error {
                        LocaleError::MissingMessage { locale, .. } if locale == "und" => {
                            format!("no translation has the key \"{key}\"")
                        }
                        LocaleError::MissingMessage { locale, .. } => {
                            format!("the language {locale} has no \"{key}\"")
                        }
                        LocaleError::MissingArgument { name, .. } => {
                            format!("the text \"{key}\" needs a value for \"{name}\"")
                        }
                        error => error.to_string(),
                    };
                    speaking.report(Problem::warning(&site_of(&site), message));
                    key
                }))
        })?,
    )?;
    let counting = script.clone();
    table.raw_set(
        "number",
        lua.create_function(move |_, (value, digits): (Value, Option<usize>)| {
            let locale = counting.language.locale();
            let text = parse::number(&value).and_then(|number| match digits {
                Some(digits) => locale
                    .format_decimal(number, digits)
                    .map_err(|error| error.to_string()),
                None => Ok(format_number(&locale, number)),
            });
            Ok(answer(text))
        })?,
    )?;
    let dating = script.clone();
    table.raw_set(
        "date",
        lua.create_function(move |_, (value, long): (Value, bool)| {
            let locale = dating.language.locale();
            Ok(answer(date(&value).map(|date| {
                if long {
                    date.format_long(&locale)
                } else {
                    date.format_short(&locale)
                }
            })))
        })?,
    )?;
    let timing = script.clone();
    table.raw_set(
        "time",
        lua.create_function(move |_, value: Value| {
            let locale = timing.language.locale();
            let time = parse::text(&value).and_then(|text| time(&text));
            Ok(answer(time.map(|time| time.format_short(&locale))))
        })?,
    )?;
    Ok(table)
}

fn answer(text: Parsed<String>) -> (Option<String>, Option<String>) {
    match text {
        Ok(text) => (Some(text), None),
        Err(problem) => (None, Some(problem)),
    }
}
