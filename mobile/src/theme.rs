//! The Android workbench and the GPUI preview load the very same palette
//! expander. Keep this bridge buildable on the host for JVM integration tests.
use jeg_theme::{provider::builtin, Appearance};
use jni::{
    errors::{Error, ThrowRuntimeExAndDefault},
    objects::{JByteArray, JClass, JString},
    EnvUnowned,
};
use serde_json::json;

#[no_mangle]
pub extern "system" fn Java_dev_jeg_mobile_ThemeFiles_resolve<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    stem: JString<'local>,
    data: JByteArray<'local>,
) -> JString<'local> {
    env.with_env(|env| -> Result<_, Error> {
        let name = stem.try_to_string(env)?;
        let result = if name.is_empty() {
            json!({"themes": [builtin(Appearance::Dark), builtin(Appearance::Light)]})
        } else {
            let bytes = env.convert_byte_array(&data)?;
            let resolved = jeg_theme::parse(&name, &bytes).and_then(|themes| {
                themes
                    .iter()
                    .map(jeg_theme::Theme::resolve)
                    .collect::<Result<Vec<_>, _>>()
            });
            match resolved {
                Ok(themes) => json!({"themes":themes}),
                Err(error) => json!({"error": format!("{error:#}")}),
            }
        };
        env.new_string(result.to_string())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
