#!/usr/bin/env bash
# Одинаковые пределы применяются к базовому и исправленному прогону.
# Входы — сводки одного повтора gpu_walls_probe. Порог отсчёта 0,025 задан в стенде.
set -euo pipefail
export LC_ALL=C
[[ $# == 2 ]] || { printf 'Нужны журналы до и после.\n' >&2; exit 2; }
awk '
function check(kind, area, cover, v95, l95) {
    if (kind == "off") return cover >= 75 && l95 <= 0.045
    if (area == "left") return cover >= 75 && v95 <= 0.10
    return cover >= 30 && v95 <= 0.03
}
$1 == "WALL" && (($2 == "fixed" && $3 ~ /^(left|far|seams)$/) || ($2 == "off" && $3 == "left")) {
    key = $2 "/" $3
    split($5, coverage, "=")
    split($6, visibility, "="); split(visibility[2], v, "/")
    split($7, luma, "="); split(luma[2], l, "/")
    if (FILENAME == ARGV[1]) {
        base[key] = sprintf("v95=%s l95=%s cover=%s", v[1], l[1], coverage[2])
        if (!check($2,$3,coverage[2]+0,v[1]+0,l[1]+0)) detected++
    } else {
        printf "%s | %s -> v95=%s l95=%s cover=%s\n", key, base[key], v[1], l[1], coverage[2]
        if (!(key in base) || !check($2,$3,coverage[2]+0,v[1]+0,l[1]+0)) failure++
        checked++
    }
}
END {
    printf "Контроль поймал %d из %d проверок. Кандидат прошёл %d из %d.\n", detected, checked, checked-failure, checked
    exit !(checked == 4 && detected == 4 && failure == 0)
}
' "$1" "$2"
