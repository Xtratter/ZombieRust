#!/usr/bin/env bash
# Сверяем один и тот же численный прогон до и после.
set -euo pipefail
export LC_ALL=C
[[ $# == 2 ]] || { printf 'Нужны журналы походки до и после.\n' >&2; exit 2; }
awk '
function value(key,   i, field) {
    for (i=3; i<=NF; i++) {
        split($i, field, "=")
        if (field[1] == key) return field[2]
    }
    return ""
}
$1 == "GAIT" {
    key = $2 "/" value("feet")
    trace = value("trace")
    if (FILENAME == ARGV[1]) {
        base[key] = trace
        if (($2 == "right" || $2 == "left") && value("hits") + 0 > 0) reproduced++
        if ($2 == "forward") meters[key] = value("m_per_step") + 0
    } else {
        checked++
        if (!(key in base) || trace != base[key]) { print key, "изменилась траектория"; failures++ }
        if (value("hits") + 0 || value("crosses") + 0 || value("reach") + 0 > 1.) {
            print key, "пересечение, смена стороны или растяжение кости"
            failures++
        }
        if ($2 == "forward" && (value("m_per_step") + 0 < 0.58 || value("m_per_step") + 0 <= meters[key] || value("spm") + 0 > 155)) {
            print key, "длина или темп шага вне допуска"
            failures++
        }
    }
}
END {
    printf "Контрольные боковые повторы с пересечением %d. Сопоставлено %d сценариев, нарушений %d.\n", reproduced, checked, failures
    exit !(reproduced == 4 && checked >= 40 && failures == 0)
}
' "$1" "$2"
