# Карта ZombieRust

Android NativeActivity → `src/lib.rs` (`android_main`, Game, цикл кадров и события) → `vulkan.rs` (Renderer, поверхность, синхронизация, показ) → `pipeline.rs` (Graphics, загрузка, запись проходов). Rust, android-activity, ash, glam. Версии в Cargo.toml и Cargo.lock. GLSL → SPIR-V через build.rs. Манифест в AndroidManifest.xml.

| Задача | Путь и связи |
|---|---|
| Управление и движение | `input.rs` → `sim.rs` (Player, Pose, шаг, камера) → `level.rs` (Solid, опоры). `replay.rs` для повторов. |
| Мир | `scene.rs` (Scene, Vertex, герой, К2/К3) → `scene/yard.rs`, `scene/workshop.rs`. `trace.rs` строит дерево для лучей. |
| Тени | `sun.rs` → `pipeline/shadow.rs`, `mask.rs` → `shaders/sun.vert`, `rays.frag`, `course.frag`. |
| Материалы и свет | `pipeline/material.rs` (ресурсы и специализация), `wear.rs`, `environment.rs`, `lighting.rs` (сетка навеса, контакты). `atmosphere.rs` → `shaders/atmosphere.glsl`. `course.vert` и `course.frag` подключают `materials.glsl`. |
| Интерфейс | `monitor/mod.rs` → `monitor/menu.rs`, `settings.rs`, `hardware.rs`. `pipeline/hud.rs`, `shaders/hud.*`, `assets/fonts`. `dialog.rs` и `window.rs` для Android. |
| Измерения | `benchmark.rs`, `metrics.rs`, `timing.rs`, `adaptive.rs`, `verify.rs`. Различай GPU, DISPLAY, SUBMIT и FENCE. |

Проверка переноса RallyNVX в подготовительной ветке — `src/pipeline/probe/rt.rs` → `shaders/rt.comp`, `rt_resolve.comp`, `rt.glsl`. Дерево и пересечения в `trace.rs` и `shaders/intersections.glsl`. Источник и условия в [licenses/RallyNVX/README.md](licenses/RallyNVX/README.md).

Тесты рядом с кодом (`#[test]`). Внеоконный Vulkan в `src/pipeline/probe.rs` и `probe/{lighting,reflections,daylight,ui,cluster}.rs`, отдельные прогоны `--ignored`. Команды и условия испытаний в [05_QA.md](05_QA.md). Сборка через `tools/build-android.sh`. Упаковка и ротация по [REPORTS.md](REPORTS.md).
