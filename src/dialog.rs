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
    _unused4: [usize; 2],
    method: unsafe extern "system" fn(Env, Object, *const c_char, *const c_char) -> Object,
    _unused5: [usize; 2],
    call: unsafe extern "system" fn(Env, Object, Object, *const Object) -> Object,
    _unused6: [usize; 26],
    call_void: unsafe extern "system" fn(Env, Object, Object, *const Object),
    _unused7: [usize; 49],
    static_method: unsafe extern "system" fn(Env, Object, *const c_char, *const c_char) -> Object,
    _unused8: [usize; 2],
    call_static: unsafe extern "system" fn(Env, Object, Object, *const Object) -> Object,
    _unused9: [usize; 50],
    string: unsafe extern "system" fn(Env, *const c_char) -> Object,
    _unused10: [usize; 60],
    exception: unsafe extern "system" fn(Env) -> u8,
}

pub fn show(app: &AndroidApp, text: &str) {
    run(app, text, Jni::dialog);
}

pub fn copy(app: &AndroidApp, text: &str) {
    run(app, text, Jni::copy_report);
}

fn run(app: &AndroidApp, text: &str, action: fn(&Jni, Env, Object, &CString) -> Option<()>) {
    let owner = app.clone();
    let Ok(message) = CString::new(text) else {
        return;
    };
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
            if (api.push)(env, 12) == 0 {
                let _ = action(api, env, owner.activity_as_ptr(), &message);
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
            let label = (self.string)(env, c"ZombieRust K3.010 RC2".as_ptr());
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
            let button = (self.string)(env, c"OK".as_ptr());
            if button.is_null() {
                return None;
            }
            let positive = method(c"setPositiveButton",c"(Ljava/lang/CharSequence;Landroid/content/DialogInterface$OnClickListener;)Landroid/app/AlertDialog$Builder;")?;
            if (self.call)(env, builder, positive, [button, ptr::null_mut()].as_ptr()).is_null() {
                return None;
            }
            let show = method(c"show", c"()Landroid/app/AlertDialog;")?;
            (!(self.call)(env, builder, show, ptr::null()).is_null()).then_some(())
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
}
