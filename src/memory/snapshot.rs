//! Fiziksel bellek ve sayfa listelerinin anlık görüntüsü.

use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use super::ntapi::{self, SystemMemoryListInformation};

const PAGE_SIZE: u64 = 4096;

/// Sayfa listeleri (bayt). Okumak `SeProfileSingleProcessPrivilege` ister.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lists {
    pub zeroed: u64,
    pub free: u64,
    pub modified: u64,
    pub standby: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Kullanılabilir fiziksel bellek (donanıma ayrılan hariç).
    pub total: u64,
    /// Boş + sıfırlanmış + bekleme listesi.
    pub available: u64,
    pub commit_total: u64,
    pub commit_limit: u64,
    pub lists: Option<Lists>,
}

impl Snapshot {
    /// Yalnız fiziksel bellek ve taahhüt; tepsi için saniyede bir yeterince ucuz.
    pub fn quick() -> Snapshot {
        let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: dwLength doldurulmuş yapı.
        unsafe { GlobalMemoryStatusEx(&mut status) };
        Snapshot {
            total: status.ullTotalPhys,
            available: status.ullAvailPhys,
            commit_limit: status.ullTotalPageFile,
            commit_total: status.ullTotalPageFile.saturating_sub(status.ullAvailPageFile),
            lists: None,
        }
    }

    /// Sayfa listeleriyle birlikte; yetki yoksa `lists` boş kalır.
    pub fn full() -> Snapshot {
        let mut snapshot = Snapshot::quick();
        snapshot.lists =
            ntapi::query::<SystemMemoryListInformation>(ntapi::SYSTEM_MEMORY_LIST_INFORMATION).ok().map(|info| Lists {
                zeroed: info.zero_page_count as u64 * PAGE_SIZE,
                free: info.free_page_count as u64 * PAGE_SIZE,
                modified: info.modified_page_count as u64 * PAGE_SIZE,
                standby: info.page_count_by_priority.iter().map(|&p| p as u64).sum::<u64>() * PAGE_SIZE,
            });
        snapshot
    }

    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    /// Kullanım yüzdesi (0–100).
    pub fn load(&self) -> f32 {
        if self.total == 0 { 0.0 } else { (self.used() as f64 * 100.0 / self.total as f64) as f32 }
    }

    pub fn commit_load(&self) -> f32 {
        if self.commit_limit == 0 { 0.0 } else { (self.commit_total as f64 * 100.0 / self.commit_limit as f64) as f32 }
    }

    /// Bileşim: (aktif, değiştirilmiş, bekleme, boş). Toplamı `total`'a eşittir.
    /// Liste bilgisi yoksa yalnız aktif ve kullanılabilir ayrılır.
    pub fn composition(&self) -> Composition {
        match self.lists {
            Some(lists) => {
                let free = (lists.free + lists.zeroed).min(self.total);
                let standby = lists.standby.min(self.total - free);
                let modified = lists.modified.min(self.total - free - standby);
                Composition { active: self.total - free - standby - modified, modified, standby, free }
            }
            None => Composition { active: self.used(), modified: 0, standby: 0, free: self.available },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Composition {
    pub active: u64,
    pub modified: u64,
    pub standby: u64,
    pub free: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    #[test]
    fn composition_sums_to_total() {
        let s = Snapshot {
            total: 16 * GB,
            available: 7 * GB,
            lists: Some(Lists { zeroed: GB, free: GB, modified: GB / 2, standby: 5 * GB }),
            ..Default::default()
        };
        let c = s.composition();
        assert_eq!(c.free, 2 * GB);
        assert_eq!(c.standby, 5 * GB);
        assert_eq!(c.active + c.modified + c.standby + c.free, s.total);
    }

    #[test]
    fn composition_clamps_inconsistent_lists() {
        // Listeler farklı anlarda okunduğu için toplam bazen fiziksel belleği aşar.
        let s = Snapshot {
            total: 8 * GB,
            available: 6 * GB,
            lists: Some(Lists { zeroed: 0, free: 3 * GB, modified: 2 * GB, standby: 4 * GB }),
            ..Default::default()
        };
        let c = s.composition();
        assert_eq!(c.active + c.modified + c.standby + c.free, s.total);
        assert_eq!(c.active, 0);
    }

    #[test]
    fn composition_without_lists_splits_used_and_available() {
        let s = Snapshot { total: 8 * GB, available: 3 * GB, ..Default::default() };
        let c = s.composition();
        assert_eq!((c.active, c.free), (5 * GB, 3 * GB));
        assert!((s.load() - 62.5).abs() < 0.01);
    }

    #[test]
    fn live_snapshot_is_sane() {
        let s = Snapshot::full();
        assert!(s.total > 0 && s.available <= s.total);
        assert!(s.commit_total <= s.commit_limit);
    }
}
