//! Temizlenebilir bellek bölgeleri ve bit maskesi.
//!
//! Bit değerleri memreduct'ın `ReductMask2` ayarıyla aynıdır; eski ayarlar doğrudan taşınabilir.

use crate::i18n::t;
use crate::sys;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    WorkingSets,
    SystemFileCache,
    ModifiedFileCache,
    ModifiedList,
    StandbyList,
    StandbyLowPriority,
    RegistryCache,
    CombinePages,
}

impl Region {
    /// Yürütme sırası: önce sayfalar çalışma kümelerinden düşer, sonra listeler boşaltılır.
    pub const ORDER: [Region; 8] = [
        Region::WorkingSets,
        Region::SystemFileCache,
        Region::ModifiedFileCache,
        Region::ModifiedList,
        Region::StandbyList,
        Region::StandbyLowPriority,
        Region::RegistryCache,
        Region::CombinePages,
    ];

    pub const fn bit(self) -> u32 {
        match self {
            Region::WorkingSets => 0x01,
            Region::SystemFileCache => 0x02,
            Region::StandbyLowPriority => 0x04,
            Region::StandbyList => 0x08,
            Region::ModifiedList => 0x10,
            Region::CombinePages => 0x20,
            Region::RegistryCache => 0x40,
            Region::ModifiedFileCache => 0x80,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Region::WorkingSets => t("Working sets", "Çalışma kümeleri"),
            Region::SystemFileCache => t("System file cache", "Sistem dosya önbelleği"),
            Region::ModifiedFileCache => t("Disk write cache", "Disk yazma önbelleği"),
            Region::ModifiedList => t("Modified page list", "Değiştirilmiş sayfalar"),
            Region::StandbyList => t("Standby list", "Bekleme listesi"),
            Region::StandbyLowPriority => t("Low-priority standby", "Düşük öncelikli bekleme"),
            Region::RegistryCache => t("Registry cache", "Kayıt defteri önbelleği"),
            Region::CombinePages => t("Combine identical pages", "Özdeş sayfaları birleştir"),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Region::WorkingSets => {
                t("Moves idle process pages to the cache", "Süreçlerin boşta duran sayfalarını önbelleğe taşır")
            }
            Region::SystemFileCache => {
                t("Shrinks the file cache working set", "Dosya önbelleğinin çalışma kümesini küçültür")
            }
            Region::ModifiedFileCache => {
                t("Flushes pending writes on fixed disks", "Sabit disklerde bekleyen yazmaları diske aktarır")
            }
            Region::ModifiedList => {
                t("Writes out pages waiting for disk", "Diske yazılmayı bekleyen sayfaları boşaltır")
            }
            Region::StandbyList => t(
                "Drops the whole cache; apps may slow down briefly",
                "Tüm önbelleği atar; programlar bir süre yavaşlayabilir",
            ),
            Region::StandbyLowPriority => t("Drops only rarely used cache", "Yalnızca az kullanılan önbelleği atar"),
            Region::RegistryCache => t("Writes registry changes to disk", "Kayıt defteri değişikliklerini diske yazar"),
            Region::CombinePages => {
                t("Merges pages with identical content", "Aynı içerikli sayfaları tek kopyaya indirir")
            }
        }
    }

    /// Kısa süreli takılma yaratabilecek bölgeler; otomatik temizlikte varsayılan olarak atlanır.
    pub const fn disruptive(self) -> bool {
        matches!(self, Region::ModifiedList | Region::StandbyList)
    }

    /// G/Ç bekleyen, belleği doğrudan boşaltmayan bölgeler: bellek adımlarıyla eşzamanlı koşar.
    pub const fn io_bound(self) -> bool {
        matches!(self, Region::ModifiedFileCache | Region::RegistryCache)
    }

    /// Bu Windows sürümünde desteklenip desteklenmediği.
    pub fn supported(self) -> bool {
        match self {
            Region::RegistryCache => sys::os_build() >= 9600,
            Region::CombinePages => sys::os_build() >= 10240,
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Mask(pub u32);

impl Mask {
    pub const ALL: Mask = Mask(0xFF);
    /// memreduct'ın varsayılanı: takılma yaratan iki liste dışında her şey.
    pub const STANDARD: Mask = Mask(0x01 | 0x02 | 0x04 | 0x20 | 0x40 | 0x80);
    pub const DISRUPTIVE: Mask = Mask(0x08 | 0x10);

    pub const fn contains(self, region: Region) -> bool {
        self.0 & region.bit() != 0
    }

    pub const fn with(self, region: Region, on: bool) -> Mask {
        if on { Mask(self.0 | region.bit()) } else { Mask(self.0 & !region.bit()) }
    }

    pub const fn without(self, other: Mask) -> Mask {
        Mask(self.0 & !other.0)
    }

    pub const fn is_empty(self) -> bool {
        self.0 & Mask::ALL.0 == 0
    }

    /// Maskedeki bölgeler, yürütme sırasıyla.
    pub fn regions(self) -> impl Iterator<Item = Region> {
        Region::ORDER.into_iter().filter(move |r| self.contains(*r))
    }

    pub fn count(self) -> usize {
        (self.0 & Mask::ALL.0).count_ones() as usize
    }

    /// Komut satırı biçimi: `standard`, `full`/`deep`, ya da `0x3F` gibi onaltılık maske.
    pub fn parse(text: &str) -> Option<Mask> {
        let text = text.trim();
        match text.to_ascii_lowercase().as_str() {
            "" | "standard" | "standart" => Some(Mask::STANDARD),
            "full" | "deep" | "derin" | "all" => Some(Mask::ALL),
            other => {
                let hex = other.strip_prefix("0x")?;
                let value = u32::from_str_radix(hex, 16).ok()?;
                let mask = Mask(value & Mask::ALL.0);
                (!mask.is_empty()).then_some(mask)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_are_unique_and_cover_all() {
        let combined = Region::ORDER.iter().fold(0u32, |acc, r| {
            assert_eq!(acc & r.bit(), 0, "{r:?} biti tekrar ediyor");
            acc | r.bit()
        });
        assert_eq!(combined, Mask::ALL.0);
    }

    #[test]
    fn standard_excludes_disruptive() {
        assert_eq!(Mask::STANDARD.0 & Mask::DISRUPTIVE.0, 0);
        assert_eq!(Mask::STANDARD.0 | Mask::DISRUPTIVE.0, Mask::ALL.0);
        for r in Region::ORDER {
            assert_eq!(Mask::DISRUPTIVE.contains(r), r.disruptive());
        }
    }

    #[test]
    fn regions_follow_execution_order() {
        let order: Vec<_> = Mask(Region::CombinePages.bit() | Region::WorkingSets.bit()).regions().collect();
        assert_eq!(order, [Region::WorkingSets, Region::CombinePages]);
    }

    #[test]
    fn parse_accepts_names_and_hex() {
        assert_eq!(Mask::parse("full"), Some(Mask::ALL));
        assert_eq!(Mask::parse(" Standard "), Some(Mask::STANDARD));
        assert_eq!(Mask::parse("0x09"), Some(Mask(0x09)));
        assert_eq!(Mask::parse("0x100"), None, "geçerli bit içermeyen maske reddedilir");
        assert_eq!(Mask::parse("0xZZ"), None);
        assert_eq!(Mask::parse("hepsi"), None);
    }

    #[test]
    fn with_toggles_single_bit() {
        let m = Mask::STANDARD.with(Region::StandbyList, true);
        assert!(m.contains(Region::StandbyList));
        assert_eq!(m.with(Region::StandbyList, false), Mask::STANDARD);
    }
}
