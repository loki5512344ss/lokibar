#!/usr/bin/env bash
# Builds assets/emoji.tsv from Unicode emoji-test.txt and CLDR annotations.
# Line: group, emoji, search words, then the five skin tone forms if any.
# Usage: emoji.sh <emoji-test.txt> <cldr common directory>
set -eu
cat "$2/annotations/ru.xml" "$2/annotationsDerived/ru.xml" | LC_ALL=C.UTF-8 awk -v test="$1" '
BEGIN { FS = "\n"; split("light medium-light medium medium-dark dark", TONE, " ") }
/<annotation cp=/ {
    line = $0
    match(line, /cp="[^"]*"/); cp = substr(line, RSTART + 4, RLENGTH - 5)
    gsub(/\xef\xb8\x8f/, "", cp)
    text = line; sub(/^[^>]*>/, "", text); sub(/<\/annotation>.*$/, "", text)
    gsub(/&amp;/, "\\&", text); gsub(/ \| /, " ", text)
    if (line ~ /type="tts"/) tts[cp] = text; else words[cp] = text
}
END {
    group = -1; n = 0
    while ((getline line < test) > 0) {
        if (line ~ /^# group: /) { if (line !~ /Component/) group++; skip = line ~ /Component/; continue }
        if (skip || line !~ /; fully-qualified/) continue
        sub(/^[^#]*# /, "", line)
        split(line, f, " "); emoji = f[1]
        name = line; sub(/^[^ ]+ E[0-9.]+ /, "", name)
        count = gsub(/skin tone/, "skin tone", name)
        if (count == 0) {
            order[++n] = name; grp[name] = group; base[name] = emoji
        } else if (count == 1) {
            tone = 0
            for (i = 5; i >= 1; i--)
                if (name ~ ("(: |, )" TONE[i] " skin tone")) { tone = i; break }
            if (!tone) continue
            key = name
            if (!sub(": " TONE[tone] " skin tone, ", ": ", key))
                if (!sub(": " TONE[tone] " skin tone$", "", key))
                    sub(", " TONE[tone] " skin tone", "", key)
            variant[key, tone] = emoji
        }
    }
    for (i = 1; i <= n; i++) {
        name = order[i]; emoji = base[name]
        plain = emoji; gsub(/\xef\xb8\x8f/, "", plain)
        out = grp[name] "\t" emoji "\t" tts[plain] " " words[plain] " " name
        for (t = 1; t <= 5; t++) if ((name, t) in variant) out = out "\t" variant[name, t]
        print out
    }
}'
