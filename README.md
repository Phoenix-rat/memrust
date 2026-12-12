# memrust

Windows için hafif bellek temizleyici. [Mem Reduct](https://github.com/henrypp/memreduct)'ın Rust ile baştan yazılmış hâli.

- **Tepside canlı yüzde.** Simge görev çubuğu temasına uyar, uyarı eşiğinde kehribar rengine, kritik eşikte mercan zemine geçer.
- **Sekiz bölge.** Çalışma kümeleri, sistem dosya önbelleği, disk yazma önbelleği, değiştirilmiş sayfalar, bekleme listesi, düşük öncelikli bekleme listesi, kayıt defteri önbelleği ve özdeş sayfa birleştirme. *Standart* temizlik takılma yaratan iki listeye dokunmaz, *Derin* temizlik hepsini boşaltır.
- **Ölçülen sonuç.** Her temizlikte serbest bırakılan bellek, boşalan bellek ve süre ölçülür, geçmişe yazılır.
- **Akıllı otomatik temizlik.** Kullanım eşiği ve düzenli aralık kuralları var. İki temizlik arasında en az iki dakika beklenir. Sonuçsuz kalan bir temizlikten sonra on dakika yeniden denenmez.
- **UAC'siz başlangıç.** Oturum açılışında zamanlanmış görevle yönetici yetkisiyle başlar, her açılışta UAC sorulmaz.
- **Kısayol ve orta tıklama** ile her yerden temizlik.
- **Otomatik güncelleme.** `main` dalına yapılan her gönderim yeni bir sürüm yayımlar. Uygulama sürümü arka planda indirir, SHA-256 özetini doğrular, kendini değiştirip yeniden başlar.

## Kaynak kullanımı

Tepsi süreci tek iş parçacıklı bir Win32 döngüsüdür. Saniyede bir, Windows'un birleştirebildiği bir zamanlayıcıyla iki çekirdek sayacı okur. Pencere ayrı bir süreçtir; kapatıldığında belleğinin tamamı sisteme geri döner.

## Kullanım

```
memrust.exe                 Tepsi simgesini başlatır ve pencereyi açar
memrust.exe --tray          Yalnız tepsi simgesi
memrust.exe --clean         Standart bölgeleri temizler
memrust.exe --clean=full    Tüm bölgeleri temizler
memrust.exe --clean=0x3F    Onaltılık bölge maskesiyle (Mem Reduct bitleriyle aynı)
```

Taşınabilir kip için exe'nin yanına boş bir `config.toml` koyun. Aksi hâlde ayarlar `%APPDATA%\memrust` klasöründe tutulur.

## Derleme

Rust 1.95+ ve MSVC derleme araçları gerekir.

```
cargo build --release
```

## Lisans

GPL-3.0. Arayüz [Slint](https://slint.dev) ile yapıldı.
