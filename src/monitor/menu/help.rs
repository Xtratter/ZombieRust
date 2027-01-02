use super::*;

struct Entry {
    id: &'static str,
    description: &'static str,
    cost: &'static str,
}

const RT_AO_COST: &str = "GPU. К3.015, POCO F3, «Баланс» 600×270: среднее +27,85…27,98 мс на смешанном маршруте, +48,34…48,48 мс в мастерской.";
const RT_REF_COST: &str = "GPU. К3.015, POCO F3, «Баланс» 600×270: среднее +9,90…11,22 мс на смешанном маршруте, +15,09…15,30 мс в мастерской.";
const RT_GI_COST: &str = "GPU. К3.015, POCO F3, «Баланс» 600×270: среднее +37,77…37,95 мс на смешанном маршруте, +71,38…72,26 мс в мастерской.";
const RT_ALL_COST: &str = "GPU. К3.015, POCO F3, «Баланс» 600×270: среднее +58,83…59,05 мс на смешанном маршруте, +110,73…113,07 мс в мастерской. Память RT +5,24 МБ; первый запуск около 93 мс.";

fn entry(choice: Choice) -> Option<Entry> {
    Some(match choice {
        Camera(item) => {
            let (id, _, description) = item.help();
            Entry {
                id,
                description,
                cost: item.cost(),
            }
        }
        View => Entry {
            id: "game.view",
            description: "Переключает исходный полигон К2 и графический режим К3.",
            cost: "К3 включает 3D-графику и её настройки. Стоимость зависит от профиля.",
        },
        Brake => Entry {
            id: "game.movement.brake",
            description: "Выбирает профиль остановки. Профиль Б принят для игры. Чтобы переключить, остановитесь.",
            cost: "CPU. Стоимость профилей отдельно не измерена.",
        },
        Workshop => Entry {
            id: "game.workshop",
            description: "Переносит в мастерскую для осмотра поверхностей. Повторное нажатие возвращает на полигон.",
            cost: "GPU. Нагрузка зависит от содержимого сцены.",
        },
        Inspect => Entry {
            id: "game.inspect",
            description: "Переносит к стенду и направляет камеру на образцы материалов.",
            cost: "GPU. Нагрузка зависит от содержимого кадра.",
        },
        Steel => Entry {
            id: "game.steel",
            description: "Переносит к трём образцам стали для сравнения их вида.",
            cost: "GPU. Нагрузка зависит от содержимого кадра.",
        },
        Cursor => Entry {
            id: "interface.cursor.enabled",
            description: "Показывает точку в центре игрового экрана.",
            cost: "Оценка. GPU рисует небольшой элемент HUD.",
        },
        CursorSize => Entry {
            id: "interface.cursor.size",
            description: "Меняет диаметр центральной точки. Включите точку в разделе «Указатель».",
            cost: "Оценка. GPU обрабатывает площадь точки.",
        },
        CursorLabels => Entry {
            id: "interface.cursor.labels",
            description: "Показывает тип поверхности под точкой. Режим образцов выводит подписи на стенде. Сначала включите точку.",
            cost: "CPU. Поиск видимой поверхности. GPU рисует короткую подпись. Не измерено.",
        },
        RowSize => Entry {
            id: "interface.appearance.rows",
            description: "Меняет высоту строк без изменения размера шрифта.",
            cost: "Только меню.",
        },
        Blur => Entry {
            id: "interface.appearance.blur",
            description: "Размывает фон паузы. Ноль оставляет резкий снимок.",
            cost: "GPU при обновлении снимка.",
        },
        Grain => Entry {
            id: "interface.appearance.grain",
            description: "Добавляет зерно фону меню. Ноль отключает эффект.",
            cost: "GPU в паузе.",
        },
        Animations => Entry {
            id: "interface.appearance.animation",
            description: "Включает плавную смену страниц.",
            cost: "Перестроение геометрии меню на время перехода.",
        },
        Inertia => Entry {
            id: "interface.scroll.inertia",
            description: "Продолжает прокрутку после отпускания пальца. Отключите для мгновенной остановки списка.",
            cost: "На игровой кадр не влияет.",
        },
        Compare => Entry {
            id: "graphics.compare",
            description: "Снимки одной сцены с исходными и текущими настройками.",
            cost: "Кадры рассчитываются по очереди и сохраняются для просмотра.",
        },
        RenderChoice => Entry {
            id: "graphics.method",
            description: "Выбирает единственный метод рендера. Path Tracing экспериментальный.",
            cost: "Path Tracing может считать кадр дольше секунды. Зависит от разрешения, spp и сцены.",
        },
        QualityPreset => Entry {
            id: "graphics.quality.preset",
            description: "Меняет растровый профиль или уровень активного Hybrid RT.",
            cost: "Тени и детали высокого профиля увеличивают нагрузку GPU.",
        },
        Target => Entry {
            id: "graphics.fps.target",
            description: "Задаёт целевую частоту. Высокая цель сокращает доступное время кадра. Фактическая частота зависит от устройства и нагрузки.",
            cost: "CPU и GPU. На высокой цели система может быстрее снизить качество.",
        },
        Priority => Entry {
            id: "graphics.fps.priority",
            description: "Выбирает, как адаптация RT-теней распределяет запас времени между скоростью и качеством.",
            cost: "GPU. Результат зависит от сцены и уровня RT-теней. Не измерено отдельно.",
        },
        Load => Entry {
            id: "graphics.fps.load",
            description: "Разрешает адаптации RT-теней учитывать длительность кадра. Включите RT 009 в разделе «Тени».",
            cost: "Оценка. Небольшой расчёт CPU и возможное снижение нагрузки GPU.",
        },
        Thermal => Entry {
            id: "graphics.fps.thermal",
            description: "Разрешает адаптации RT-теней реагировать на температурное ограничение, если Android сообщает его.",
            cost: "CPU. Используются системные показания. Нагрузка GPU зависит от реакции адаптации.",
        },
        Sensitivity => Entry {
            id: "graphics.fps.sensitivity",
            description: "Управляет скоростью реакции адаптации RT-теней на изменение нагрузки.",
            cost: "GPU. Влияет на частоту смены качества. Не измерено отдельно.",
        },
        Min => Entry {
            id: "graphics.fps.minimum",
            description: "Нижний предел качества RT-теней. Повышайте, если нужно сохранить детализацию под нагрузкой.",
            cost: "GPU. Высокий минимум ограничивает снижение стоимости теней.",
        },
        Max => Entry {
            id: "graphics.fps.maximum",
            description: "Верхний предел качества RT-теней. Снижайте, чтобы ограничить нагрузку в лёгких кадрах.",
            cost: "GPU. Более высокий потолок может увеличить время кадра.",
        },
        Pcss => Entry {
            id: "graphics.shadows.pcss",
            description: "Разрешает адаптивным теням перейти на PCSS при недостатке времени кадра.",
            cost: "GPU. Цена зависит от выбранного режима и сцены.",
        },
        Temporal => Entry {
            id: "graphics.shadows.temporal",
            description: "Использует историю кадров для стабилизации RT-теней в адаптивном режиме.",
            cost: "GPU и память. Используется буфер предыдущего кадра. Не измерено отдельно.",
        },
        RasterShadowSwitch => Entry {
            id: "graphics.raster.shadows.enabled",
            description: "Включает растровые тени. Профиль выбирается в дополнительных параметрах освещения. Лучевые тени настраиваются в группе Ray Tracing.",
            cost: "GPU и память. Карты теней добавляют отдельный проход.",
        },
        Shadows => Entry {
            id: "graphics.shadows.mode",
            description: "Выбирает отсутствие теней, карты теней или лучевые тени. RT 009 адаптирует качество; RT 008 работает с фиксированным качеством.",
            cost: "GPU и память. Лучевые тени могут заметно увеличить время кадра. Зависит от режима и сцены.",
        },
        Azimuth => Entry {
            id: "graphics.shadows.azimuth",
            description: "Поворачивает солнце по горизонту. Меняется направление теней и света.",
            cost: "GPU. Стоимость зависит от того, какие поверхности попадают в тень.",
        },
        Elevation => Entry {
            id: "graphics.shadows.elevation",
            description: "Переключает высоту солнца. Низкое солнце даёт длинные тени.",
            cost: "GPU. Стоимость зависит от сцены и режима теней.",
        },
        Radius => Entry {
            id: "graphics.shadows.radius",
            description: "Меняет угловой размер солнца. Более крупный диск даёт более мягкую полутень.",
            cost: "GPU. Цена зависит от режима теней и ширины полутени.",
        },
        Materials => Entry {
            id: "graphics.material.mode",
            description: "Выбирает классическое освещение К3.009 или PBR. PBR нужен для нормалей, микрорельефа и дополнительных световых эффектов.",
            cost: "GPU. Цена PBR зависит от включённых эффектов.",
        },
        Normals => Entry {
            id: "graphics.material.normals",
            description: "Добавляет мелкий рельеф бетону и металлу. Для эффекта включите PBR.",
            cost: "GPU. Расчёт дополнительных нормалей. Не измерено в К3.016.",
        },
        Effect(1) => Entry {
            id: "graphics.material.wear",
            description: "Добавляет сколы, загрязнение и потёртости PBR-материалов.",
            cost: "GPU. Процедурный расчёт. Не измерено в К3.016.",
        },
        Effect(2) => Entry {
            id: "graphics.material.roughness",
            description: "Меняет ширину и яркость бликов внутри одной PBR-поверхности.",
            cost: "GPU. Процедурный расчёт шероховатости. Не измерено в К3.016.",
        },
        Effect(4) => Entry {
            id: "graphics.material.ao",
            description: "Приглушает рассеянный свет в порах и углублениях PBR-материалов.",
            cost: "GPU. Локальный расчёт материала. Не измерено в К3.016.",
        },
        Effect(8) => Entry {
            id: "graphics.material.ibl",
            description: "Добавляет PBR-материалам реакцию на цвет света окружения. Включите IBL для локальных отражений.",
            cost: "GPU. Дополнительное освещение. Не измерено в К3.016.",
        },
        Atmosphere => Entry {
            id: "graphics.sky.model",
            description: "Переключает атмосферное небо и режим RC4. Атмосфера даёт дымку и рассеянный свет.",
            cost: "GPU. Дополнительное затенение неба и сцены. Не измерено в К3.016.",
        },
        Clouds => Entry {
            id: "graphics.sky.clouds",
            description: "Меняет покрытие облаками. Видно при включённой атмосфере.",
            cost: "GPU. Дополнительные вычисления неба. Не измерено в К3.016.",
        },
        Wind => Entry {
            id: "graphics.sky.wind",
            description: "Двигает облака в атмосферном режиме. Включите атмосферу.",
            cost: "Оценка. Меняет фазу облаков в шейдере GPU.",
        },
        Haze => Entry {
            id: "graphics.sky.haze",
            description: "Усиливает воздушную перспективу и дымку вдали. Включите атмосферу.",
            cost: "GPU. Не измерено отдельно.",
        },
        Ambient => Entry {
            id: "graphics.sky.ambient",
            description: "Меняет яркость рассеянного света в тени. Включите атмосферу.",
            cost: "GPU. Параметр освещения. Не измерено отдельно.",
        },
        ResetSky => Entry {
            id: "graphics.sky.reset",
            description: "Восстанавливает исходное небо, облачность, дымку и рассеянный свет.",
            cost: "Сам сброс на игровой кадр не влияет. Затем действует стоимость выбранных эффектов.",
        },
        Local => Entry {
            id: "graphics.reflection.enabled",
            description: "Включает локальные отражения на блестящих поверхностях. Включите PBR и IBL.",
            cost: "GPU. В режиме К3.012 стоимость здесь не измерена. Для RT см. «Метод отражений».",
        },
        Intensity => Entry {
            id: "graphics.reflection.power",
            description: "Меняет силу локальных отражений. Сначала включите эффект, PBR и IBL.",
            cost: "GPU. Изменяет вес вклада. Не измерено отдельно.",
        },
        ResetLocal => Entry {
            id: "graphics.reflection.reset",
            description: "Отключает локальные отражения и возвращает исходные метод и интенсивность.",
            cost: "Сам сброс на игровой кадр не влияет.",
        },
        Bounce => Entry {
            id: "graphics.bounce.enabled",
            description: "Освещает поверхности светом от окружения и соседней геометрии. Включите PBR и атмосферу.",
            cost: "GPU. В режиме К3.013 не измерено в этой итерации. Для RT см. «Метод подсветки».",
        },
        Gait => Entry {
            id: "game.movement.gait",
            description: "Переключает анимированную ходьбу, бег и спринт. Для сравнения вернитесь к стандартной позе. В первом лице базовый шаг всегда включён для видимого тела.",
            cost: "CPU. Расчёт позы. В К3.014 замерялся вместе с подстройкой стоп.",
        },
        BodyMotion => Entry {
            id: "motion.body",
            description: "Связывает плечи, руки и наклон корпуса с опорой и движением. Выключение плавно гасит движение.",
            cost: "Визуальная поза на шаге симуляции. Цена измерена в отчёте К3.020.",
        },
        BodyPower => Entry {
            id: "motion.body_power",
            description: "Сила работы корпуса и рук. Походка и подстройка стоп имеют свои настройки.",
            cost: "Смена амплитуды сохраняет число сегментов и проходов.",
        },
        FootPlacement => Entry {
            id: "game.movement.feet",
            description: "Стопы повторяют наклон поверхности. На рампе и ступенях ноги лучше опираются на землю.",
            cost: "CPU. Дополнительный расчёт позы. В К3.014 замерялся вместе с походкой.",
        },
        BouncePower => Entry {
            id: "graphics.bounce.power",
            description: "Меняет интенсивность отражённого света. Сначала включите эффект в PBR с атмосферой.",
            cost: "GPU. Изменяет вес вклада. Не измерено отдельно.",
        },
        Contact => Entry {
            id: "graphics.contact.enabled",
            description: "Затемняет углы около опор и стыков. Включите PBR.",
            cost: "GPU. В режиме К3.013 не измерено в этой итерации. Для RT см. «Метод контакта».",
        },
        ContactPower => Entry {
            id: "graphics.contact.power",
            description: "Меняет силу потемнения около опор. Сначала включите контактное затенение и PBR.",
            cost: "GPU. Изменяет вес вклада. Не измерено отдельно.",
        },
        ResetLight => Entry {
            id: "graphics.light.reset",
            description: "Отключает контактное затенение и отражённый свет, возвращает исходные методы и силу.",
            cost: "Сам сброс на игровой кадр не влияет.",
        },
        RayEnable => Entry {
            id: "graphics.rt.enabled",
            description: "Включает сохранённые лучевые эффекты после подтверждения. При выключении действуют обычные тени, затенение, свет и отражения. Профиль и выбор эффектов сохраняются.",
            cost: "GPU и память. Стоимость зависит от эффектов. Замеры К3.015 указаны в карточках отдельных эффектов.",
        },
        RayShadow => Entry {
            id: "graphics.rt.shadows",
            description: "Выбирает RT 008 или адаптивные RT 009. Выбор сохраняется и действует при включённом Ray Tracing. Обычный режим задаётся на странице «Графика → Тени».",
            cost: "GPU и память. Лучевая маска дополняет карту теней. Стоимость зависит от профиля, положения игрока и солнца.",
        },
        RayAo => Entry {
            id: "graphics.contact.method",
            description: "Выбирает приближение К3.013 или лучевое контактное затенение. Включите контактное затенение и PBR.",
            cost: RT_AO_COST,
        },
        RayGi => Entry {
            id: "graphics.bounce.method",
            description: "Выбирает приближение К3.013 или лучевую подсветку. Включите отражённый свет, PBR и атмосферу.",
            cost: RT_GI_COST,
        },
        RayReflection => Entry {
            id: "graphics.reflection.method",
            description: "Выбирает локальное приближение К3.012 или лучевые отражения. Включите локальные отражения, PBR и IBL.",
            cost: RT_REF_COST,
        },
        RayQuality => Entry {
            id: "graphics.rt.quality",
            description: "Задаёт разрешение лучевых эффектов материала и освещения: 1/5, 1/4 или 1/3 от размера кадра по каждой оси.",
            cost: "Оценка. GPU и память. Чем больше разрешение, тем дороже проход. См. замер профиля «Баланс».",
        },
        PtOn => Entry {
            id: "ray.path",
            description: "Экспериментальная трассировка от камеры. Системная кнопка Назад возвращает гибридный RT.",
            cost: "Высокая нагрузка на GPU. Начинайте с 1 spp и 1/16. Замеры приведены в отчёте К3.019.",
        },
        PtExit => Entry {
            id: "ray.hybrid",
            description: "Возвращает прежние настройки гибридных теней, отражений и GI.",
            cost: "Освобождает рабочие буферы Path Tracing.",
        },
        PtDenoise => Entry {
            id: "path.denoise",
            description: "Фильтрует результат по глубине и нормали. Сырая HDR-сумма не меняется.",
            cost: "Один дополнительный вычислительный проход.",
        },
        PtAccumulate => Entry {
            id: "path.accumulate",
            description: "Усредняет независимые HDR-выборки в неподвижной сцене.",
            cost: "Одна порция на кадр до лимита. После лимита интегратор ждёт изменения сцены.",
        },
        PtPaused => Entry {
            id: "graphics.path.pause",
            description: "Останавливает порции PT и оставляет последний готовый кадр. Расчёт можно продолжить.",
            cost: "Во время паузы новые лучи не рассчитываются.",
        },
        PtStats => Entry {
            id: "graphics.path.telemetry",
            description: "Показывает сетку и spp последнего кадра PT, время расчёта и частоту публикаций.",
            cost: "Небольшой текст HUD. Частота считается по завершениям Vulkan.",
        },
        PtPreviewOn => Entry {
            id: "graphics.path.preview.enabled",
            description: "При заметном движении камеры разрешает отдельную сетку предпросмотра. Без неё все проходы используют основную сетку.",
            cost: "GPU. Большая сетка в движении может обновляться значительно реже.",
        },
        PtPreviewResolution => Entry {
            id: "graphics.path.preview.resolution",
            description: "Задаёт сетку только для предпросмотра. Vulkan заранее резервирует буферы для большей из двух сеток.",
            cost: "GPU и память. Более крупная сетка требует больше лучей и памяти.",
        },
        PtPreviewSamples => Entry {
            id: "graphics.path.preview.samples",
            description: "Число выборок в одном кадре предпросмотра. Основное накопление ведётся отдельно.",
            cost: "GPU. Каждая дополнительная выборка добавляет трассировку.",
        },
        PtPreviewAuto => Entry {
            id: "graphics.path.preview.auto",
            description: "Возвращает основную сетку после остановки. Если выключено, предпросмотр после движения удерживается до заморозки или отключения предпросмотра.",
            cost: "При возврате стоимость определяется основной сеткой.",
        },
        PtPreviewDelay => Entry {
            id: "graphics.path.preview.delay",
            description: "Время устойчивого положения камеры перед автоматическим возвратом к основной сетке.",
            cost: "Меняет время переключения, а не объём выбранной сетки.",
        },
        PtFreeze => Entry {
            id: "path.freeze",
            description: "Останавливает симуляцию и ветер для прогрессивного просмотра.",
            cost: "Сохраняет текущую позу и позволяет накапливать выборки.",
        },
        PtReset => Entry {
            id: "path.reset",
            description: "Сбрасывает накопленные выборки и запускает независимую последовательность.",
            cost: "Новый прогон до лимита.",
        },
        PtPixels => Entry {
            id: "path.native",
            description: "Показывает исходные пиксели по центру в масштабе 1:1.",
            cost: "Число лучей сохраняется.",
        },
        PtResolution => Entry {
            id: "path.resolution",
            description: "Меняет сетку первичных лучей. В движении виден помеченный предпросмотр. Для детального кадра заморозьте симуляцию.",
            cost: "Время зависит от сетки, числа отражений и сцены.",
        },
        PtSamples => Entry {
            id: "path.samples",
            description: "Число независимых выборок на пиксель за обновление.",
            cost: "Переход с 1 spp на 2 spp удваивает число первичных лучей.",
        },
        PtBounces => Entry {
            id: "path.bounces",
            description: "Максимальное число продолжений после первичного попадания.",
            cost: "Каждое продолжение может добавить основной и теневой луч.",
        },
        PtLimit => Entry {
            id: "path.limit",
            description: "Число выборок на пиксель в неподвижной сцене.",
            cost: "Влияет на время до сходимости. Размер буферов сохраняется.",
        },
        RayPreview => Entry {
            id: "graphics.rt.preview",
            description: "Временно включает три лучевых эффекта сразу в PBR. При отключении восстанавливает выбранные методы.",
            cost: RT_ALL_COST,
        },
        Scale => Entry {
            id: "interface.text.scale",
            description: "Меняет размер текста и строк меню. Подходит для мелкого экрана.",
            cost: "На игровой кадр не влияет.",
        },
        Reset => Entry {
            id: "interface.reset.all",
            description: "Возвращает исходные настройки игры, графики и интерфейса. Запрашивает подтверждение.",
            cost: "Сам сброс на игровой кадр не влияет. Затем действует стоимость исходных настроек.",
        },
        ResetUi => Entry {
            id: "interface.reset",
            description: "Возвращает исходные опции указателя, меню и монитора.",
            cost: "На игровой кадр влияет только восстановленная видимость элементов HUD.",
        },
        Poco => Entry {
            id: "graphics.preset.poco60",
            description: "Применяет игровой профиль POCO F3 60, включая настройки теней и частоты. Запрашивает подтверждение.",
            cost: "CPU, GPU и память. Нагрузка зависит от уровня адаптивных теней и сцены.",
        },
        Benchmark => Entry {
            id: "tests.shadows",
            description: "Запускает замер вариантов теней на фиксированных сценах. Результат сохраняется в отчёт.",
            cost: "Временная нагрузка CPU/GPU во время теста. Настройки игрового кадра восстанавливаются.",
        },
        MaterialTest => Entry {
            id: "tests.materials",
            description: "Сравнивает классические и PBR-материалы на одинаковых сценах.",
            cost: "Временная нагрузка CPU/GPU во время теста.",
        },
        Verify => Entry {
            id: "tests.verify60",
            description: "Проверяет профиль на цель 60 FPS и формирует отчёт по времени кадра.",
            cost: "Временная нагрузка CPU/GPU во время теста.",
        },
        Quick => Entry {
            id: "tests.quick",
            description: "Запускает короткую автоматическую проверку на фиксированных сценах.",
            cost: "Временная нагрузка CPU/GPU во время теста.",
        },
        Sequence => Entry {
            id: "tests.sequence",
            description: "Проверяет 60 FPS и затем выполняет длительный прогон.",
            cost: "Длительная нагрузка CPU/GPU. Возможен нагрев.",
        },
        Endurance => Entry {
            id: "tests.adaptive",
            description: "Проверяет работу адаптивных теней во время длительной нагрузки.",
            cost: "Длительная нагрузка CPU/GPU. Возможен нагрев.",
        },
        GaitReplay => Entry {
            id: "tests.gait",
            description: "Восьмисекундный повтор: стрейф с реверсом, ходьба, диагональ, поворот и прыжок. Повтор включает походку и использует выбранную подстройку стоп. Сохраняет дистанцию и число постановок.",
            cost: "Короткая игровая нагрузка на CPU и GPU. Подготовка пути выполняется один раз при запуске.",
        },
        GiReplay => Entry {
            id: "tests.gi_cubes",
            description: "Восьмисекундный проход у двух кубов. Зафиксированы камера, освещение, PBR и GI Баланс. После повтора действуют прежние настройки.",
            cost: "Короткий прогон с лучевой подсветкой. Стоимость зависит от GPU.",
        },
        WallReplay => Entry {
            id: "tests.walls_start",
            description: "Восьмисекундный повтор walls-start-v1. Камера возвращается к штатному старту после поворотов и смещения. Действуют текущие графика, солнце и режим теней.",
            cost: "Короткая игровая нагрузка на CPU и GPU. Результат сохраняется отдельно.",
        },
        Long60 => Entry {
            id: "tests.long60",
            description: "Измеряет стабильность профиля 60 FPS под длительной нагрузкой.",
            cost: "Длительная нагрузка CPU/GPU. Возможен нагрев.",
        },
        Last => Entry {
            id: "diagnostics.last",
            description: "Открывает сохранённый результат последнего теста.",
            cost: "На игровой кадр не влияет.",
        },
        Short => Entry {
            id: "diagnostics.short",
            description: "Открывает отчёт проверки 60 FPS, если тест был выполнен.",
            cost: "На игровой кадр не влияет.",
        },
        Long => Entry {
            id: "diagnostics.long",
            description: "Открывает сохранённый длительный отчёт.",
            cost: "На игровой кадр не влияет.",
        },
        Journal => Entry {
            id: "diagnostics.journal",
            description: "Открывает историю диагностики и доступные записи проверок.",
            cost: "На игровой кадр не влияет.",
        },
        Diagnostics => Entry {
            id: "diagnostics.vulkan",
            description: "Открывает сведения о Vulkan, GPU, дисплее и выбранном режиме представления кадров.",
            cost: "На игровой кадр не влияет.",
        },
        CopyReport => Entry {
            id: "diagnostics.copy",
            description: "Копирует текст отчёта целиком в буфер Android.",
            cost: "Разовое копирование на CPU. На игровой кадр не влияет.",
        },
        Close => Entry {
            id: "menu.resume",
            description: "Закрывает меню и возобновляет игру.",
            cost: "На игровой кадр не влияет.",
        },
        TestReport(_) => Entry {
            id: "diagnostics.test_result",
            description: "Открывает результат выбранного теста. Для обновления заново запустите тест.",
            cost: "На игровой кадр не влияет.",
        },
        #[cfg(test)]
        Options => Entry {
            id: "graphics.fps",
            description: "Открывает настройки цели кадров.",
            cost: "На игровой кадр не влияет.",
        },
        #[cfg(test)]
        Back => Entry {
            id: "menu.back",
            description: "Возвращает к предыдущей странице.",
            cost: "На игровой кадр не влияет.",
        },
        Setting(0) => Entry {
            id: "interface.hud.enabled",
            description: "Показывает встроенный монитор. При отключении прекращает сбор показателей.",
            cost: "CPU и GPU. Сбор вне игрового потока плюс отрисовка HUD.",
        },
        Setting(1) => Entry {
            id: "interface.hud.version",
            description: "Показывает версию и номер сборки.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(2) => Entry {
            id: "interface.hud.fps",
            description: "Показывает FPS и 1% Low; FPS SUBMIT означает отправку кадров.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(3) => Entry {
            id: "interface.hud.frame",
            description: "Показывает время кадра, p95, p99 и длинные кадры.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(4) => Entry {
            id: "interface.hud.cpu",
            description: "Показывает загрузку процесса CPU APP.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(5) => Entry {
            id: "interface.hud.cpu_temp",
            description: "Показывает температуру CPU из доступного профиля Android либо N/A.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(6) => Entry {
            id: "interface.hud.gpu",
            description: "Показывает загрузку GPU из доступного системного счётчика либо N/A.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(7) => Entry {
            id: "interface.hud.gpu_temp",
            description: "Показывает температуру GPU из доступного системного источника либо N/A.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(8) => Entry {
            id: "interface.hud.memory",
            description: "Показывает резидентную память процесса, если доступна.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(9) => Entry {
            id: "interface.hud.thermal",
            description: "Показывает системное состояние температурного ограничения либо N/A.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(10) => Entry {
            id: "interface.hud.size",
            description: "Меняет шрифт монитора.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(11) => Entry {
            id: "interface.hud.opacity",
            description: "Меняет прозрачность текста и подложки монитора.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(12) => Entry {
            id: "interface.hud.position",
            description: "Смещает монитор в доступной зоне между управлением.",
            cost: "Оценка. Стоимость зависит от мониторинга и объёма текста HUD.",
        },
        Setting(13) => Entry {
            id: "interface.hud.rate",
            description: "Меняет интервал обновления показателей. Системные опросы могут происходить реже.",
            cost: "Оценка. Влияет на частоту обновления геометрии HUD на CPU.",
        },
        Smoke => Entry {
            id: "graphics.particles.smoke",
            description: "Включает тестовый источник дыма под навесом мастерской. Перейдите туда через «Игра → Мастерская».",
            cost: "CPU и GPU. К3.016, POCO F3, мастерская, RT 009 уровень 2, частицы «Баланс»: среднее GPU +0,43 мс, CPU подготовки +1,70 мс. Разовый запуск конвейера вне замера.",
        },
        Dust => Entry {
            id: "graphics.particles.dust",
            description: "Поднимает пыль при постановке стоп и приземлении. Больше видно на сухой площадке. На мокрой плите и чистой стали пыли нет.",
            cost: "CPU и GPU. К3.016, POCO F3, мастерская, RT 009 уровень 2, частицы «Баланс»: среднее GPU +0,16 мс, CPU подготовки +0,56 мс. Память ограничена пулом частиц.",
        },
        SmokePower => Entry {
            id: "graphics.particles.smoke_power",
            description: "Меняет расход тестового источника дыма. Для сравнения включите дым и перейдите в мастерскую.",
            cost: "Оценка. Больше расход даёт больше работы CPU и полупрозрачных пикселей GPU.",
        },
        DustPower => Entry {
            id: "graphics.particles.dust_power",
            description: "Меняет выброс пыли на один контакт. Сила контакта и материал также влияют на результат. Включите пыль.",
            cost: "Оценка. Больше частиц увеличивает нагрузку CPU и GPU, память ограничена.",
        },
        ParticleQuality => Entry {
            id: "graphics.particles.quality",
            description: "Ограничивает покрытие экрана и число отрисованных частиц до 36, 76 или 144. Шаг и коэффициенты движения сохраняются.",
            cost: "Оценка. GPU. Большее число частиц может увеличить стоимость прозрачного слоя.",
        },
        EditHud => Entry {
            id: "interface.hud.edit",
            description: "Меняет расположение кнопок управления и свойства раскладки.",
            cost: "Только HUD.",
        },
        MaterialPrevious | MaterialNext | MaterialReturn => Entry {
            id: "tools.materials",
            description: "Перелистывает образцы в мастерской или возвращает к виду игрока.",
            cost: "Обычный кадр сцены.",
        },
        Effect(_) | Setting(_) => return None,
    })
}

pub(super) fn id(choice: Choice) -> Option<&'static str> {
    entry(choice).map(|item| item.id)
}

pub(super) fn brief_cost(action: Action) -> Option<&'static str> {
    let choice = match action {
        Apply(c) | Open(Pick(c)) => c,
        _ => return None,
    };
    Some(match choice {
        Shadows | RasterShadowSwitch => "GPU · карты теней",
        Atmosphere => "GPU · небо и рассеяние",
        Load | Target => "GPU · бюджет кадра",
        Thermal => "Android · статус нагрева",
        Materials | Normals => "GPU · освещение и детали материала",
        Local | RayReflection => "GPU · отражения",
        RayShadow => "GPU · ближние лучи и дальние тени",
        RayAo => "GPU · затенение у опор",
        RayGi => "GPU · отражённый свет",
        PtResolution | PtSamples | PtBounces => "GPU и память · сложность трассировки",
        PtDenoise => "GPU · фильтрация готового кадра",
        PtAccumulate | PtLimit => "GPU · повторные проходы",
        ParticleQuality | Smoke | Dust => "CPU и GPU · прозрачные частицы",
        FootPlacement | Gait | BodyMotion => "CPU · расчёт визуальной позы",
        _ => return None,
    })
}

fn page_description(page: Page) -> &'static str {
    match page {
        Sections => "Выбор раздела игрового меню.",
        Game => "Камера, движение и способы осмотра полигона.",
        Page::Camera => "Вид, отклик обзора, собственное тело и эффекты устойчивости.",
        Graphics => "Цель кадров, тени, свет, материалы и атмосфера.",
        Interface => "Указатель, текст, прокрутка и встроенный монитор.",
        Page::Tools => "Проверка производительности, стена материалов и диагностические параметры.",
        Page::Appearance => "Масштаб текста, строк и эффекты фона паузы.",
        Page::HudEditor => "Положение, размер и прозрачность кнопок управления.",
        Tests => "Каталог автоматических проверок с длительностью и последним результатом.",
        Page::Diagnostics => "Сведения об устройстве и сохранённые отчёты.",
        Quality => "Цель кадров, игровой профиль и общее качество лучевых эффектов.",
        Page::Advanced => "Условия реакции адаптивных теней и допустимые уровни качества.",
        Page::Shadows => "Вид теней, положение солнца и мягкость полутени.",
        Page::Ray => "Общий выключатель, профиль и независимые лучевые эффекты.",
        Page::RayShadows => "Выбор между обычными тенями, RT 008 и адаптивными RT 009.",
        Page::RayReflections => "Лучевые отражения PBR. Для включения нужны PBR и IBL.",
        Page::RayContact => "Лучевое затенение около опор. Для включения нужен PBR.",
        Page::RayLight => "Лучевой непрямой свет. Для включения нужны PBR и атмосфера.",
        Page::RayAdvanced => "Пределы RT 009, резервный PCSS, история и предпросмотр.",
        Page::PtAdvanced => "Управление выборками, отражениями, заморозкой и точным масштабом PT.",
        Page::PtPreview => "Предпросмотр при движении, его сетка, выборки и задержка возврата.",
        Page::LightingAdvanced => "Параметры полутени и атмосферы.",
        Page::RenderMethod => "Выбор между основным гибридным RT и экспериментальным Path Tracing.",
        Page::Materials => "Модель освещения поверхностей, детали и локальные отражения.",
        Sky => "Небо, облака, дымка и рассеянный свет.",
        Lighting => "Контактное затенение и отражённый свет.",
        Movement => "Походка и подстройка ног к поверхности.",
        Aim => "Точка в центре и подписи под указателем.",
        Page::Hud => "Видимость, вид и обновление монитора.",
        Page::Particles => "Дым в мастерской, пыль от опор и качество прозрачного слоя.",
        Metrics => "Отдельные строки монитора. Включите монитор, чтобы их видеть.",
        Page::TestGroup(false) => "Короткие проверки отдельных эффектов и цели кадров.",
        Page::TestGroup(true) => "Длительные проверки под нагрузкой и при нагреве.",
        Report => "Сводка сохранённого результата.",
        Log => "Полный сохранённый результат. Прокрутите или используйте копирование.",
        Pick(_) | Confirm(_) | Test(_) => unreachable!(),
    }
}

impl Navigation {
    pub fn hold_on_release(&mut self, layout: Layout, id: i32, pos: Vec2, now: Instant) -> bool {
        self.press.is_some_and(|p| {
            p.id == id
                && pos.distance(p.start) <= 8. * layout.dp
                && now.saturating_duration_since(p.started) >= HOLD
        }) && self.advance_gestures(now)
    }

    pub(super) fn help_info(
        &self,
        target: HelpTarget,
        state: State,
    ) -> (String, String, String, String) {
        let action = target.action;
        let choice = match action {
            Apply(c)
            | Select(c, _)
            | Step(c, _)
            | Action::Slide(c, _)
            | Open(Pick(c) | Confirm(c) | Test(c)) => Some(c),
            _ => None,
        };
        if choice == Some(View) && !self.legacy() {
            return (
                "Вид".into(),
                "Доступен вид от третьего лица. Для вида от первого лица нужна отдельная механика."
                    .into(),
                String::new(),
                "game.view".into(),
            );
        }
        let Some(c) = choice else {
            let (title, des) = match action {
                Open(page) => (page.title(), page_description(page)),
                Action::Back => (
                    "Назад / отмена",
                    "Возвращает к предыдущему экрану без применения команды.",
                ),
                Action::Close => (
                    "Продолжить",
                    "Закрывает меню и возвращает управление игрой.",
                ),
                Action::Copy => (
                    "Копировать",
                    "Копирует полный текст отчёта в буфер Android.",
                ),
                _ => unreachable!(),
            };
            let condition = if target.enabled {
                des.into()
            } else {
                format!("Доступно в К3. {des}")
            };
            return (
                title.into(),
                condition,
                String::new(),
                "На игровой кадр не влияет.".into(),
            );
        };
        let item = entry(c).expect("видимый пункт имеет справку");
        let reason = state.ray_unavailable(c);
        let availability = if !target.enabled
            && let Some(reason) = reason
        {
            reason
        } else if !target.enabled {
            if c == Brake {
                "Остановите персонажа. "
            } else {
                "Переключитесь в К3 через «Игра → Вид». "
            }
        } else {
            ""
        };
        let mut desc = if reason.is_some() && !target.enabled {
            format!("{availability}. {}", item.description)
        } else {
            format!("{availability}{}", item.description)
        };
        if matches!(action, Select(_, _)) {
            desc.push_str(" Короткое нажатие выбирает этот вариант.");
        } else if let Step(_, step) = action {
            desc.push_str(if step > 0 {
                " Короткое нажатие увеличивает значение."
            } else {
                " Короткое нажатие уменьшает значение."
            });
        }
        let current = if c == RayPreview && self.ray_preview {
            "Вкл.".into()
        } else if c == RayPreview {
            "Выкл.".into()
        } else {
            state.value(c)
        };
        let mut values = if current.is_empty() {
            String::new()
        } else {
            let defaults = State {
                settings: Settings::default(),
                sun: Sun::default(),
                mode: Mode::K3,
                profile: Profile::B,
                ..state
            };
            let original = if c == RayPreview {
                "Выкл.".into()
            } else {
                defaults.value(c)
            };
            format!("Сейчас: {current}. Исходное: {original}.")
        };
        if let Select(_, index) = action {
            let options = state.options(c);
            if let Some(value) = options.get(index) {
                values.push_str(&format!(" Вариант: {value}."));
            }
            if c == Shadows && index >= 3 {
                desc.push_str(" Лучевой режим может увеличить нагрузку и нагрев.");
            }
        }
        if TESTS.contains(&c) {
            values = format!("Длительность: {}.", c.duration());
        }
        let cost = if self.warning == Some(c) {
            match c {
                Contact => RT_AO_COST,
                Local => RT_REF_COST,
                Bounce => RT_GI_COST,
                _ => item.cost,
            }
        } else {
            item.cost
        };
        let cost = if c == PtResolution {
            let index = match action {
                Select(_, i) => i,
                _ => state.selected(c),
            };
            let (first, eight) = [
                ("0,16", "0,37"),
                ("0,22", "0,55"),
                ("0,32", "0,90"),
                ("0,42", "1,33"),
                ("0,61", "2,44"),
                ("0,80", "4,17"),
                ("1,46", "11,82"),
                ("4,20", "21,66"),
                ("3,07", "26,21"),
                ("9,25", "47,03"),
            ][index];
            format!(
                "POCO F3 2400×1080, два отражения, без фильтра. Первый кадр {first} с, 8 spp {eight} с."
            )
        } else {
            cost.into()
        };
        (c.name().into(), desc, values, cost)
    }

    pub(super) fn render_help(&mut self, font: &mut Font, l: Layout, state: State) {
        let (title, desc, values, mut cost) = self.help_info(self.help.unwrap(), state);
        if [RT_AO_COST, RT_REF_COST, RT_GI_COST].contains(&cost.as_str()) {
            cost.push_str(" Память общего прохода RT: +5,24 МБ. Первый запуск около 93 мс.");
        }
        let dp = l.dp;
        let gap = 8. * dp;
        let pad = 16. * dp;
        let sp = 15. * dp * [1., 1.15, 1.30][state.settings.scale];
        let size = l.safe_max - l.safe_min;
        let width = (size.x - 4. * pad).min(760. * dp).max(size.x * 0.72);
        let a = vec2(
            (l.safe_min.x + l.safe_max.x - width) * 0.5,
            l.safe_min.y + pad,
        );
        let b = vec2(a.x + width, l.safe_max.y - pad);
        self.dialog = (a, b);
        font.rect(l, Vec2::ZERO, l.screen, BG, 0., 0.80);
        font.rect(l, a, b, PANEL, 12. * dp, 1.);
        let close = vec2(b.x - pad - 48. * dp, a.y + gap);
        self.button(
            font,
            l,
            close,
            close + Vec2::splat(48. * dp),
            "×",
            Action::Dismiss,
            false,
            sp,
        );
        let title_size =
            (sp * 1.15).min((close.x - a.x - pad - gap) / (title.chars().count() as f32 * 0.6));
        font.text(
            l,
            a + vec2(pad, gap + 24. * dp),
            title_size,
            &title,
            TEAL,
            true,
            1.,
        );
        let top = a.y + 48. * dp + 2. * gap;
        let bottom = b.y - pad;
        self.region = (vec2(a.x + pad, top), vec2(b.x - pad, bottom));
        let columns = ((width - 2. * pad - gap) / (sp * 0.6)).floor().max(1.) as usize;
        self.row = sp * 1.42;
        let mut lines = wrap(&desc, columns)
            .into_iter()
            .map(|line| (line, INK))
            .collect::<Vec<_>>();
        if !values.is_empty() {
            lines.extend(wrap(&values, columns).into_iter().map(|line| (line, MUTED)));
        }
        lines.extend(
            wrap("Влияние на производительность", columns)
                .into_iter()
                .map(|line| (line, TEAL)),
        );
        lines.extend(wrap(&cost, columns).into_iter().map(|line| (line, INK)));
        let total = lines.len() as f32 * self.row;
        let area = (bottom - top).max(0.);
        self.max = ((total - area) / self.row).max(0.);
        self.scroll(self.offset());
        let offset = self.offset();
        font.clip_y = Some((top, bottom));
        for (i, (line, color)) in lines.iter().enumerate() {
            let y = top + (i as f32 + 0.5 - offset) * self.row;
            font.text(l, vec2(a.x + pad, y), sp, line, *color, *color == TEAL, 1.);
        }
        if self.max > 0. {
            let bar = area * area / total;
            let y = top + (area - bar) * offset / self.max;
            font.rect(
                l,
                vec2(b.x - pad, y),
                vec2(b.x - pad + 3. * dp, y + bar),
                TEAL,
                dp,
                1.,
            );
        }
        font.clip_y = None;
    }
}
