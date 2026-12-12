fn main() {
    slint_build::compile_with_config(
        "ui/app.slint",
        slint_build::CompilerConfiguration::new()
            .with_style("fluent-dark".into())
            // Arayüz İngilizce yazılır; Türkçe çeviri exe'ye gömülür (ek dosya yok).
            .with_bundled_translations("translations")
            .with_default_translation_context(slint_build::DefaultTranslationContext::None),
    )
    .expect("Slint arayüzü derlenemedi");

    println!("cargo:rerun-if-changed=res");
    // CI yapı numarasını gömer; otomatik güncelleme bununla karşılaştırır.
    println!("cargo:rerun-if-env-changed=MEMRUST_BUILD");
    embed_resource::compile("res/memrust.rc", embed_resource::NONE)
        .manifest_required()
        .expect("Windows kaynakları derlenemedi");
}
