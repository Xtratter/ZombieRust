use android_activity::AndroidApp;
use std::{
    ffi::{CString, c_char, c_void},
    ptr,
};

type Object = *mut c_void;
type Env = *mut *const Jni;

// Порядок полей из JNI (jni.h). Пропуски — неиспользуемые слоты.
// В аргументах A-вариантов методов передаются только jvalue.l.
#[repr(C)]
struct Jni {
    _reserved: [usize; 6],
    find_class: unsafe extern "system" fn(Env, *const c_char) -> Object,
    _unused1: [usize; 10],
    clear: unsafe extern "system" fn(Env),
    _unused2: usize,
    push: unsafe extern "system" fn(Env, i32) -> i32,
    pop: unsafe extern "system" fn(Env, Object) -> Object,
    _unused3: [usize; 9],
    new_object: unsafe extern "system" fn(Env, Object, Object, *const Object) -> Object,
    class: unsafe extern "system" fn(Env, Object) -> Object,
    _unused4: usize,
    method: unsafe extern "system" fn(Env, Object, *const c_char, *const c_char) -> Object,
    _unused5: [usize; 2],
    call: unsafe extern "system" fn(Env, Object, Object, *const Object) -> Object,
    _unused6: [usize; 2],
    call_bool: unsafe extern "system" fn(Env, Object, Object, *const Value) -> u8,
    _unused_bool: [usize; 17],
    call_float: unsafe extern "system" fn(Env, Object, Object, *const Value) -> f32,
    _unused_float: [usize; 5],
    call_void: unsafe extern "system" fn(Env, Object, Object, *const Object),
    _unused7: [usize; 30],
    field: unsafe extern "system" fn(Env, Object, *const c_char, *const c_char) -> Object,
    _unused_field: [usize; 5],
    get_int: unsafe extern "system" fn(Env, Object, Object) -> i32,
    _unused_int: [usize; 12],
    static_method: unsafe extern "system" fn(Env, Object, *const c_char, *const c_char) -> Object,
    _unused8: [usize; 2],
    call_static: unsafe extern "system" fn(Env, Object, Object, *const Object) -> Object,
    _unused9: [usize; 14],
    static_int: unsafe extern "system" fn(Env, Object, Object, *const Value) -> i32,
    _unused_static: [usize; 35],
    string: unsafe extern "system" fn(Env, *const c_char) -> Object,
    _unused10: [usize; 3],
    count: unsafe extern "system" fn(Env, Object) -> i32,
    _unused_count: [usize; 1],
    item: unsafe extern "system" fn(Env, Object, i32) -> Object,
    _unused_item: [usize; 54],
    exception: unsafe extern "system" fn(Env) -> u8,
}

pub fn show(app: &AndroidApp, text: &str) {
    run(app, text, Jni::dialog);
}

pub fn copy(app: &AndroidApp, text: &str) -> Option<std::sync::mpsc::Receiver<bool>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let message = CString::new(text).ok()?;
    ui(app, move |api, env, activity| {
        let _ = tx.send(api.copy_report(env, activity, &message).is_some());
    });
    Some(rx)
}

fn run(app: &AndroidApp, text: &str, action: fn(&Jni, Env, Object, &CString) -> Option<()>) {
    let Ok(message) = CString::new(text) else {
        return;
    };
    ui(app, move |api, env, activity| {
        let _ = action(api, env, activity, &message);
    });
}

fn ui(app: &AndroidApp, callback: impl FnOnce(&Jni, Env, Object) + Send + 'static) {
    let owner = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        // JavaVM и глобальная ссылка Activity принадлежат owner. GetEnv
        // вызывается на уже подключённом UI-потоке, локальные ссылки ограничены кадром.
        unsafe {
            let vm = owner.vm_as_ptr().cast::<*const usize>();
            let get_env: unsafe extern "system" fn(Object, *mut Env, i32) -> i32 =
                std::mem::transmute(*(*vm).add(6));
            let mut env = ptr::null_mut();
            if get_env(vm.cast(), &mut env, 0x00010006) != 0 || env.is_null() {
                return;
            }
            let api = &**env;
            if (api.push)(env, 64) == 0 {
                callback(api, env, owner.activity_as_ptr());
                (api.pop)(env, ptr::null_mut());
            }
            if (api.exception)(env) != 0 {
                (api.clear)(env);
            }
        }
    }));
}

impl Jni {
    fn copy_report(&self, env: Env, activity: Object, text: &CString) -> Option<()> {
        unsafe {
            let context = (self.find_class)(env, c"android/content/Context".as_ptr());
            if context.is_null() {
                return None;
            }
            let get = (self.method)(
                env,
                context,
                c"getSystemService".as_ptr(),
                c"(Ljava/lang/String;)Ljava/lang/Object;".as_ptr(),
            );
            if get.is_null() {
                return None;
            }
            let service = (self.string)(env, c"clipboard".as_ptr());
            if service.is_null() {
                return None;
            }
            let manager = (self.call)(env, activity, get, &service);
            if manager.is_null() {
                return None;
            }
            let clip_class = (self.find_class)(env, c"android/content/ClipData".as_ptr());
            if clip_class.is_null() {
                return None;
            }
            let create = (self.static_method)(
                env,
                clip_class,
                c"newPlainText".as_ptr(),
                c"(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;"
                    .as_ptr(),
            );
            if create.is_null() {
                return None;
            }
            let label = (self.string)(env, c"ZombieRust K3.012".as_ptr());
            if label.is_null() {
                return None;
            }
            let message = (self.string)(env, text.as_ptr());
            if message.is_null() {
                return None;
            }
            let clip = (self.call_static)(env, clip_class, create, [label, message].as_ptr());
            if clip.is_null() {
                return None;
            }
            let class = (self.find_class)(env, c"android/content/ClipboardManager".as_ptr());
            if class.is_null() {
                return None;
            }
            let set = (self.method)(
                env,
                class,
                c"setPrimaryClip".as_ptr(),
                c"(Landroid/content/ClipData;)V".as_ptr(),
            );
            if set.is_null() {
                return None;
            }
            (self.call_void)(env, manager, set, &clip);
            ((self.exception)(env) == 0).then_some(())
        }
    }

    fn dialog(&self, env: Env, activity: Object, text: &CString) -> Option<()> {
        // JNI возвращает null при исключении. Прерываем цепочку до следующего
        // вызова и очищаем исключение в вызывающем коде.
        unsafe {
            let class = (self.find_class)(env, c"android/app/AlertDialog$Builder".as_ptr());
            if class.is_null() {
                return None;
            }
            let method = |name: &std::ffi::CStr, signature: &std::ffi::CStr| {
                let id = (self.method)(env, class, name.as_ptr(), signature.as_ptr());
                (!id.is_null()).then_some(id)
            };
            let init = method(c"<init>", c"(Landroid/content/Context;)V")?;
            let builder = (self.new_object)(env, class, init, &activity);
            if builder.is_null() {
                return None;
            }
            let message = (self.string)(env, text.as_ptr());
            if message.is_null() {
                return None;
            }
            let set = method(
                c"setMessage",
                c"(Ljava/lang/CharSequence;)Landroid/app/AlertDialog$Builder;",
            )?;
            if (self.call)(env, builder, set, &message).is_null() {
                return None;
            }
            let button = (self.string)(env, c"Закрыть".as_ptr());
            if button.is_null() {
                return None;
            }
            let positive = method(c"setPositiveButton",c"(Ljava/lang/CharSequence;Landroid/content/DialogInterface$OnClickListener;)Landroid/app/AlertDialog$Builder;")?;
            if (self.call)(env, builder, positive, [button, ptr::null_mut()].as_ptr()).is_null() {
                return None;
            }
            let show = method(c"show", c"()Landroid/app/AlertDialog;")?;
            let dlg = (self.call)(env, builder, show, ptr::null());
            if dlg.is_null() || (self.exception)(env) != 0 {
                return None;
            }
            let method_on = |obj: Object, name: &std::ffi::CStr, sig: &std::ffi::CStr| {
                let ty = (self.class)(env, obj);
                if ty.is_null() {
                    return None;
                }
                let id = (self.method)(env, ty, name.as_ptr(), sig.as_ptr());
                (!id.is_null()).then_some(id)
            };
            let get = method_on(
                activity,
                c"getAssets",
                c"()Landroid/content/res/AssetManager;",
            )?;
            let assets = (self.call)(env, activity, get, ptr::null());
            if assets.is_null() {
                return None;
            }
            let typeface = (self.find_class)(env, c"android/graphics/Typeface".as_ptr());
            if typeface.is_null() {
                return None;
            }
            let load=(self.static_method)(env,typeface,c"createFromAsset".as_ptr(),c"(Landroid/content/res/AssetManager;Ljava/lang/String;)Landroid/graphics/Typeface;".as_ptr());
            if load.is_null() {
                return None;
            }
            let path = (self.string)(env, c"fonts/JetBrainsMono-Regular.ttf".as_ptr());
            let font = (self.call_static)(env, typeface, load, [assets, path].as_ptr());
            if font.is_null() {
                return None;
            }
            let find = method_on(dlg, c"findViewById", c"(I)Landroid/view/View;")?;
            for id in [0x0102000b, 0x01020019] {
                let target =
                    (self.call)(env, dlg, find, (&Value { int: id } as *const Value).cast());
                if target.is_null() {
                    continue;
                }
                let set = method_on(target, c"setTypeface", c"(Landroid/graphics/Typeface;)V")?;
                (self.call_void)(env, target, set, &font);
                let set = method_on(target, c"setTextColor", c"(I)V")?;
                (self.call_void)(
                    env,
                    target,
                    set,
                    (&Value {
                        int: 0xfff2f6fau32 as i32,
                    } as *const Value)
                        .cast(),
                );
                let set = method_on(target, c"setBackgroundColor", c"(I)V")?;
                (self.call_void)(
                    env,
                    target,
                    set,
                    (&Value {
                        int: 0xff101820u32 as i32,
                    } as *const Value)
                        .cast(),
                );
            }
            Some(())
        }
    }
}

#[cfg(test)]
#[test]
fn jni_slots() {
    use std::mem::offset_of;
    assert_eq!(offset_of!(Jni, find_class), 6 * 8);
    assert_eq!(offset_of!(Jni, clear), 17 * 8);
    assert_eq!(offset_of!(Jni, push), 19 * 8);
    assert_eq!(offset_of!(Jni, pop), 20 * 8);
    assert_eq!(offset_of!(Jni, new_object), 30 * 8);
    assert_eq!(offset_of!(Jni, method), 33 * 8);
    assert_eq!(offset_of!(Jni, call), 36 * 8);
    assert_eq!(offset_of!(Jni, call_void), 63 * 8);
    assert_eq!(offset_of!(Jni, static_method), 113 * 8);
    assert_eq!(offset_of!(Jni, call_static), 116 * 8);
    assert_eq!(offset_of!(Jni, string), 167 * 8);
    assert_eq!(offset_of!(Jni, exception), 228 * 8);
    assert_eq!(offset_of!(Jni, class), 31 * 8);
    assert_eq!(offset_of!(Jni, call_bool), 39 * 8);
    assert_eq!(offset_of!(Jni, call_float), 57 * 8);
    assert_eq!(offset_of!(Jni, field), 94 * 8);
    assert_eq!(offset_of!(Jni, get_int), 100 * 8);
    assert_eq!(offset_of!(Jni, static_int), 131 * 8);
    assert_eq!(offset_of!(Jni, count), 171 * 8);
    assert_eq!(offset_of!(Jni, item), 173 * 8);
}

#[repr(C)]
union Value {
    int: i32,
    object: Object,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct WindowInfo {
    pub keep: Option<bool>,
    pub status: Option<bool>,
    pub navigation: Option<bool>,
    pub safe: Option<[i32; 4]>,
    pub refresh: Option<f32>,
    pub modes: [f32; 12],
    pub mode_count: usize,
    pub timeout: Option<i32>,
    pub ready: bool,
}

impl WindowInfo {
    pub fn summary(&self) -> String {
        let boolean = |v: Option<bool>| match v {
            None => "N/A",
            Some(true) => "true",
            Some(false) => "false",
        };
        let safe = self
            .safe
            .map_or_else(|| "N/A".to_owned(), |v| format!("{v:?}"));
        let rate = self
            .refresh
            .map_or_else(|| "N/A".to_owned(), |v| format!("{v:.3} Hz"));
        let timeout = self
            .timeout
            .map_or_else(|| "N/A".to_owned(), |v| format!("{v} ms"));
        format!(
            "KEEP_SCREEN_ON {} / statusBars {} navigationBars {} / safe LTRB {safe} / Android {rate} / modes {:?} / timeout {timeout}",
            boolean(self.keep),
            boolean(self.status),
            boolean(self.navigation),
            &self.modes[..self.mode_count]
        )
    }
}

pub fn window(app: &AndroidApp, apply: bool, sender: std::sync::mpsc::Sender<WindowInfo>) {
    ui(app, move |api, env, activity| {
        let mut info = WindowInfo::default();
        let _ = api.window_info(env, activity, apply, &mut info);
        let _ = sender.send(info);
    });
}

impl Jni {
    fn window_info(
        &self,
        env: Env,
        activity: Object,
        apply: bool,
        info: &mut WindowInfo,
    ) -> Option<()> {
        use std::ffi::CStr;
        // Все ссылки локальны и используются только в рамках UI-callback.
        unsafe {
            let valid = |obj: Object| (!obj.is_null() && (self.exception)(env) == 0).then_some(obj);
            let method = |obj: Object, name: &CStr, signature: &CStr| {
                let class = valid((self.class)(env, obj))?;
                valid((self.method)(env, class, name.as_ptr(), signature.as_ptr()))
            };
            let call = |obj: Object, name: &CStr, signature: &CStr| {
                let id = method(obj, name, signature)?;
                valid((self.call)(env, obj, id, ptr::null()))
            };
            let field = |obj: Object, name: &CStr| {
                let class = valid((self.class)(env, obj))?;
                let id = valid((self.field)(env, class, name.as_ptr(), c"I".as_ptr()))?;
                let value = (self.get_int)(env, obj, id);
                ((self.exception)(env) == 0).then_some(value)
            };
            let set = |obj: Object, name: &CStr, signature: &CStr, value: i32| {
                let id = method(obj, name, signature)?;
                let arg = Value { int: value };
                (self.call_void)(env, obj, id, (&arg as *const Value).cast());
                ((self.exception)(env) == 0).then_some(())
            };
            let window = call(activity, c"getWindow", c"()Landroid/view/Window;")?;
            if apply {
                set(window, c"addFlags", c"(I)V", 0x80)?;
                set(window, c"setDecorFitsSystemWindows", c"(Z)V", 0)?;
            }
            let attrs = call(
                window,
                c"getAttributes",
                c"()Landroid/view/WindowManager$LayoutParams;",
            )?;
            info.keep = field(attrs, c"flags").map(|flags| flags & 0x80 != 0);
            let decor = call(window, c"getDecorView", c"()Landroid/view/View;")?;
            if apply {
                let name = valid((self.string)(env, c"Меню".as_ptr()))?;
                let set_name = method(
                    decor,
                    c"setContentDescription",
                    c"(Ljava/lang/CharSequence;)V",
                )?;
                (self.call_void)(env, decor, set_name, &name);
                if (self.exception)(env) != 0 {
                    (self.clear)(env);
                }
            }
            let controller = call(
                window,
                c"getInsetsController",
                c"()Landroid/view/WindowInsetsController;",
            )?;
            let types = valid((self.find_class)(
                env,
                c"android/view/WindowInsets$Type".as_ptr(),
            ))?;
            let mask = |name: &CStr| {
                let id = valid((self.static_method)(
                    env,
                    types,
                    name.as_ptr(),
                    c"()I".as_ptr(),
                ))?;
                let value = (self.static_int)(env, types, id, ptr::null());
                ((self.exception)(env) == 0).then_some(value)
            };
            if apply {
                set(controller, c"setSystemBarsBehavior", c"(I)V", 2)?;
                set(controller, c"hide", c"(I)V", mask(c"systemBars")?)?;
            }
            let insets = call(
                decor,
                c"getRootWindowInsets",
                c"()Landroid/view/WindowInsets;",
            )?;
            let visible = method(insets, c"isVisible", c"(I)Z")?;
            let read = |name: &CStr| {
                let value = (self.call_bool)(env, insets, visible, &Value { int: mask(name)? });
                ((self.exception)(env) == 0).then_some(value != 0)
            };
            info.status = read(c"statusBars");
            info.navigation = read(c"navigationBars");
            let safe = mask(c"displayCutout")?
                | mask(c"systemGestures")?
                | mask(c"mandatorySystemGestures")?
                | mask(c"systemBars")?;
            let get = method(
                insets,
                c"getInsetsIgnoringVisibility",
                c"(I)Landroid/graphics/Insets;",
            )?;
            let arg = Value { int: safe };
            let bounds = valid((self.call)(env, insets, get, (&arg as *const Value).cast()))?;
            info.safe = Some([
                field(bounds, c"left")?,
                field(bounds, c"top")?,
                field(bounds, c"right")?,
                field(bounds, c"bottom")?,
            ]);
            info.ready = true;
            let display = call(decor, c"getDisplay", c"()Landroid/view/Display;")?;
            let mode = call(display, c"getMode", c"()Landroid/view/Display$Mode;")?;
            let rate = method(mode, c"getRefreshRate", c"()F")?;
            let frequency = (self.call_float)(env, mode, rate, ptr::null());
            if frequency.is_finite() && frequency > 0. {
                info.refresh = Some(frequency);
            }
            let modes = call(
                display,
                c"getSupportedModes",
                c"()[Landroid/view/Display$Mode;",
            )?;
            for index in 0..(self.count)(env, modes).min(12) {
                let item = valid((self.item)(env, modes, index))?;
                info.modes[index as usize] = (self.call_float)(env, item, rate, ptr::null());
                info.mode_count += 1;
            }
            let resolver = call(
                activity,
                c"getContentResolver",
                c"()Landroid/content/ContentResolver;",
            )?;
            let settings = valid((self.find_class)(
                env,
                c"android/provider/Settings$System".as_ptr(),
            ))?;
            let get = valid((self.static_method)(
                env,
                settings,
                c"getInt".as_ptr(),
                c"(Landroid/content/ContentResolver;Ljava/lang/String;I)I".as_ptr(),
            ))?;
            let key = valid((self.string)(env, c"screen_off_timeout".as_ptr()))?;
            let value = (self.static_int)(
                env,
                settings,
                get,
                [
                    Value { object: resolver },
                    Value { object: key },
                    Value { int: -1 },
                ]
                .as_ptr(),
            );
            if value > 0 && (self.exception)(env) == 0 {
                info.timeout = Some(value);
            }
            Some(())
        }
    }
}
