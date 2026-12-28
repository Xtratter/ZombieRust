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
    _unused6: [usize; 130],
    string: unsafe extern "system" fn(Env, *const c_char) -> Object,
    _unused7: [usize; 60],
    exception: unsafe extern "system" fn(Env) -> u8,
}

pub fn show(app: &AndroidApp, text: &str) {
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
                let _ = api.dialog(env, owner.activity_as_ptr(), &message);
                (api.pop)(env, ptr::null_mut());
            }
            if (api.exception)(env) != 0 {
                (api.clear)(env);
            }
        }
    }));
}

impl Jni {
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
    assert_eq!(offset_of!(Jni, string), 167 * 8);
    assert_eq!(offset_of!(Jni, exception), 228 * 8);
}
