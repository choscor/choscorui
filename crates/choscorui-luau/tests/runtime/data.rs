use crate::harness::App;
use choscorui_luau::Kind;
use choscorui_luau::mlua::FromLuaMulti;

const LIBRARIES: &str = r#"
local crypto = require("@choscorui/crypto")
local datetime = require("@choscorui/datetime")
local encoding = require("@choscorui/encoding")
local json = require("@choscorui/json")
local path = require("@choscorui/path")
local regex = require("@choscorui/regex")
local url = require("@choscorui/url")
"#;

fn eval<R: FromLuaMulti>(body: &str) -> R {
    App::new()
        .run(&format!("{LIBRARIES}{body}"))
        .unwrap_or_else(|failure| panic!("{failure}\n{body}"))
}

#[track_caller]
fn rejects(expression: &str) {
    let failure = App::new()
        .run::<()>(&format!("{LIBRARIES}local _ = {expression}"))
        .expect_err(expression);
    assert_eq!(failure.kind, Kind::Invalid, "{expression}: {failure}");
}

#[test]
fn json_round_trips_every_shape() {
    let text = r#"{"a":[],"b":{},"c":[1,2.5,-3e300,null],"d":"é\n\u0000","e":{"f":true}}"#;
    let again: String = eval(&format!("return json.encode(json.decode([==[{text}]==]))"));
    let parse = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
    assert_eq!(parse(&again), parse(text));
}

#[test]
fn json_keeps_whole_numbers_and_marks_empty_tables() {
    let text: String = eval(
        "return json.encode({ whole = 3.0, large = 2^53, none = json.null, list = {}, fields = json.object({}) })",
    );
    assert_eq!(
        text,
        r#"{"fields":{},"large":9007199254740992,"list":[],"none":null,"whole":3}"#
    );
}

#[test]
fn json_rejects_what_it_cannot_represent() {
    for expression in [
        "json.encode({ 1, 2, name = 'x' })",
        "json.encode({ [1] = 'a', [3] = 'c' })",
        "json.encode(0/0)",
        "json.encode(print)",
        "json.encode('\\xff')",
        "(function() local t = {} t.t = t return json.encode(t) end)()",
        "json.decode('{')",
        "json.decode(string.rep('[', 100000))",
    ] {
        rejects(expression);
    }
}

#[test]
fn encodings_match_published_vectors() {
    let results: Vec<String> = eval(
        r#"return {
            encoding.toBase64("foobar!"), encoding.toBase64Url("\xfb\xff"),
            encoding.fromBase64("Zm9v"), encoding.fromBase64("Zg"), encoding.toHex(encoding.fromBase64("-_8")),
            encoding.toHex(buffer.fromstring("\0\xff")), encoding.fromHex("4869"),
            encoding.percentEncode("a b&é/~"), encoding.percentDecode("a%20b%C3%A9"),
        }"#,
    );
    assert_eq!(
        results,
        [
            "Zm9vYmFyIQ==",
            "-_8",
            "foo",
            "f",
            "fbff",
            "00ff",
            "Hi",
            "a%20b%26%C3%A9%2F~",
            "a bé"
        ]
    );
    for expression in [
        "encoding.fromBase64('a*')",
        "encoding.fromHex('abc')",
        "encoding.fromHex('zz')",
        "encoding.percentDecode('%ff')",
    ] {
        rejects(expression);
    }
}

#[test]
fn hashes_match_published_vectors() {
    let (sha256, sha512, hmac): (String, String, String) = eval(
        r#"return crypto.hash("sha256", "abc"), crypto.hash("sha512", "abc"),
            crypto.hmac("sha256", "Jefe", "what do ya want for nothing?")"#,
    );
    assert_eq!(
        sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(sha512.starts_with("ddaf35a193617abacc417349ae204131"));
    assert_eq!(
        hmac,
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    rejects("crypto.hash('md5', '')");
    rejects("crypto.randomBytes(2^30)");
}

#[test]
fn random_values_differ_and_secrets_compare_by_content() {
    let (different, shaped, same, prefix): (bool, bool, bool, bool) = eval(
        r#"local first = crypto.uuid()
        return first ~= crypto.uuid() and #crypto.randomBytes(16) == 16,
            string.match(first, "^%x+%-%x%x%x%x%-4%x%x%x%-[89ab]%x%x%x%-%x+$") ~= nil and #first == 36,
            crypto.equal("token", buffer.fromstring("token")), crypto.equal("token", "toke")"#,
    );
    assert_eq!((different, shaped, same, prefix), (true, true, true, false));
}

#[test]
fn urls_are_parsed_joined_and_built() {
    let (host, port, tags, joined, built): (String, u16, String, String, String) = eval(
        r#"local parts = url.parse("https://user@Example.com/a%20b?tag=x&tag=y#top")
        return parts.host, parts.port, table.concat(parts.query.tag, " "),
            url.join("https://a.test/v1/users", "../v2?x=1"),
            url.withQuery("https://a.test/?page=1", { q = "a&b c", limit = 10, all = true })"#,
    );
    assert_eq!(
        (host.as_str(), port, tags.as_str()),
        ("example.com", 443, "x y")
    );
    assert_eq!(joined, "https://a.test/v2?x=1");
    assert_eq!(built, "https://a.test/?page=1&all=true&limit=10&q=a%26b+c");
    rejects("url.parse('/relative')");
}

#[test]
fn dates_respect_time_zones_and_calendar_lengths() {
    let results: Vec<String> = eval(
        r#"
        local paris = "Europe/Paris"
        local beforeChange = datetime.from({ year = 2026, month = 3, day = 28, hour = 12 }, paris)
        local leap = datetime.from({ year = 2024, month = 1, day = 31 }, "UTC")
        local parsed = datetime.parse("2026-07-01T10:00:00.250+02:00")
        return {
            datetime.toIso(datetime.add(beforeChange, { days = 1 })),
            datetime.toIso(datetime.add(beforeChange, { hours = 24 })),
            datetime.toIso(datetime.add(leap, { months = 1 })),
            datetime.toIso(parsed),
            datetime.toIso(datetime.parse("2026-07-01T10:00:00Z", "Asia/Tokyo")),
            datetime.format(parsed, "%d/%m/%Y %H:%M"),
            datetime.toIso(datetime.startOf(parsed, "week")),
            datetime.toIso(datetime.startOf(beforeChange, "hour")),
            tostring(datetime.count(leap, datetime.parse("2026-03-01T00:00:00Z"), "month")),
            tostring(parsed.timestamp),
        }"#,
    );
    assert_eq!(
        results,
        [
            "2026-03-29T12:00:00+02:00",
            "2026-03-29T13:00:00+02:00",
            "2024-02-29T00:00:00+00:00",
            "2026-07-01T10:00:00.25+02:00",
            "2026-07-01T19:00:00+09:00",
            "01/07/2026 10:00",
            "2026-06-29T00:00:00+02:00",
            "2026-03-28T12:00:00+01:00",
            "25",
            "1782892800.25",
        ]
    );
    for expression in [
        "datetime.parse('tomorrow')",
        "datetime.now('Mars/Olympus')",
        "datetime.from({ year = 2026, month = 2, day = 30 }, 'UTC')",
        "datetime.add(datetime.now('UTC'), { day = 1 })",
        "datetime.add(datetime.now('UTC'), { days = 1e18 })",
        "datetime.fromTimestamp(1/0)",
    ] {
        rejects(expression);
    }
}

#[test]
fn patterns_find_capture_replace_and_split() {
    let results: Vec<String> = eval(
        r#"
        local pair = regex.compile("(?P<name>\\w+)=(\\d+)?")
        local text = "é a=1, b="
        local all = pair:findAll(text)
        local first = all[1]
        return {
            tostring(#all), string.sub(text, first.first, first.last), first.groups.name, first.groups[2],
            tostring(all[2].groups[2]),
            pair:replace(text, "$2:$name"),
            pair:replace(text, function(found) return string.upper(found.text) end),
            table.concat(regex.compile("\\s*,\\s*"):split("x , y,z"), "|"),
            tostring(regex.compile("^É$", { ignoreCase = true }):matches("é")),
            tostring(regex.compile(regex.escape("a.b")):matches("axb")),
            tostring(regex.compile("x"):find("y")),
        }"#,
    );
    assert_eq!(
        results,
        [
            "2",
            "a=1",
            "a",
            "1",
            "nil",
            "é 1:a, :b",
            "é A=1, B=",
            "x|y|z",
            "true",
            "false",
            "nil"
        ]
    );
    rejects("regex.compile('(')");
}

#[cfg(unix)]
#[test]
fn paths_are_cleaned_without_touching_the_disk() {
    let results: Vec<String> = eval(
        r#"return {
            path.join("/app", "data", "../notes/./a.txt"), path.join("a", "/b"),
            path.normalize("/../x/.."), path.normalize("../../a/.."), path.normalize(""),
            path.relative("/a/b", "/a/c/d") or "", path.relative("/a", "/a") or "",
            tostring(path.relative("..", "a")),
            path.parent("/a/b.tar.gz") or "", path.name("/a/b.tar.gz") or "",
            path.stem("/a/b.tar.gz") or "", path.extension("/a/b.tar.gz") or "",
            tostring(path.parent("/")), tostring(path.isAbsolute("a")),
        }"#,
    );
    assert_eq!(
        results,
        [
            "/app/notes/a.txt",
            "/b",
            "/",
            "../..",
            ".",
            "../c/d",
            ".",
            "nil",
            "/a",
            "b.tar.gz",
            "b.tar",
            "gz",
            "nil",
            "false"
        ]
    );
}

#[cfg(windows)]
#[test]
fn paths_follow_windows_rules() {
    let results: Vec<String> = eval(
        r#"return {
            path.join("C:\\app", "data/../notes"), path.name("C:\\a\\b.txt") or "",
            path.relative("C:\\a", "C:\\b") or "", tostring(path.relative("C:\\a", "D:\\b")),
            tostring(path.isAbsolute("\\a")),
        }"#,
    );
    assert_eq!(
        results,
        ["C:\\app\\notes", "b.txt", "..\\b", "nil", "false"]
    );
}
