//! The same two functions for Kotlin: `app.wisp.phone.Engine` calls `begin` and `ask`, and hears back
//! through its `told` and `answered`.

use std::sync::{Arc, OnceLock};

use jni::objects::{Global, JClass, JObject, JString, JValue};
use jni::{Env, EnvUnowned, JavaVM, jni_sig, jni_str};
use serde_json::Value;

struct Kotlin {
    vm: JavaVM,
    engine: Global<JClass<'static>>,
}

static KOTLIN: OnceLock<Kotlin> = OnceLock::new();

/// Calls one of Kotlin's functions from whichever thread this is.
fn tell(run: impl FnOnce(&mut Env, &JClass) -> jni::errors::Result<()>) {
    let Some(kotlin) = KOTLIN.get() else { return };
    let _ = kotlin.vm.attach_current_thread(|env| {
        let told = run(env, &kotlin.engine);
        env.exception_clear();
        told
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_wisp_phone_Engine_begin<'a>(mut env: EnvUnowned<'a>, class: JClass<'a>, context: JObject<'a>, config: JString<'a>) -> bool {
    env.with_env(|env| -> jni::errors::Result<bool> {
        if KOTLIN.get().is_none() {
            let vm = env.get_java_vm()?;
            // Kept for as long as the app runs: some libraries ask Android things through it.
            let context = env.new_global_ref(&context)?;
            // SAFETY: both stay valid, and this runs once.
            unsafe { ndk_context::initialize_android_context(vm.get_raw().cast(), context.as_raw().cast()) };
            std::mem::forget(context);
            let _ = KOTLIN.set(Kotlin { vm, engine: env.new_global_ref(&class)? });
        }
        let config = config.try_to_string(env)?;
        Ok(crate::begin(
            &config,
            Arc::new(|event: Value| {
                tell(|env, engine| {
                    let text = env.new_string(event.to_string())?;
                    env.call_static_method(engine, jni_str!("told"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&text)])?;
                    Ok(())
                });
            }),
        ))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_wisp_phone_Engine_ask<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, id: i64, method: JString<'a>, params: JString<'a>) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let (method, params) = (method.try_to_string(env)?, params.try_to_string(env)?);
        crate::request(method, params, move |ok, answer| {
            tell(|env, engine| {
                let text = env.new_string(answer)?;
                env.call_static_method(engine, jni_str!("answered"), jni_sig!("(JZLjava/lang/String;)V"), &[JValue::Long(id), JValue::Bool(ok), JValue::Object(&text)])?;
                Ok(())
            });
        });
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
}
