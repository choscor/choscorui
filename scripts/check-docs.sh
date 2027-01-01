#!/usr/bin/env bash
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
export LC_ALL=C

read -r -d '' program <<'AWK' || true
function load_paths(    line) {
    while ((getline line < paths) > 0) known[line] = 1
    close(paths)
    known["."] = 1
}

function normalize(path,    n, parts, out, depth, i, k) {
    n = split(path, parts, "/")
    depth = 0
    for (i = 1; i <= n; i++) {
        if (parts[i] == "" || parts[i] == ".") continue
        if (parts[i] == "..") {
            if (depth == 0) return ""
            depth--
            continue
        }
        out[++depth] = parts[i]
    }
    if (depth == 0) return "."
    path = ""
    for (k = 1; k <= depth; k++) path = path (k > 1 ? "/" : "") out[k]
    return path
}

function fence_marker(line) {
    if (!match(line, /^[ \t]*(```+|~~~+)/)) return ""
    line = substr(line, RSTART, RLENGTH)
    sub(/^[ \t]*/, "", line)
    return line
}

function closes_fence(line, open,    marker) {
    marker = fence_marker(line)
    return marker != "" && substr(marker, 1, 1) == substr(open, 1, 1) \
        && length(marker) >= length(open) && line ~ /^[ \t]*(`+|~+)[ \t]*$/
}

function slug(text,    s, out, i, c, inner) {
    s = tolower(text)
    while (match(s, /\[[^]]*\]\([^)]*\)/)) {
        inner = substr(s, RSTART + 1, RLENGTH)
        sub(/\]\(.*$/, "", inner)
        s = substr(s, 1, RSTART - 1) inner substr(s, RSTART + RLENGTH)
    }
    out = ""
    for (i = 1; i <= length(s); i++) {
        c = substr(s, i, 1)
        if (index("abcdefghijklmnopqrstuvwxyz0123456789 -_", c) || c > "\177")
            out = out c
    }
    gsub(/ /, "-", out)
    return out
}

function load_anchors(path,    line, fence, marker, text, s, n) {
    if (path in loaded)
        return
    loaded[path] = 1
    fence = ""
    delete seen
    while ((getline line < path) > 0) {
        if (fence != "") { if (closes_fence(line, fence)) fence = ""; continue }
        marker = fence_marker(line)
        if (marker != "") { fence = marker; continue }
        if (line ~ /^#+[ \t]/) {
            text = line
            sub(/^#+[ \t]+/, "", text)
            sub(/[ \t]+#+[ \t]*$/, "", text)
            s = slug(text)
            n = seen[s]++
            if (n > 0) s = s "-" n
            anchors[path, s] = 1
        }
        while (match(line, /(id|name)="[^"]+"/)) {
            s = substr(line, RSTART, RLENGTH)
            sub(/^[a-z]+="/, "", s)
            sub(/"$/, "", s)
            anchors[path, s] = 1
            line = substr(line, RSTART + RLENGTH)
        }
    }
    close(path)
}

function report(line, message) {
    printf "%s:%d: %s\n", FILENAME, line, message
    findings++
}

function dirname(path) {
    if (path !~ /\//) return "."
    sub(/\/[^\/]*$/, "", path)
    return path
}

function strip_code(s) {
    gsub(/``[^`]*``/, "CODE", s)
    gsub(/`[^`]*`/, "CODE", s)
    return s
}

function check_link(target, line,    path, anchor, hash) {
    sub(/^</, "", target)
    sub(/>$/, "", target)
    sub(/[ \t]+".*"$/, "", target)
    if (target ~ /^[A-Za-z][A-Za-z0-9+.-]*:/) return
    anchor = ""
    hash = index(target, "#")
    if (hash) {
        anchor = substr(target, hash + 1)
        target = substr(target, 1, hash - 1)
    }
    if (target == "") path = FILENAME
    else if (target ~ /^\//) path = normalize(substr(target, 2))
    else path = normalize(dirname(FILENAME) "/" target)
    if (target != "" && !(path in known)) {
        report(line, "broken link: " target)
        return
    }
    if (anchor != "" && path ~ /\.[Mm][Dd]$/) {
        load_anchors(path)
        if (!((path, anchor) in anchors))
            report(line, "broken anchor: " target "#" anchor)
    }
}

function check_links(s, line,    rest, target) {
    rest = strip_code(s)
    while (match(rest, /\]\([^)]*\)/)) {
        target = substr(rest, RSTART + 2, RLENGTH - 3)
        rest = substr(rest, RSTART + RLENGTH)
        check_link(target, line)
    }
}

function add_prose(s, line) {
    s = strip_code(s)
    while (match(s, /\]\([^)]*\)/))
        s = substr(s, 1, RSTART) substr(s, RSTART + RLENGTH)
    gsub(/[\[\]]/, "", s)
    lines++
    line_offset[lines] = length(unit) + 1
    line_number[lines] = line
    unit = unit s " "
}

function line_at(offset,    k) {
    for (k = lines; k > 1; k--)
        if (line_offset[k] <= offset) return line_number[k]
    return line_number[1]
}

function count_words(s,    parts, n, k, count) {
    n = split(s, parts, /[ \t]+/)
    count = 0
    for (k = 1; k <= n; k++) if (parts[k] != "") count++
    return count
}

function check_sentence(first, last,    words) {
    words = count_words(substr(unit, first, last - first + 1))
    if (words > 25) {
        while (substr(unit, first, 1) == " ") first++
        report(line_at(first), "sentence has " words " words (limit 25)")
    }
}

function flush(    i, n, start) {
    if (unit != "" && ste && !verbatim) {
        start = 1
        n = length(unit)
        for (i = 1; i <= n; i++) {
            if (index(".?!", substr(unit, i, 1)) && (i == n || substr(unit, i + 1, 1) == " ")) {
                check_sentence(start, i)
                start = i + 1
            }
        }
        if (start <= n) check_sentence(start, n)
    }
    unit = ""
    lines = 0
}

BEGIN {
    findings = 0
    load_paths()
    html_block = "^[ \t]*</?(details|summary|div|p|table|thead|tbody|tr|td|th|img|picture|source|br|hr|h[1-6])([ \t/>]|$)"
}

FNR == 1 { load_anchors(FILENAME); fence = ""; comment = 0; verbatim = 0; unit = ""; lines = 0 }

{
    raw = $0
    if (fence != "") { if (closes_fence(raw, fence)) fence = ""; next }
    marker = fence_marker(raw)
    if (marker != "") { flush(); fence = marker; next }

    if (!generated) {
        if (raw ~ /(^|[^A-Za-z0-9_])Q[t]([^A-Za-z0-9_]|$)/) report(FNR, "banned term: other toolkit name")
        if (tolower(raw) ~ /phas[e] [0-9]/) report(FNR, "banned term: phase number")
        if (tolower(raw) ~ /roadma[p]/) report(FNR, "banned term: plan document")
        if (raw ~ /^[ \t]*[-*] \[[ xX]\]([ \t]|$)/) report(FNR, "banned checkbox list item")
    }

    check_links(raw, FNR)
    if (match(raw, /^[ \t]*\[[^]^][^]]*\]:[ \t]*[^ \t]+/)) {
        target = substr(raw, RSTART, RLENGTH)
        sub(/^[^]]*\]:[ \t]*/, "", target)
        check_link(target, FNR)
        flush()
        next
    }

    if (raw ~ /^#/) { flush(); verbatim = 0 }
    if (raw ~ /<!-- check-docs: no-sentence-check \(.+\) -->/) { flush(); verbatim = 1 }

    s = raw
    if (comment) {
        if (index(s, "-->") == 0) next
        s = substr(s, index(s, "-->") + 3)
        comment = 0
    }
    while (match(s, /<!--.*-->/)) s = substr(s, 1, RSTART - 1) substr(s, RSTART + RLENGTH)
    if (index(s, "<!--")) { s = substr(s, 1, index(s, "<!--") - 1); comment = 1 }

    if (s ~ /^[ \t]*$/ || s ~ /^#/ || s ~ /^[ \t]*\|/ || s ~ html_block) { flush(); next }
    sub(/^[ \t]*>[ \t]?/, "", s)
    if (s ~ /^[ \t]*([-*+]|[0-9]+[.)])[ \t]+/) {
        flush()
        sub(/^[ \t]*([-*+]|[0-9]+[.)])[ \t]+/, "", s)
    }
    add_prose(s, FNR)
}

END { flush(); exit findings > 0 }
AWK

if ! listing=$(git -c core.quotePath=off ls-files --cached --others --exclude-standard); then
    echo "check-docs: git ls-files failed" >&2
    exit 2
fi
paths=$(mktemp "${TMPDIR:-/tmp}/check-docs.XXXXXX")
trap 'rm -f "$paths"' EXIT

docs=""
while IFS= read -r file; do
    [ -n "$file" ] && [ -e "$file" ] || continue
    printf '%s\n' "$file" >>"$paths"
    dir=$file
    while [ "${dir%/*}" != "$dir" ]; do
        dir=${dir%/*}
        printf '%s\n' "$dir" >>"$paths"
    done
    case $file in
        docs/specs/*) ;;
        *.md) docs="$docs$file
" ;;
    esac
done <<LIST
$listing
LIST
sort -u -o "$paths" "$paths"

status=0
while IFS= read -r file; do
    [ -n "$file" ] || continue
    case $file in
        CLAUDE.md | .claude/*) ste=0 generated=0 ;;
        api-docs/*) ste=0 generated=1 ;;
        *) ste=1 generated=0 ;;
    esac
    awk -v ste="$ste" -v generated="$generated" -v paths="$paths" "$program" "$file" || status=1
done <<LIST
$(printf '%s' "$docs" | sort -u)
LIST

if brands=$(git grep -il -e 'shadc[n]' -e 'veg[a]' -- ':!docs/specs'); then
    printf '%s\n' "$brands" | while IFS= read -r file; do
        printf '%s: banned term: reference design system name\n' "$file"
    done
    status=1
elif [ $? -ne 1 ]; then
    echo "check-docs: git grep failed" >&2
    exit 2
fi
exit "$status"
