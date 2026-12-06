//! Checks of the built-in files for `bitfrost diag`. Everything the viewer
//! needs – fonts, shaders, translations, the example config – is compiled
//! into the executable; nothing is read from the working directory.

use crate::i18n::Lang;

/// One check: what, and the result (Ok: a short summary, Err: the error).
pub type Check = (String, Result<String, String>);

/// Fonts, translations, example config; with a device also the shaders
/// (compiled and validated on it).
pub fn asset_checks(device: Option<&wgpu::Device>) -> Vec<Check> {
    let mut out = Vec::new();
    for (name, bytes) in [
        ("font M PLUS 1 Code", crate::font::FONT_BYTES),
        ("font Noto Sans SC", crate::font::SC_FONT_BYTES),
    ] {
        let r = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
            .map(|f| format!("{} glyphs, {} kB", f.glyph_count(), bytes.len() / 1024))
            .map_err(|e| e.to_string());
        out.push((name.to_string(), r));
    }
    for lang in Lang::ALL {
        let src = lang.source();
        let r = match fluent_bundle::FluentResource::try_new(src.to_string()) {
            Ok(res) => Ok(format!("{} messages", res.entries().count())),
            Err((_, errs)) => Err(format!("{} syntax errors", errs.len())),
        };
        out.push((format!("translation {}", lang.code()), r));
    }
    let example = crate::panel::EXAMPLE_CONFIG;
    out.push((
        "example config".into(),
        example
            .parse::<toml::Table>()
            .map(|t| format!("{} sections", t.len()))
            .map_err(|e| e.to_string()),
    ));
    match device {
        Some(d) => {
            for (name, src) in crate::renderer::shader_sources() {
                let scope = d.push_error_scope(wgpu::ErrorFilter::Validation);
                let _m = crate::gpu::shader(d, name, &src);
                let r = match pollster::block_on(scope.pop()) {
                    None => Ok(format!("compiled ({} lines)", src.lines().count())),
                    Some(e) => Err(e.to_string()),
                };
                out.push((format!("shader {name}"), r));
            }
        }
        None => out.push((
            "shaders".into(),
            Err("not compiled: no GPU device could be opened".into()),
        )),
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn built_in_files_pass_without_a_device() {
        let checks = super::asset_checks(None);
        for (name, r) in &checks {
            if name != "shaders" {
                assert!(r.is_ok(), "{name}: {r:?}");
            }
        }
        assert!(checks.len() >= 9);
    }
}
