//! İki dil: İngilizce (varsayılan) ve Türkçe.
//!
//! Rust tarafındaki metinler `t(en, tr)` ile seçilir; Slint arayüzü `@tr()` ve gömülü
//! `translations/tr` çevirisiyle aynı dili izler.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Tr,
}

static TURKISH: AtomicBool = AtomicBool::new(false);

pub fn set(language: Language) {
    TURKISH.store(language == Language::Tr, Ordering::Relaxed);
}

pub fn turkish() -> bool {
    TURKISH.load(Ordering::Relaxed)
}

pub fn t(en: &'static str, tr: &'static str) -> &'static str {
    if turkish() { tr } else { en }
}
