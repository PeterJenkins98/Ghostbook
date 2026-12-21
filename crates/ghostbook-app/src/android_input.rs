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

/// Present Android's share sheet for user-selected post text and optional link.
pub fn share_text(text: &str) -> bool {
    with_activity(|env, activity| {
        let action = env.new_string("android.intent.action.SEND")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )?;
        let mime = env.new_string("text/plain")?;
        env.call_method(
            &intent,
            "setType",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&mime)],
        )?;
        let key = env.new_string("android.intent.extra.TEXT")?;
        let value = env.new_string(text)?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&key), JValue::Object(&value)],
        )?;
        let label = env.new_string("Share post")?;
        let chooser = env
            .call_static_method(
                "android/content/Intent",
                "createChooser",
                "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                &[JValue::Object(&intent), JValue::Object(&label)],
            )?
            .l()?;
        env.call_method(
            activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&chooser)],
        )?;
        Ok(())
    })
    .is_some()
}

/// Save to the shared Pictures collection without broad storage permission on Android 10+.
pub fn save_image(bytes: &[u8], filename: &str) -> bool {
    save_media(bytes, filename, false)
}
pub fn save_video(bytes: &[u8], filename: &str) -> bool {
    save_media(bytes, filename, true)
}
fn save_media(bytes: &[u8], filename: &str, video: bool) -> bool {
    with_activity(|env, activity| {
        let version = env
            .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()?;
        if version < 29 {
            return Err(jni::errors::Error::NullPtr(
                "Saving to Pictures requires Android 10 or newer",
            ));
        }
        let resolver = env
            .call_method(
                activity,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        let values = env.new_object("android/content/ContentValues", "()V", &[])?;
        for (key, val) in [
            ("_display_name", filename),
            ("mime_type", if video { "video/mp4" } else { "image/png" }),
            (
                "relative_path",
                if video {
                    "Movies/Ghostbook"
                } else {
                    "Pictures/Ghostbook"
                },
            ),
        ] {
            let key = env.new_string(key)?;
            let val = env.new_string(val)?;
            env.call_method(
                &values,
                "put",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&key), JValue::Object(&val)],
            )?;
        }
        let collection = env
            .get_static_field(
                if video {
                    "android/provider/MediaStore$Video$Media"
                } else {
                    "android/provider/MediaStore$Images$Media"
                },
                "EXTERNAL_CONTENT_URI",
                "Landroid/net/Uri;",
            )?
            .l()?;
        let uri = env
            .call_method(
                &resolver,
                "insert",
                "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;",
                &[JValue::Object(&collection), JValue::Object(&values)],
            )?
            .l()?;
        if uri.is_null() {
            return Err(jni::errors::Error::NullPtr("MediaStore insert"));
        }
        let written = (|| -> jni::errors::Result<()> {
            let stream = env
                .call_method(
                    &resolver,
                    "openOutputStream",
                    "(Landroid/net/Uri;)Ljava/io/OutputStream;",
                    &[JValue::Object(&uri)],
                )?
                .l()?;
            if stream.is_null() {
                return Err(jni::errors::Error::NullPtr("MediaStore output"));
            }
            let data = env.byte_array_from_slice(bytes)?;
            env.call_method(&stream, "write", "([B)V", &[JValue::Object(&data)])?;
            env.call_method(&stream, "close", "()V", &[])?;
            Ok(())
        })();
        if let Err(err) = written {
            let _ = env.exception_clear();
            let _ = env.call_method(
                &resolver,
                "delete",
                "(Landroid/net/Uri;Ljava/lang/String;[Ljava/lang/String;)I",
                &[
                    JValue::Object(&uri),
                    JValue::Object(&JObject::null()),
                    JValue::Object(&JObject::null()),
                ],
            );
            return Err(err);
        }
        Ok(())
    })
    .is_some()
}

/// Open the platform-hosted player dialog. Java marshals the work to the
/// Android UI thread; failures are reported to the Rust UI rather than panicking.
pub fn play_video(url: &str, direct: bool) -> bool {
    with_activity(|env, activity| {
        let loader = env
            .call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
            .l()?;
        let name = env.new_string("org.ghostbook.VideoPlayer")?;
        let class = env
            .call_method(
                loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        let class = jni::objects::JClass::from(class);
        let video = env.new_string(url)?;
        env.call_static_method(
            class,
            "open",
            "(Landroid/app/Activity;Ljava/lang/String;Z)V",
            &[
                JValue::Object(activity),
                JValue::Object(&video),
                JValue::Bool(if direct { 1 } else { 0 }),
            ],
        )?;
        Ok(())
    })
    .is_some()
}

fn with_player_class(
    f: impl FnOnce(
        &mut jni::JNIEnv<'_>,
        &JObject<'_>,
        jni::objects::JClass<'_>,
    ) -> jni::errors::Result<()>,
) -> bool {
    with_activity(|env, activity| {
        let loader = env
            .call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
            .l()?;
        let name = env.new_string("org.ghostbook.VideoPlayer")?;
        let class = env
            .call_method(
                loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        f(env, activity, jni::objects::JClass::from(class))
    })
    .is_some()
}
pub fn open_inline_video(url: &str, direct: bool, bounds: [i32; 4]) -> bool {
    with_player_class(|env, activity, class| {
        let url = env.new_string(url)?;
        env.call_static_method(
            class,
            "openInline",
            "(Landroid/app/Activity;Ljava/lang/String;ZIIII)V",
            &[
                JValue::Object(activity),
                JValue::Object(&url),
                JValue::Bool(direct as u8),
                JValue::Int(bounds[0]),
                JValue::Int(bounds[1]),
                JValue::Int(bounds[2]),
                JValue::Int(bounds[3]),
            ],
        )?;
        Ok(())
    })
}
pub fn move_inline_video(bounds: [i32; 4], visible: bool) {
    let _ = with_player_class(|env, activity, class| {
        env.call_static_method(
            class,
            "moveInline",
            "(Landroid/app/Activity;IIIIZ)V",
            &[
                JValue::Object(activity),
                JValue::Int(bounds[0]),
                JValue::Int(bounds[1]),
                JValue::Int(bounds[2]),
                JValue::Int(bounds[3]),
                JValue::Bool(visible as u8),
            ],
        )?;
        Ok(())
    });
}
pub fn close_inline_video() {
    let _ = with_player_class(|env, activity, class| {
        env.call_static_method(
            class,
            "closeInline",
            "(Landroid/app/Activity;)V",
            &[JValue::Object(activity)],
        )?;
        Ok(())
    });
}
