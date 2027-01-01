# Карта ZombieRust

Android NativeActivity → `src/lib.rs` (`android_main`, Game, цикл кадров и события) → `vulkan.rs` (Renderer, поверхность, синхронизация, показ) → `pipeline.rs` (Graphics, загрузка, запись проходов). Rust, android-activity, ash, glam. Версии в Cargo.toml и Cargo.lock. GLSL → SPIR-V через build.rs. Манифест в AndroidManifest.xml.

| Задача | Путь и связи |
|---|---|
| Управление и движение | `input.rs` → `sim.rs` (Player, Pose, шаг, камера) → `level.rs` (Solid, опоры). `movement.rs` планирует опоры и строит визуальную позу на фиксированном шаге. `movement/upper.rs` рассчитывает визуальную позу корпуса, головы и рук. `movement/parts.rs` задаёт объёмы ног для меша и проверки, `movement/{check,body_check}.rs` проверяют объёмы методом разделяющих осей и ведут численный аудит. Сценарии коленей и диагоналей описаны в `movement/route.rs`. `replay.rs` хранит сценарии, `gait_replay.rs` записывает повтор для меню «Тесты». |
| Мир | `scene.rs` (Scene, Vertex, герой, К2/К3) → `scene/yard.rs`, `scene/workshop.rs`. `trace.rs` строит дерево теней и дерево точных граней для указателя и вторичных лучей. Поза ног общая для меша, теней и контактов. |
| Тени | `sun.rs` → `pipeline/shadow.rs`, `mask.rs` → `shaders/sun.vert`, `rays.frag`, `course.frag`. |
| Материалы и свет | `pipeline/material.rs` (ресурсы и специализация), `wear.rs`, `environment.rs`, `lighting.rs` (сетка навеса, контакты). `atmosphere.rs` → `shaders/atmosphere.glsl`. `course.vert` и `course.frag` подключают `materials.glsl`. `pipeline/rt.rs` → `rt_effect.frag` и `rt_lighting.glsl`. `pipeline/pt.rs` использует тот же BVH в `pt.comp`, хранит сырую HDR-сумму. `pipeline/pt/schedule.rs` планирует участки и сброс снимка сцены. `pt_denoise.comp` собирает отдельный буфер вывода и фильтрует только по выбору пользователя. |
| Интерфейс | `monitor/mod.rs` → `monitor/menu.rs` (навигация и жесты), `monitor/menu/help.rs` (ID и справка), `settings.rs`, `hardware.rs`. `pipeline/hud.rs`, `shaders/hud.*`, `assets/fonts`. `dialog.rs` и `window.rs` для Android. |
| Частицы | `particles.rs` принимает постановку стоп и опоры. `particles/{smoke,dust}.rs` содержат CPU-модели RallyNVX. `shaders/particle.*` рисуют прозрачный слой с проверкой глубины перед HUD. Эталон в `particles/tests.rs`. |
| Измерения | `gi_replay.rs` и `probe/gi.rs` для крупного плана кубов. `probe/pt.rs` проверяет выборки, отражения и сброс. `wall_replay.rs` → `benchmark.rs` и `pipeline/probe/walls.rs` (повтор старта и раздельная проверка яркости/видимости теней). `metrics.rs`, `timing.rs`, `adaptive.rs`, `verify.rs`. Различай GPU, DISPLAY, SUBMIT и FENCE. |

Тесты рядом с кодом (`#[test]`). Внеоконный Vulkan в `src/pipeline/probe.rs` и `probe/{rt,movement,lighting,reflections,daylight,ui,cluster,particles,walls}.rs`, отдельные прогоны `--ignored`. Команды и условия испытаний в [05_QA.md](05_QA.md). Сборка через `tools/build-android.sh`. Упаковка и ротация по [REPORTS.md](REPORTS.md).
