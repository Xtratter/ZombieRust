#!/usr/bin/env bash
set -euo pipefail
ZR_REVIEW_TEST=$(mktemp -d "$TMPDIR/zr-review.XXXXXXXX")
export ZR_REVIEW_TEST
root=$ZR_REVIEW_TEST
tool=tools/review.sh
run() { bash "$tool" "$@"; }
pass() { printf 'OK %s\n' "$1"; }
fail() { if run "$@" >/dev/null 2>&1; then exit 1; fi; }
# Убираем только собственные фикстуры внутри уникального каталога.
cleanup() {
    local item
    shopt -s globstar nullglob
    for item in "$root"/**/*; do
        if [[ -L $item || -f $item ]]; then unlink "$item"; fi
    done
    for item in "$root"/{build/k3-012/frames,build/k3-012,build/k3-014/frames,build/k3-014,build,download/012/frames,download/012,download/013/frames,download/013,download/014/frames,download/014,download,review-storage/pack.*,review-storage} "$root"; do
        if [[ -d $item ]]; then rmdir "$item"; fi
    done
}
trap cleanup EXIT
src=$root/build/k3-012/frames
dst=$root/download/012
mkdir -p "$src" "$dst/frames"
printf 'Тест\n' > "$dst/Report.md"
printf 'Снаружи\n' > "$root/other"
for name in frame changed link open keep unknown; do printf 'data' > "$src/$name.raw"; done
run register 012 export temp frames/{frame,changed,link,open,keep}.raw
run register 012 export keep frames/keep.raw
run preview >/dev/null
[[ -s $src/frame.raw && ! -s $root/review-storage/plan ]]
pass 'До экспорта очистка заблокирована'
run seal 012 Report.md
run preview >/dev/null
[[ -s $src/frame.raw && -s $root/review-storage/plan ]]
pass 'Предварительный просмотр'
fail clean --apply wrong
fail register 012 export temp frames/../other.raw
fail register 012 export temp frames/keep.apk
pass 'Неверный план, выход из каталога, APK'
token=$(sha256sum < "$root/review-storage/plan" | cut -d' ' -f1)
printf 'edit' > "$src/changed.raw"
unlink "$src/link.raw"
ln -s "$root/other" "$src/link.raw"
exec 8>>"$src/open.raw"
run clean --apply "$token"
[[ ! -e $src/frame.raw && $(cat "$src/changed.raw") == edit ]]
pass 'Подмена после просмотра'
[[ -L $src/link.raw && $(cat "$root/other") == Снаружи ]]
pass 'Внешняя ссылка'
[[ -e $src/open.raw ]]
exec 8>&-
pass 'Открытый файл'
[[ -s $src/unknown.raw && -s $src/keep.raw ]]
pass 'Посторонний и защищённый файлы'
fail clean --apply "$token"
run preview >/dev/null
run clean --apply "$(sha256sum < "$root/review-storage/plan" | cut -d' ' -f1)"
run preview >/dev/null
[[ ! -s $root/review-storage/plan && ! -e $src/open.raw ]]
pass 'Повторный запуск'
dst=$root/download/014
src=$root/build/k3-014/frames
mkdir -p "$src" "$dst/frames"
printf '[Кадр](frames/missing.png)\n' > "$dst/Report.md"
printf 'data' > "$src/new.raw"
run register 014 export temp frames/new.raw
fail pack 014 Report.md
[[ -s $src/new.raw ]]
pass 'Неверная ссылка и сохранение исходника'
printf '[Кадр](frames/a.png)\n' > "$dst/Report.md"
printf 'image' > "$dst/frames/a.png"
run pack 014 Report.md frames/a.png
unzip -tq "$dst/Review.zip"
[[ ! -e $src/new.raw && -s $dst/frames/a.png && -s $dst/Report.md ]]
pass 'Проверенная упаковка и автоматическая очистка'
run preview >/dev/null
[[ ! -s $root/review-storage/plan && -s $dst/Review.zip ]]
pass 'Защита активного этапа'
run close 014 Report.md
run preview >/dev/null
run clean --apply "$(sha256sum < "$root/review-storage/plan" | cut -d' ' -f1)"
[[ ! -e $dst/Review.zip && ! -e $dst/frames/a.png && -s $dst/Report.md ]]
pass 'Ротация после закрытия'
fail pack 012 Report.md
pass 'Закрытый этап защищён от переупаковки'
dst=$root/download/013
mkdir -p "$dst/frames"
head -c 5000001 /dev/urandom > "$dst/frames/b.png"
printf '![Кадр](frames/b.png)\n' > "$dst/Big.md"
run pack 013 Big.md frames/b.png
[[ -s $dst/Summary.md && ! -e $dst/Review.zip && -s $dst/frames/b.png ]]
grep -Fxq -- '- frames/b.png' "$dst/Summary.md"
pass 'Лимит 5 000 000 байт и сводка'
