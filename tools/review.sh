#!/usr/bin/env bash
# Локальная подготовка отчётов. Реестр и планы остаются в приватной области Termux.
set -euo pipefail
export LC_ALL=C
umask 077

die() { printf '%s\n' "$*" >&2; exit 1; }
hash() { sha256sum < "$1" | cut -d' ' -f1; }
size() { stat -c %s -- "$1"; }
regular() {
    [[ -f $1 && ! -L $1 && $(realpath -e -- "$1") == "$1" && $(stat -c %h -- "$1") == 1 ]]
}
directory() { [[ -d $1 && ! -L $1 && $(realpath -e -- "$1") == "$1" ]]; }
valid_path() {
    [[ $1 =~ ^[a-zA-Z0-9_-][a-zA-Z0-9_.-]*(/[a-zA-Z0-9_-][a-zA-Z0-9_.-]*)*$ ]]
}

private=$HOME/ZombieRust-Game
out=/storage/emulated/0/Download/ZombieRust-K3
if [[ -n ${ZR_REVIEW_TEST:-} ]]; then
    private=$ZR_REVIEW_TEST
    out=$private/download
    directory "$private" && [[ $private == "$TMPDIR"/zr-review.* ]] || die 'Неверный тестовый каталог'
fi
work=$private/build
state=$private/review-storage
directory "$private" || die 'Нет приватной директории проекта'
mkdir -p "$state"
directory "$state" || die 'Неверный путь реестра'
exec 9>"$state/lock"
flock -n 9 || die 'Уже идёт экспорт или очистка'
ledger=$state/files.tsv
touch "$ledger"
regular "$ledger" || die 'Неверный реестр'

select_version() {
    [[ $1 =~ ^[0-9]{3}(-rc[0-9]+)?$ ]] || die 'Неверная версия'
    version=$1
    export_dir=$work/k3-$version
    delivery=$out/$version
}
locate() {
    valid_path "$2" || return 1
    case $1 in
        export) file=$export_dir/$2 ;;
        download) file=$delivery/$2 ;;
        *) return 1 ;;
    esac
}
# Удалять можно только конкретные форматы экспорта. Даже ошибочная запись
# в реестре не разрешает удаление APK, ключей, исходников или кэшей.
allowed() {
    case "$1:$2:$3" in
        export:temp:*) [[ $3 =~ ^(frames|control|candidate|baseline|sun|large|small|ui|final|shots|capture-[a-zA-Z0-9_-]+)/[a-zA-Z0-9_-]+\.(raw|png|jpg|webp|mp4|zip)$ ]] ;;
        download:copy:*|download:media:*) [[ $3 =~ ^(frames|ui)/[a-zA-Z0-9_-]+\.(png|jpg|webp|mp4)$ ]] ;;
        download:archive:*) [[ $3 =~ ^(Sol_[a-zA-Z0-9_-]+_Review|Review)\.zip$ ]] ;;
        *:keep:*) return 0 ;;
        *) return 1 ;;
    esac
}
snapshot() { stat -c '%d:%i:%s:%y:%z' -- "$1"; }
idle() {
    # На Android доступны дескрипторы процессов своего UID. Открытый файл
    # пропускаем даже при чтении. Перед unlink снова проверяем метаданные.
    local targets
    targets=$(readlink /proc/[0-9]*/fd/* 2>/dev/null || :)
    [[ -n $targets ]] && ! grep -Fxq -- "$1" <<< "$targets"
}
register() {
    local scope=$1 purpose=$2 rel stamp digest
    shift 2
    for rel in "$@"; do
        if ! locate "$scope" "$rel" || ! allowed "$scope" "$purpose" "$rel" || ! regular "$file"; then
            die "Недопустимый файл $rel"
        fi
        stamp=$(snapshot "$file")
        digest=$(hash "$file")
        [[ $(snapshot "$file") == "$stamp" ]] || die "Изменён при регистрации $rel"
        printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$version" "$scope" "$rel" "$(size "$file")" "$digest" "$purpose" "$stamp" >> "$ledger"
    done
}
# Статус успешного экспорта привязан к контрольной сумме результата.
seal() {
    local rel=$1
    if ! locate download "$rel" || ! regular "$file"; then die 'Нет результата'; fi
    if [[ $rel == *.zip ]]; then
        unzip -tq "$file" >/dev/null || die 'Повреждённый архив'
        register download archive "$rel"
    else
        [[ $rel == *.md ]] || die 'Ожидается Markdown'
        register download keep "$rel"
    fi
    printf '%s\t%s\n' "$rel" "$(hash "$file")" > "$state/$version.ok"
}
verified() {
    local rel digest
    [[ -f $state/$version.ok ]] || return 1
    IFS=$'\t' read -r rel digest < "$state/$version.ok" || return 1
    locate download "$rel" && regular "$file" && [[ $(hash "$file") == "$digest" ]]
}
plan() {
    local v scope rel bytes digest purpose stamp key reason total=0 count=0
    local -A seen=() ok=()
    : > "$state/plan"
    # Первая регистрация фиксирует оригинал. Повторный запуск не переутверждает
    # изменившийся файл. Запись keep всегда имеет приоритет.
    while IFS=$'\t' read -r v scope rel bytes digest purpose stamp; do
        [[ -z ${1:-} || $v == "$1" ]] || continue
        key=$v/$scope/$rel
        if [[ $purpose == keep ]]; then seen[$key]=keep; fi
    done < "$ledger"
    while IFS=$'\t' read -r v scope rel bytes digest purpose stamp; do
        [[ -z ${1:-} || $v == "$1" ]] || continue
        key=$v/$scope/$rel
        [[ ! ${seen[$key]+yes} ]] || continue
        seen[$key]=1
        select_version "$v"
        if [[ ! ${ok[$v]+yes} ]]; then
            if verified; then ok[$v]=1; else ok[$v]=0; fi
        fi
        reason=
        if ! locate "$scope" "$rel" || ! allowed "$scope" "$purpose" "$rel"; then reason=границы
        elif [[ ! -e $file && ! -L $file ]]; then continue
        elif [[ ${ok[$v]} == 0 ]]; then reason=нет_проверенного_экспорта
        elif [[ $purpose == archive || $purpose == media ]] && [[ ! -f $state/$v.closed ]]; then reason=активная_версия
        elif ! regular "$file" || [[ $(snapshot "$file") != "$stamp" ]]; then reason=подмена
        elif [[ $(hash "$file") != "$digest" ]]; then reason=изменён
        elif ! idle "$file"; then reason=открыт
        fi
        if [[ $reason ]]; then
            printf 'Пропуск %s %s\n' "$key" "$reason" >&2
            continue
        fi
        printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$v" "$scope" "$rel" "$bytes" "$digest" "$purpose" "$stamp" >> "$state/plan"
        ((total+=bytes, count+=1))
    done < "$ledger"
    hash "$ledger" > "$state/plan.ledger"
    printf 'Перечень %s/plan\n' "$state"
    printf 'Файлов %s, байт %s, план %s\n' "$count" "$total" "$(hash "$state/plan")"
}
apply_plan() {
    local v scope rel bytes digest purpose stamp count=0 total=0
    local -A ok=()
    [[ -f $state/plan && $(hash "$state/plan") == "$1" ]] || die 'Сначала проверьте актуальный план'
    [[ $(hash "$ledger") == "$(cat "$state/plan.ledger")" ]] || die 'Реестр изменился, повторите просмотр'
    while IFS=$'\t' read -r v scope rel bytes digest purpose stamp; do
        select_version "$v"
        if [[ ! ${ok[$v]+yes} ]]; then
            if verified; then ok[$v]=1; else ok[$v]=0; fi
        fi
        if [[ ${ok[$v]} == 0 ]] || ! locate "$scope" "$rel" || ! allowed "$scope" "$purpose" "$rel" ||
           ! regular "$file" || [[ $(snapshot "$file") != "$stamp" ]] ||
           [[ $(hash "$file") != "$digest" ]] || ! idle "$file" ||
           [[ $(snapshot "$file") != "$stamp" ]] || ! unlink -- "$file"; then
            printf 'Пропуск %s/%s/%s\n' "$v" "$scope" "$rel" >&2
            continue
        fi
        printf '%s\t%s\t%s\t%s\t%s\n' "$v" "$scope" "$rel" "$bytes" "$digest" >> "$state/removed.tsv"
        ((total+=bytes, count+=1))
    done < "$state/plan"
    : > "$state/plan"
    printf 'Удалено %s файлов, %s байт\n' "$count" "$total"
}

links() {
    # Поддерживаем обычные встроенные ссылки, включая изображения.
    local path
    while IFS= read -r path; do
        case $path in
            https://*|http://*|\#*) continue ;;
        esac
        path=${path%%#*}
        valid_path "$path" && [[ ${included[$path]+yes} ]] || die "Нет вложения $path"
    done < <(grep -oE '\]\([^)]+\)' "$1" | sed -e 's/^](//' -e 's/)$//' -e 's/ .*//')
}
clear_scratch() {
    local f
    for f in "$1"/{Review.zip,Summary.md}; do
        if regular "$f"; then unlink "$f"; fi
    done
    rmdir "$1"
}
pack() {
    local report=$1 path result bytes tmp
    [[ ! -e $state/$version.closed ]] || die 'Этап закрыт'
    [[ ! -e $state/$version.ok ]] || die 'Этап уже упакован'
    shift
    local -A included=()
    local -a entries=("$report" "$@")
    directory "$delivery" || die 'Нет каталога этапа'
    [[ $report =~ ^[a-zA-Z0-9_-]+\.md$ && $report != Summary.md ]] || die 'Нужен отдельный отчёт Markdown'
    cd "$delivery"
    for path in "${entries[@]}"; do
        if ! valid_path "$path" || ! regular "$delivery/$path"; then die "Нет файла $path"; fi
        [[ ! ${included[$path]+yes} ]] || die "Повтор $path"
        [[ $path == "$report" ]] || allowed download media "$path" || die "Недопустимое вложение $path"
        included[$path]=1
    done
    links "$report"
    register download keep "$report"
    result=$report
    if (($#)); then
        tmp=$(mktemp -d "$state/pack.XXXXXXXX")
        trap 'clear_scratch "$tmp"' EXIT
        zip -Xq "$tmp/Review.zip" "${entries[@]}"
        unzip -tq "$tmp/Review.zip" >/dev/null
        diff -u <(printf '%s\n' "${entries[@]}" | sort) <(unzip -Z1 "$tmp/Review.zip" | sort)
        for path in "${entries[@]}"; do
            unzip -p "$tmp/Review.zip" "$path" | cmp - "$path"
        done
        bytes=$(size "$tmp/Review.zip")
        if ((bytes > 5000000)); then
            printf 'Архив %s байт. Уменьшите подборку. Подготовлена сводка.\n' "$bytes"
            sed -E 's/!?\[([^]]+)\]\([^)]+\)/\1/g' "$report" > "$tmp/Summary.md"
            printf '\nМатериалы доступны локально\n\n' >> "$tmp/Summary.md"
            printf -- '- %s\n' "$@" >> "$tmp/Summary.md"
            result=Summary.md
            links "$tmp/$result"
        else
            result=Review.zip
        fi
        if [[ $result == Summary.md ]]; then unlink "$tmp/Review.zip"; fi
        (( $(size "$tmp/$result") <= 5000000 )) || die 'Сократите текст отчёта'
        [[ ! -e $result && ! -L $result ]] || die 'Результат уже существует'
        cp -n "$tmp/$result" "$result"
        cmp "$result" "$tmp/$result"
        unlink "$tmp/$result"
        rmdir "$tmp"
        trap - EXIT
        register download media "$@"
    fi
    bytes=$(size "$result")
    ((bytes <= 5000000)) || die 'Сократите текст отчёта'
    seal "$result"
    printf 'Передача %s, %s байт\n' "$result" "$bytes"
    if ((bytes > 2000000)); then printf 'Сократите подборку до целевых 2 МБ, если возможно.\n'; fi
    plan "$version"
    apply_plan "$(hash "$state/plan")"
}
case ${1:-preview} in
    preview) plan "${2:-}" ;;
    clean)
        [[ $# == 3 && $2 == --apply ]] || die 'Нужен clean --apply SHA_плана'
        apply_plan "$3" ;;
    register)
        (( $# >= 5 )) || die 'Нужны версия, каталог, назначение и файлы'
        select_version "$2"
        shift 2
        register "$@" ;;
    seal)
        [[ $# == 3 ]] || die 'Нужны версия и проверенный результат'
        select_version "$2"
        seal "$3" ;;
    close)
        [[ $# == 3 ]] || die 'Нужны версия и сохранённый отчёт'
        select_version "$2"
        verified || die 'Нет проверенного результата'
        [[ $3 == *.md ]] || die 'Сохраните отчёт Markdown'
        seal "$3"
        touch "$state/$version.closed" ;;
    pack)
        (( $# >= 3 )) || die 'Нужны версия и отчёт'
        select_version "$2"
        shift 2
        pack "$@" ;;
    *) die 'Команды preview, clean, register, pack, seal, close' ;;
esac
