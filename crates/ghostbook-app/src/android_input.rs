//! NativeActivity keyboard and clipboard bridge for winit 0.29, whose Android
//! `set_ime_allowed` implementation is a no-op. The decor-view IME approach
//! follows android-activity PR #178; actual keyboard behavior varies by IME.
use jni::{
    objects::{JObject, JString, JValue},
    JavaVM,
};
use std::sync::OnceLock;
use winit::platform::android::activity::AndroidApp;
static APP: OnceLock<AndroidApp> = OnceLock::new();
pub fn init(app: AndroidApp) {
    let _ = APP.set(app);
}

fn with_activity<T>(
    f: impl FnOnce(&mut jni::JNIEnv<'_>, &JObject<'_>) -> jni::errors::Result<T>,
) -> Option<T> {
    let app = APP.get()?;
    // AndroidApp owns both JNI pointers for the life of the activity.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let result = f(&mut env, &activity);
    if result.is_err() {
        let _ = env.exception_clear();
    }
    result.ok()
}
pub fn show_keyboard() {
    let _ = with_activity(|env, activity| {
        let name = env.new_string("input_method")?;
        let service = env
            .call_method(
                activity,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        let window = env
            .call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?
            .l()?;
        let view = env
            .call_method(window, "getDecorView", "()Landroid/view/View;", &[])?
            .l()?;
        env.call_method(
            service,
            "showSoftInput",
            "(Landroid/view/View;I)Z",
            &[JValue::Object(&view), JValue::Int(0)],
        )?;
        Ok(())
    });
}
pub fn hide_keyboard() {
    if let Some(app) = APP.get() {
        app.hide_soft_input(false);
    }
}
pub fn clipboard() -> Option<String> {
    with_activity(|env, activity| {
        let name = env.new_string("clipboard")?;
        let service = env
            .call_method(
                activity,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        let clip = env
            .call_method(
                service,
                "getPrimaryClip",
                "()Landroid/content/ClipData;",
                &[],
            )?
            .l()?;
        if clip.is_null() {
            return Ok(String::new());
        }
        let count = env.call_method(&clip, "getItemCount", "()I", &[])?.i()?;
        if count == 0 {
            return Ok(String::new());
        }
        let item = env
            .call_method(
                clip,
                "getItemAt",
                "(I)Landroid/content/ClipData$Item;",
                &[JValue::Int(0)],
            )?
            .l()?;
        let text = env
            .call_method(
                item,
                "coerceToText",
                "(Landroid/content/Context;)Ljava/lang/CharSequence;",
                &[JValue::Object(activity)],
            )?
            .l()?;
        if text.is_null() {
            return Ok(String::new());
        }
        let text = env
            .call_method(text, "toString", "()Ljava/lang/String;", &[])?
            .l()?;
        let value: String = env.get_string(&JString::from(text))?.into();
        Ok(value)
    })
    .filter(|s| !s.is_empty())
}
/// Long press shows an explicit paste action. It appends to the current value;
/// no clipboard access happens unless the user selects Paste.
pub fn paste_menu(response: &egui::Response, value: &mut String) {
    response.context_menu(|ui| {
        if ui.button("Paste").clicked() {
            if let Some(text) = clipboard() {
                value.push_str(&text);
            }
            ui.close_menu();
        }
    });
}
