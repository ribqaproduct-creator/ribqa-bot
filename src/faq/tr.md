# Sık sorulan sorular

Bu sayfa, kenar çubuğundaki her menüyü sırayla anlatır: ne işe yarar, ekranda ne görürsünüz ve en sık sorulan sorular. Ekran görüntülerindeki bütün rakamlar örnek veridir; her görüntünün altında "Örnek veri" etiketi bulunur. Sizin hesabınız ya da bir işlem kaydı değildir.

> Ayrıntılı DCA ve Grid anlatımı için [Rehber](#/guide) sayfasına bakın. Bu sayfa menülerin kullanımını anlatır.

## Uygulamanın düzeni {#layout}

![Pano ekranı: solda kenar çubuğu, üstte başlık çubuğu, altta durum çubuğu](shot:dashboard)

Her sayfa aynı düzeni kullanır:

- **Sol kenar çubuğu:** menüler. Gruplar: Genel bakış, Botlar, Araştırma, Portföy, Kontrol. En altta **Ayarlar**, **Hesap**, tema düğmesi ve kenar çubuğunu daraltma düğmesi bulunur.
- **Sol panel:** o sayfanın filtreleri ya da ayarları.
- **Orta alan:** sayfanın asıl işi; tablolar, formlar, grafikler.
- **Sağ panel:** özetler ve durum bilgisi. Dar pencerede sağ panel gizlenir; başlıktaki **Özet paneli** düğmesiyle açılır.
- **Başlık çubuğu (üstte):** sayfa adı ve düğmeleri, mod etiketi (**Simülasyon** ya da **Simülasyon + Canlı**), testnet kullanılıyorsa **Testnet borsa** rozeti, **BTC 30 gün** etiketi (bkz. [BTC ve 50 günlük ortalaması](#/faq?s=market-trend)), uyarı zili, borsa ve ribqa.com bağlantı etiketleri, hesabınız.
- **Durum çubuğu (altta):** borsa bağlantıları ve en yüksek gecikme, ribqa.com bağlantısı, BTC fiyatı, kasanın durumu (açık ya da kilitli), üyelik durumu (hesap yoksa **Giriş yapılmadı**) ve sürüm numarası.

**"Simülasyon" etiketi bir düğme mi?** Hayır, yalnızca bilgi gösterir. Bütün botlar simülasyonda çalışıyorsa **Simülasyon**, en az bir bot gerçek parayla işlem yapıyorsa **Simülasyon + Canlı** yazar. Gerçek para her bot için ayrı ayrı açılır.

**Bağlantı etiketlerindeki noktalar ne anlatır?** Yeşil nokta bağlantının çalıştığını gösterir. Etikete tıklarsanız bağlantı hemen yeniden denetlenir. Borsa etiketinde "anahtar yok" yazıyorsa kasada o borsa için kayıtlı bir anahtar yoktur; simülasyondaki botlar için anahtar gerekmez.

**Uyarı zilindeki sayı ne?** Okunmamış uyarılar: bütçe ya da pozisyon sınırının dolması, zarar durdurma, kapanan işlemler, bugün kapanan DCA/Grid döngüleri, stopla kapanan DCA/Grid döngüleri, sona eren bir DCA/Grid botu, kasanın otomatik kilitlenmesi, sunucuya ulaşılamaması, **Long bekletme**'nin açılması. Hangi uyarıları göreceğinizi **Ayarlar → Bildirimler** sekmesinden seçersiniz.

**Kenar çubuğundaki sayılar ve noktalar ne?** Bot menülerinin yanındaki sayı çalışan bot sayısıdır. **Pozisyonlar ve emirler** yanındaki sayı açık pozisyon ve açık döngü sayısıdır. **Risk ve güvenlik** yanında nokta varsa günlük stop tetiklenmiştir ya da **Long bekletme** açıktır ya da bir TradingView veya Pine botu çalışırken okunamamıştır; **Canlı** etiketi varsa en az bir bot gerçek parayla çalışıyordur.

**Pencereyi kapatınca ne olur?** Pencere gizlenir ve uygulama tepside (macOS'ta menü çubuğunda) çalışmaya devam eder; botlar işlem yapmayı sürdürür. İlk seferde bunu söyleyen bir bildirim çıkar. Pencereyi geri getirmek için tepsi simgesine tıklayın ya da menüsünden **ribqa bot'u aç**'ı seçin. Uygulamayı durdurmak için tepsi menüsünden **Çık**'ı seçin.

**Çıkınca ne olur?** Çalışan bot varsa uygulama önce duracak simülasyon botlarını ve canlı botları listeler. Borsadaki stop-loss emirleri orada kalır, ama uygulamayı yeniden açana kadar bu pozisyonları başka hiçbir şey yönetmez. macOS'ta Cmd+Q da aynı uyarıyı gösterir. Emri gönderilmiş ama henüz kayda geçmemiş bir canlı giriş varsa çıkış, kayıt için en fazla 10 saniye bekler. Çalışan bot yoksa uygulama hemen kapanır.

**Temayı nasıl değiştiririm, kenar çubuğunu nasıl daraltırım?** Kenar çubuğunun en altındaki tema düğmesi Açık → Koyu → Yüksek kontrast → Sistem sırasıyla değişir. Yanındaki ok kenar çubuğunu daraltır; klavyeden {{mod}}+B de aynı işi yapar.

**Neden kilit ekranı geliyor?** Kasa (borsa anahtarlarınızın şifreli kaydı), pencerede belirli bir süre hiçbir işlem yapılmazsa kendini kilitler: fare, klavye ya da kaydırma hareketi olmaması. İçinde anahtar olmayan kasa kilitlenmez. Botlar kilitliyken de çalışmaya devam eder; kilit yalnızca arayüzü ve anahtarları korur. Süreyi **Ayarlar → Borsa anahtarları → Otomatik kilit süresi** alanından seçersiniz: 5 dk ile 1 ay arasında. Gerçek para açık bir pozisyonu tutarken kasa otomatik kilitlenmez.

**Uygulamayı ikinci kez açarsam ne olur?** Aynı anda yalnızca bir kopya çalışır. Uygulamayı yeniden açmak, açık olan pencereyi öne getirir. TESTNET sürümü ile normal sürüm ayrı uygulamalardır ve yan yana çalışabilir.

## Pano {#dashboard}

Pano, neyin çalıştığını, ne kazandırıp ne kaybettirdiğini ve neyin dikkat istediğini tek ekranda gösterir. Uygulamada olmayan bir rakam tahmin edilmez; veri yoksa alan boş kalır.

- **Sol panel:** **Kapsam** (simülasyonda ve canlıda çalışan bot sayısı), **Botlar** (her türden kaç bot çalışıyor) ve **Long bekletme** kartı.
- **Orta alan:**
  - **Başlarken** listesi: bir botun ayarlanması ve çalışması. İki adımı da bir DCA ya da Grid botu tamamlar. Henüz bot yoksa liste, testini geçen DCA Long Classic şablonunu önerir. Hepsi tamamlanınca **Listeyi gizle** ile kaldırılır.
  - Özet kutuları: **Anlık açık K/Z**, **Bugün gerçekleşen**, **Net K/Z, tüm zamanlar**, **Kullanılan günlük zarar**, **Kullanılan sermaye**.
  - **Bot performansı** tablosu: her bot durumuyla, açık olanları, **Açık K/Z** (hepsi şimdi kapansa yazılacak sonuç), **Gerçekleşen** (kapanan işlemler ya da döngüler, ücretler sonrası), **Toplam** (ikisi birlikte: bot artıda mı ekside mi) ve **Kayıt**. Her botu buradan başlatıp durdurabilirsiniz.
  - **Açık pozisyonlar**: açık simülasyon pozisyonları son fiyatlarıyla, en kötüsü önce, **Stop → hedef** çubuğuyla.
  - **Son işlemler**: kapanan son 10 işlem.
- **Sağ panel:** **Uyarılar**, **Günlük stop** kartı ve bir borsa hesabı bağlıysa **Borsa hesabı (gerçek)** paneli.

**K/Z kutularına DCA ve Grid botları dahil mi?** Evet. **Bugün gerçekleşen** ve **Net K/Z, tüm zamanlar**, kapanan DCA/Grid döngülerini de ekler; ücretler ve fonlama düşülür, silinen botlar da sayılır. Her kutunun altındaki not toplamı ayırır: "TV/Pine x · DCA/Grid y". "TV/Pine", TradingView, Pine ve Yeni işlem pozisyonlarını ve kaldırılmış Vadeli, Spot ya da Pump botlarının sonuçlarını toplar; kutu adının yanındaki **i** de bunu söyler. **Kullanılan günlük zarar** yalnızca bu işlemleri sayar.

**"Kullanılan günlük zarar" neyi ölçer?** Kapanan işlemlerde bugün gerçekleşen zararın günlük stop sınırına oranını. Sınır, Risk ve güvenlik sayfasındaki simülasyon bakiyesi ve günlük stop yüzdesinden hesaplanır. Açık pozisyonların henüz gerçekleşmemiş zararı sayılmaz. DCA/Grid döngüleri de sayılmaz: bu botlar günlük stopun dışındadır.

## Tüm botlar {#all-bots}

![Tüm botlar: solda filtreler, ortada türlerine göre botlar](shot:bots)

Her türden botu (TradingView, Pine, DCA, Grid) tek tabloda gösterir.

- **Sol panel (filtreler):** arama (bot adı ya da sembol), tür, durum, piyasa (Spot/Futures), mod (Simülasyon/Canlı), borsa ve **Filtreleri temizle**. Filtreler adres satırında saklanır.
- **Orta alan:** sayfadaki botlar için dört kutucuk: **Çalışan** (kaç bottan), **Açık K/Z** (açık pozisyon ve döngülerle), **Gerçekleşen** (ücretler sonrası, tüm zamanlar) ve **Toplam**. Altında her bot türü için ayrı bir bölüm, masada hâlâ varsa **Sinyal botları** bölümü. DCA botları ve Grid botları sayfaları da kendi botları için aynı dört kutucukla açılır.
- **Sağ panel:** **BTC ve 50 günlük ortalaması**, her bot türü için özet ve **Dikkat gerekenler** listesi: günlük stop yüzünden durmuş botlar, duraklatılmış ya da sona ermiş DCA/Grid botları.

**Sinyal botlarına ve Sinyaller sayfasına ne oldu?** Sinyaller 3 Kasım 2026'da kullanımdan kaldırıldı. Sinyaller sayfası ve Sinyal botları sayfası yok, yeni sinyal botu da oluşturulamaz. Bu tarihten önce kaydedilmiş bir sinyal botu (Futures, Spot ya da Pump), açık pozisyonlarıyla birlikte Tüm botlar sayfasında kendi **Sinyal botları** bölümünde, **Kaldırıldı** etiketiyle görünür. Bir daha başlamaz. Açık pozisyonları kapanana kadar yönetilmeye devam eder; onları **Pozisyonlar ve emirler** sayfasında ya da botun kendi sayfasında kendiniz kapatabilirsiniz.

**Kaldırılmış bir sinyal botunun sayfasında ne var?** Adına tıklayın. Sayfa botun **Açık K/Z**, **Gerçekleşen**, **Toplam** ve **Kayıt** kutucuklarıyla, ardından her birinde **Kapat** düğmesi olan açık pozisyonlarıyla açılır. Simülasyon pozisyonu anlık fiyattan kapanır. Gerçek parayla açılmış bir pozisyonda borsaya gerçek bir piyasa emri gider; bu yüzden CLOSE yazmanız istenir. Sekmeler: **Genel**, **İşlemler** (kapanan işlemler ve CSV), **Emirler** (her açık pozisyonun kâr al ve zarar durdur emirleri) ve **Kayıt**. Gerçek paradaki bir bot **Mod** panelini ve **Simülasyona geç** seçeneğini korur: **Pozisyonları kapat ve geç** önce gerçek pozisyonlarını kapatır, **Sonra geç** pozisyonlar kapanınca botu Simülasyona geçirir.

**Sinyalle işlem yapmaya devam edebilir miyim?** Evet, kendi sinyallerinizle. **TradingView botu** kendi TradingView alarmlarınızı çalıştırır: gösterge veya strateji alarmları ribqa.com aktarıcısı üzerinden uygulamaya gelir ve koyduğunuz sınırlar içinde parite başına bir vadeli pozisyonu açar, kapatır veya ters çevirir. **Pine botu** kendi Pine-lite betiğinizi bu bilgisayarda çalıştırır. İkisi de **Yeni bot** sayfasından kurulur.

**Bir botu neden silemiyor ya da değiştiremiyorum?** Açık hiçbir şeyi olmayan botun satırında ve sayfasında **Sil** vardır; tek tıkla siler, **Geri al** 12 saniye ekranda kalır. Açık döngüsü ya da pozisyonu olan bot onun yerine **Durdur ve pozisyonu kapat** gösterir. Ayarlar botun kendi sayfasındadır: bot adına tıklayın. Ayrıntılar [DCA botları](#/faq?s=dca-bots) bölümünde.

## BTC ve 50 günlük ortalaması {#market-trend}

Üst çubuktaki **BTC 30 gün** etiketi ile Tüm botlar, DCA botları ve Grid botları sayfalarındaki **BTC ve 50 günlük ortalaması** paneli BTC'yi rakamlarla gösterir. Piyasanın nereye gideceğine dair bir yargı vermez. Aşağıdaki long grid seçeneği dışında hiçbir bot bu rakamları okumaz; o seçenek de yalnızca siz açarsanız okur.

- **Etiket:** BTC'nin son günlük kapanışı, 30 gün önceki kapanışa göre, % olarak. Tıklayınca Tüm botlar açılır.
- **Panel:** son günlük kapanış (**BTC günlük kapanış**), **50 günlük ortalama**, **Ortalamaya uzaklık** (kapanışın ortalamanın ne kadar üstünde ya da altında olduğu) ve **Değişim, son 30 gün**.
- **Kaynak:** Binance spot günlük BTC/USDT kapanışları, 15 dakikada bir okunur.
- **DCA ve Grid botlarında:** bir not, botun ne zaman kazandığını (piyasa yükselirken ya da düşerken), BTC'nin son günlük kapanışının 50 günlük ortalamaya göre nerede olduğunu ve değiştirilmemiş şablonlarda BTC'nin yükseldiği ve düştüğü aylardaki test ortalamalarını yazar. BTC, ortalamanın botun ters tarafındayken not uyarıya döner. Notu şablonlarda, oluşturma formlarında ve başlatabileceğiniz her botta görürsünüz; çalışan botta yalnız uyarı varken çıkar. Başlat düğmesini engellemez ve geciktirmez. BTC verisi yoksa not bunu söyler, Başlat her zamanki gibi çalışır.
- **Test ortalamaları:** Aralık 2024 ile Ekim 2026 arası; ayın son günlük kapanışı bir önceki ayınkiyle karşılaştırıldığında BTC 11 ayda yükseldi, 12 ayda düştü. Her ay eşit sayılır. Bir ayın hangi tarafta olduğu ancak ay bitince belli olur. Ayarları değiştirilmiş botlarda ortalama gösterilmez.
- **Long grid:** form **BTC'nin günlük kapanışı 50 günlük ortalamasının altındayken yeni döngü açma** seçeneğini sunar. Açık döngüler devam eder. Bu seçenek taraf değişimini ancak öbür tarafta üst üste 2 günlük kapanıştan sonra dikkate alır.

**Botlar bu rakamlara göre neden kendiliğinden davranmıyor?** Bir şey kurmadan önce tam olarak bunu iki yıllık veriyle test ettik (8 Ekim 2026, kurallar çalıştırmadan önce yazıldı). DCA'da BTC 50 günlük ortalamasının altında kapanırken yeni döngü başlatmamak en kötü botun düşüşünü 5 ila 7 puan azalttı, ama test döneminde getiriyi yaklaşık üçte bir düşürdü. Sinyal botlarında ortalamanın üstünde açılan long'lar ve altında açılan short'lar diğerlerinden daha az kaybetti, ama üç dönemin ikisinde yine de zarar etti. İki sonuç da uygulamanın buna göre işlem yapmasına yetecek kadar güçlü değildi. Uygulama rakamları gösterir, kararı siz verirsiniz.

## DCA botları {#dca-bots}

![DCA botları listesi](shot:dca)

DCA botu bir döngü boyunca fiyat düştükçe kademeli alım yapar (güvenlik emirleri), ortalama maliyeti düşürür ve kâr al seviyesinde bütün pozisyonu satar. Ayrıntılı anlatım [Rehber](#/guide?s=dca) sayfasında.

- **Liste:** ad, sembol, piyasa, yazıyla durum, bütçe, toplam K/Z, gerçekleşen kâr, düşüş, döngü sayısı. Her satırda botun düğmeleri vardır: **Başlat** (hiç çalışmamış bot) ya da **Sürdür**, çalışırken **Durdur** (döngü açıkken **Yeni girişleri duraklat**), açık döngü varsa **Durdur ve pozisyonu kapat**, yoksa **Sil**. Bu oturumda kurulmamış bir Canlı bot **Kur ve başlat** ya da **Kur ve sürdür** gösterir.
- **Başlıktaki düğmeler:** **DCA şablonları**, **CSV dışa aktar** ve **Yeni DCA botu**.
- **Sağ panel:** botların özeti ve **Strateji bütçesi ve kesici**: beyan edilen bakiye, strateji bütçe sınırı, **Botların ayırdığı**, **Sınır altında boş**, en yüksek kaldıraç ve portföy kesicisi.

![DCA botunun sayfası: genel bakış, açık döngü ve bütçe paneli](shot:dca-detail)

Bot adına tıklayınca botun sayfası açılır:

- **Sekmeler:** **Genel bakış**, **Döngüler**, **Emirler**, **Dolumlar**, **Ayarlar**, **Kayıt**. Bot gerçek paraya alındıysa **Gerçek ve simülasyon** sekmesi de eklenir.
- **Düğmeler:** sayfanın üstünde, satırdakiyle aynı düğmeler: **Başlat** ya da **Sürdür**, **Durdur** ya da **Yeni girişleri duraklat**, **Durdur ve pozisyonu kapat** ya da **Sil**. Botun durumu yanlarında yazıyla görünür, her tıklamanın sonucu alttaki satırda çıkar. **Kopyala** sayfa başlığındadır.
- **Sağ panel:** botun durumu, **Gerçek para** paneli ve strateji bütçesi.

**Bot durumları ne anlama gelir?**

| Durum | Anlamı |
|---|---|
| Giriş bekliyor | Bot çalışıyor, açık döngüsü yok; başlangıç koşulunu bekliyor |
| Döngüde | Bot çalışıyor ve açık bir döngüsü var |
| Duraklatıldı: açık döngü yönetiliyor | Yeni döngü açılmaz; açık döngü kâr al ya da stopa kadar yönetilir |
| Duraklatıldı: fiyat akışı 3 dakikadan eski | Bot 3 dakikadır yeni fiyat alamadı; fiyat gelince kendiliğinden devam eder |
| Zarar durdurdan sonra duraklatıldı | Son döngüyü bir stop kapattı; **Sürdür**'e basana kadar yeni döngü açılmaz |
| Durdu | Yeni döngü açmıyor ve açık döngüsü yok |
| Sona erdi | Bot likidasyon ya da kayıplar yüzünden kalıcı olarak bitti; **Kopyala** ile yeniden kurulabilir |

**Yeni girişleri duraklat, Durdur ve pozisyonu kapat, Sil arasındaki fark ne?**

- **Yeni girişleri duraklat:** yeni döngü açılmaz. Açık döngü yokken düğmede **Durdur** yazar. Açık döngü kâr al ya da stop seviyesine kadar yönetilmeye devam eder.
- **Durdur ve pozisyonu kapat:** açık döngü hemen piyasa fiyatından kapanır (komisyon ve kayma dahil) ve bot durur. Tek tık; düğmelerin altındaki satır nereden kapandığını ve net sonucu gösterir. Canlı botta borsadaki gerçek pozisyon kapanır ve stopu iptal edilir.
- **Sil:** tek tıkla botu listeden kaldırır; bir şey gönderilmeden önce 12 saniye **Geri al** vardır. Döngüleri ve dolumları CSV dışa aktarımında kalır. Canlı bot onun yerine **Kâğıda dön ve sil** gösterir.

**Botu neden silemiyor ya da değiştiremiyorum?** **Sil** yalnızca botun açık hiçbir şeyi yokken görünür; açık döngü varsa aynı yerde **Durdur ve pozisyonu kapat** vardır. Döngü açıkken yalnızca ad, başlangıç, yeniden başlatma ve koruma ayarları değişebilir; sembol, bütçe, kaldıraç ve strateji ayarları kilitlidir. Bunları hemen değiştirmek için **Durdur ve pozisyonu kapat**'ı kullanın, düzenleyin, sonra **Başlat**'a basın. Gerçek paradaki bir bot simülasyona dönmeden düzenlenemez; gerçek pozisyonu kapandıktan sonra **Kâğıda dön ve sil** ikisini tek tıkla yapar.

**Zarar durdurdan sonra ne olur?** Her stop çıkışı botu duraklatır: kaldıraç stopu, DCA botundaki kendi zarar durdurunuz ve gridde **Aralık dışında durdur**. Durum "Zarar durdurdan sonra duraklatıldı" olur; bot sayfası stopla kapanan döngüyü, fiyatı, saati ve net sonucu yazar. O satırdaki ya da kontrollerdeki **Sürdür**'e basana kadar yeni döngü açılmaz; bot kendiliğinden yeniden başlamaz. Bu oturumda kurulmamış bir Canlı bot **Kur ve sürdür** gösterir ve önce LIVE yazmanızı ister. Borsadaki stop gerçek bir pozisyonu kapattığında da aynısı olur.

**"Duraklatıldı: fiyat akışı 3 dakikadan eski" ne demek?** Bot 3 dakikadır yeni fiyat alamadı ve eski fiyatla işlem yapmamak için bekliyor. Genellikle borsanın ya da internet bağlantısının geçici bir kesintisidir. Fiyat gelince bot kendiliğinden devam eder ve kaçırdığı dakikaları sırayla işler; **Sürdür**'e basmak bu durumu çözmez. Bu sırada döngüyü kapatmak da fiyat gelene kadar mümkün olmaz, çünkü uygulama eski fiyatla kapanış yazmaz. Yeni bot kurmak da işe yaramaz: yeni bot aynı fiyat kaynağını kullanır.

**Uygulamayı kapatıp açınca botlarıma ne olur?** Simülasyonda çalışan botlar en eskisinden başlayarak kendiliğinden devam eder, ama yalnızca başlatma kontrollerinden yeniden geçerlerse: kaldıraç risk seviyesinin üst sınırını aşmamalı, ayarlar geçerli olmalı, bütçe sınırında ve bakiyede yer olmalı. Bir kontrolden geçemeyen bot durmuş kalır ve sayfası nedenini yazar ("Yeniden başlatmadan sonra devam ettirilmedi"). Açık döngüsü okunamayan bot da durmuş kalır. Gerçek paradaki bir bot durmuş gelir ve sizi bekler. Açık döngüler kaybolmaz; kapalı kalınan süre işlenir ve döngü yönetilmeye devam eder. Yeniden başlatmadan önce fiyat bulamadığı için yapılamayan zorunlu bir kapanış saklanır ve yeniden denenir.

**Bütçe sınırı nedir? "DCA/Grid bütçe sınırı aşıldı" hatası alıyorum.** Bütün DCA ve Grid botlarının bütçelerinin toplamı, simülasyon bakiyesinin risk seviyesine göre belirlenen payını aşamaz:

| Risk seviyesi | Temkinli | Sakin | Dengeli | Hırslı | Açgözlü |
|---|---|---|---|---|---|
| Toplam DCA/Grid bütçesi | %20 | %30 | %40 | %60 | %80 |

Örnek: yeni kurulumda (simülasyon bakiyesi 1000 USDT, seviye Temkinli) bütün DCA/Grid botları birlikte en fazla 200 USDT ayırabilir. Hata mesajı boş tutarı ve sınırı gösterir. Sınırı yükseltmek için Risk ve güvenlik sayfasında **Simülasyon bakiyesi (USDT)** değerini ya da risk seviyesini yükseltin. Durmuş ve döngüsü olmayan botlar bütçe ayırmaz.

**Asgari bütçe nedir?** Botun her emrinin en az paritenin kabul edilen en küçük emri kadar olduğu en küçük bütçe: çoğu paritede 5 USDT, bazılarında daha fazla (BTCUSDT vadeli yaklaşık 0,002 BTC ister, bugünkü fiyatla yaklaşık 93 USDT). Bütçe alanında ve **Özet** panelinde **Asgari bütçe** olarak görünür. Yeni bot uygulamanın kabul ettiği bir bütçeyle açılır: sınıra sığıyorsa şablonun bütçesi, sığmıyorsa en az asgari bütçe, yuvarlak bir sayıya yükseltilmiş olarak. Sınırın altındaki hiçbir bütçe asgariyi karşılamıyorsa form bütçeyi korur, daha az güvenlik emri (DCA) ya da grid aralığı kullanır, bunu alanın yanında yazar (örneğin "200 USDT bütçeye sığacak şekilde ayarlandı: 4 yerine 1 güvenlik emri.") ve **Geri al** sunar. DCA botunda stop, kendisinin ötesindeki güvenlik emirlerini zaten çıkarmıştır ("8 güvenlik emri → 4"); sayım kalan emirlerden başlar. Yazdığınız bütçe asla yükseltilmez. En az emirle bile sığmıyorsa alan gerçek asgariyi yazar ve Risk seviyesine bağlantı verir.

**"Başka bir bot bu sembolü, piyasayı ve yönü zaten kullanıyor" hatası?** Aynı sembol, piyasa ve yönde aynı anda yalnızca bir bot çalışabilir; aksi halde botların emirleri birbirine karışır. Ya diğer botu duraklatın ya da başka bir sembol seçin.

**Kaldıracı neden yükseltemiyorum?** Kaldıraç, risk seviyesinin izin verdiği en yüksek değerle sınırlıdır: Temkinli 2x, Sakin 3x, Dengeli 5x, Hırslı 10x, Açgözlü 20x. Spot her zaman 1x'tir. Seviyeyi bir botun kaldıracının altına düşürürseniz o bot yeni döngüleri bekletir ("Kaldıraç risk seviyenizin üst sınırının üstünde").

**DCA botunu gerçek paraya nasıl alırım?** Yalnızca gerçek para destekli sürümde ve Binance Futures botlarında. Botun sayfasındaki **Gerçek para** panelinde **Gerçek paradan önce** listesindeki üç koşul sağlanmalıdır: doğrulanmış bir Binance işlem anahtarı, bir stop (kaldıraç stopu, kendi zarar durdurunuz ya da düşüş durdurucusu) ve açık simülasyon döngüsünün olmaması. Sonra **Gerçek paraya geç**'e basıp LIVE yazarsınız. İlk 3 döngü pilot olarak küçük boyutla (yaklaşık 100 USDT'lik pozisyon) çalışır; **Pilotu bitir** ile tam boyuta geçilir. Gerçek para, uygulama yeniden başladıktan sonra da açık kalır. Bot gerçek paradayken ya da gerçek pozisyon tutarken borsası değiştirilemez.

**"Gerçek ve simülasyon" sekmesi neyi gösterir?** Her gerçek dolumu, simülasyonun aynı andaki dolumuyla karşılaştırır: fiyat farkı (kayma), bunun USDT maliyeti ve gecikme. Pozitif kayma maliyettir.

## Grid botları {#grid-bots}

![Grid botları listesi](shot:grid)

Grid botu bir fiyat aralığına eşit aralıklı alış ve satış emirleri yerleştirir ve fiyat bu aralıkta gidip geldikçe küçük kârlar toplar. Ayrıntılı anlatım [Rehber](#/guide?s=grid) sayfasında.

![Grid botunun sayfası](shot:grid-detail)

Liste, bot sayfası, düğmeler, durumlar, bütçe sınırı ve silme kuralları DCA botlarıyla aynıdır; yukarıdaki [DCA botları](#/faq?s=dca-bots) bölümü Grid için de geçerlidir. Grid'e özgü olanlar:

**"Duraklatıldı: fiyat grid aralığının dışında" ne demek?** Fiyat, botun alım-satım aralığının dışına çıktı. Grid emirleri aralığın içinde çalıştığı için bot bekler; fiyat aralığa dönünce devam eder.

**Neden hiç alım-satım olmuyor?** Grid seviyeleri arasındaki mesafe kadar fiyat hareketi olmadan dolum olmaz. Sakin bir piyasada saatlerce dolum olmaması normaldir. Botun sayfasındaki **Emirler** sekmesi bekleyen alış ve satış seviyelerini gösterir.

**Hazır grid şablonlarından hangisi testi geçti?** Hiçbiri. Testten yalnızca iki DCA şablonu geçti: DCA Long Klasik ve DCA Long Geniş. Grid şablonları öğrenmek ve denemek için duruyor; önce [Geriye dönük test](#/faq?s=backtest) ile denemeniz önerilir.

## Yeni bot {#new-bot}

![Yeni bot: bot türleri](shot:bot-new)

Bot türünü seçtiğiniz sayfa. Dört kart vardır: **DCA botu**, **Grid botu**, **TradingView botu** ve **Pine botu**. Her kart o türün nasıl işlem yaptığını, neye **Uygun** olduğunu, o türdeki **Botlarınız**ı (kaç tane, kaçı çalışıyor) ve DCA ile Grid için **Şablonlar**ından kaçının kontrolleri geçtiğini gösterir. DCA ve Grid kartlarında **Şablondan başla** ve **Boş başla** düğmeleri vardır; TradingView ve Pine kartları kendi sayfalarını açar. Kartların üstündeki **Simülasyon ve gerçek para** paneli bir botun simülasyondan gerçek paraya nasıl geçtiğini anlatır. Klavyede N tuşu da bu sayfayı açar.

![DCA botu oluşturma formu](shot:dca-new)

DCA ya da Grid formunda:

- **Bot:** ad, piyasa, yön (DCA'da) ya da grid modu, sembol, **Bütçe**, **Kaldıraç** ve **Marjin modu** (her zaman izole).
- **Emirler ve çıkışlar** (DCA) ya da **Grid** ayarları.
- Başlangıç ve yeniden başlatma ayarları.
- **Koruma:** **Bot düşüş durdurucusu**, **Long bekletme açıkken yeni döngüleri beklet**, long gridlerde **BTC'nin günlük kapanışı 50 günlük ortalamasının altındayken yeni döngü açma**, portföy kesicisi.

Sağdaki **Özet** paneli asgari bütçeyi, bütçenin sınıra sığıp sığmadığını, emir merdivenini, tahmini likidasyonu ve en kötü durumu gösterir. Her ayarın anlamı için formun üstündeki "Her ayar ne işe yarar?" bağlantısına basın.

Boş bir **Yeni DCA botu** formu, DCA Long Classic merdiveniyle açılır; bot düşüş durdurucusu, Long bekletme seçeneği ve portföy kesicisi açıktır. Formun üstündeki not, kontrolleri geçen şablonların adını yazar; boş grid formu 4 grid şablonundan 0'ının geçtiğini söyler.

**Oluştur ile Oluştur ve başlat arasındaki fark ne?** **Oluştur ve başlat** ana düğmedir: botu tek tıkla kaydeder ve başlatır; bütçesi şu anda sınırın altında boş olan tutara sığmalıdır. **Oluştur** botu kaydeder ve durdurulmuş bırakır. Başlatma reddedilirse bot yine de oluşturulur ve sayfasında hata nedeni gösterilir.

**Uygulama neden "Likidasyon mümkün, stop yok" onayı istiyor?** Özet panelinde bir likidasyon fiyatı var ve pozisyonu ondan önce kapatacak bir şey yok: kaldıraç stopu 0 ve zarar durdur (DCA) ya da **Aralık dışında durdur** (grid) kapalı. Buna 1x short DCA da girer: 1x short, fiyat yaklaşık iki katına çıkınca tasfiye olur.

**Stop nerede durur?** Her DCA ve Grid botu kaldıracından bir stop alır. **Stopta marjin üzerinden en büyük zarar** varsayılan olarak %20'dir; stop, ortalama girişten bu oranın kaldıraca bölümü kadar uzakta durur: 2x long'da %10 altında, 5x'te %4 (short'ta üstünde). Likidasyona olan mesafenin %80'inin ötesine hiç geçmez; stopu bu sınır belirliyorsa form bunu yazar. Form satırı gösterir, örneğin "Stop: ortalama girişin %10 altında · 2× kaldıraçta marjinin en fazla %20'si". Stopun önce ulaşacağı güvenlik emirleri derin uçtan çıkarılır ve form kaç tanesinin kaldığını yazar ("8 güvenlik emri → 4"). Hiç güvenlik emri kalmazsa form botun bir kez alım yapacağını yazar. Gridde long stopun altındaki alış seviyelerine (short stopun üstündeki satış seviyelerine) emir konmaz; stopu bir tarafta hiç emir bırakmayacak grid reddedilir. Stopsuz kaydedilmiş bir bot, sayfasında "Zarar durdur ayarlı değil" uyarısını ve **Bu stopu kullan** düğmesini gösterir. Kendi **Ortalama girişten zarar durdur** ayarınızı (DCA) açarsanız bu stopun yerine o geçer. Marjin zararını 0 yapmak kaldıraç stopunu kapatır. Stop çıkışı botu duraklatır (bkz. [DCA botları](#/faq?s=dca-bots)).

**Zarar durdur neden reddediliyor?** DCA'da zarar durdur, son güvenlik emrinin ötesinde ve merdivendeki her emrin likidasyon fiyatından önce olmalıdır; likidasyonun ötesindeki bir stop hiç tetiklenmez. Zarar durduru açtığınızda form uygun bir değer önerir.

## Şablonlar {#presets}

![Hazır ayarlar listesi](shot:presets)

Geçmiş fiyatlar üzerinde test edilmiş DCA ve Grid şablonları. Her şablonun test sonuçları ve bir kararı vardır. Her rakam bot başına aylıktır: her ay parite başına yeni bir 1000 USDT bot açılır; ay sonunda açık kalan döngü kapanana kadar sürer. Aylarca çalışan tek bir bot değildir.

- **Kontrolleri geçti:** dört kontrolün hepsi geçti. Her veri döneminde kâr, test döneminin güven aralığı sıfırın üstünde, test dönemindeki her ay kârlı ve likidasyon yok.
- **İncelemede:** dört kontrolün hepsini özgün test penceresinde geçti, ama yarım bir ayı da içeren sonraki bir çalıştırma her kontrolü doğrulamadı. Şablon, o ay gösterilerek, tarihli yeniden okumaya kadar listede kalır.
- **Geçemedi:** en az bir kontrol başarısız. Hangisinin başarısız olduğu yazar.

Sayfa, gösterilen tür için her kararın sayısı, sonraki yeniden okumanın tarihi ve süren simülasyonun gün sayısıyla açılır.

![Bir hazır ayarın sonuç sayfası](shot:preset)

Bir şablona tıklayınca ayarları, veri dönemlerine göre sonuçları ve test yöntemi açılır. **Simülasyonda başlat** şablondan bir simülasyon botu oluşturur ve tek tıkla başlatır; listenin üstündeki satır botu ve bütçesini yazar, bota bağlantı ve **Geri al** verir. **Özelleştir** şablonu formda açar; **Test et** şablonu geriye dönük test sayfasında açar.

**"Geçemedi" yazan bir şablonu kullanabilir miyim?** Evet, simülasyonda. **Simülasyonda başlat** onu diğerleri gibi başlatır ve listenin altındaki satır geçmiş testlerini geçmediğini yazar. Önce geriye dönük testte denemeniz önerilir.

**Şablonun ayarlarını değiştirirsem ne olur?** Ad ve bütçe serbesttir. Başka bir ayarı değiştirirseniz şablonun test sonuçları artık sizin botunuzu anlatmaz; form bunu bir uyarıyla bildirir ve bot şablon bağlantısı olmadan kaydedilir. Parite de önemlidir. Uyarı satırı, şablonun hangi paritelerde test edildiğini yazar. Yalnızca BTC şablonları BTCUSDT ister; başka paritede bağlantı düşer. Sıralı bir listede test edilen şablonlarda (örneğin hacme göre ilk 5 ya da altcoin şablonunun 6-15. sıradaki pariteleri) uyarı, paritenizin bu listede olup olmadığının denetlenmediğini söyler.

**"8 Ekim tarihinden beri simülasyon" sütunu nedir?** 8 Ekim 2026'dan beri sunucu tüm şablonları, testlerindeki simülatör ve ayarlarla 6 saatte bir ileriye doğru çalıştırıyor: her ay parite başına yeni bir 1000 USDT bot, 1x, ayın coin listesi; ücret, kayma ve fonlama dahil; açık döngüler son kapanıştan değerlenir. İçlerinde kimsenin parası yok; her şablonun testi bittikten sonra nasıl gittiğini gösterir. Sütun, başlangıçtan beri toplam getiridir, aylık değildir; test sütunu ise bot başına aylıktır. İlk 30 gün sütunda gün sayısı görünür (örneğin **3/30 g**) ve hiçbir şey sıralanmaz: birkaç hafta çoğunlukla piyasanın ne yaptığını gösterir. Şablonun kendi sayfası rakamları ilk günden, bu notla gösterir.

**"Önceki stop kuralıyla test edildi" ne demek?** Şablon sonuçları her şablonun eski stopuyla üretildi. 0.4.0'dan beri her DCA ve Grid şablonu kaldıraç stopunu kullanıyor ve bot bir zarar durdurdan sonra duraklıyor. Etiket o testlerden gelen her rakamın yanında durur: bu sayfada, Yeni bot'ta, bot formunda ve İşlemden önce sayfasında. BTC'nin yükseldiği ve düştüğü ayların ortalamalarında etiket yoktur, çünkü onlar şu anki stopla yapılan daha yeni bir testten gelir.

**Bu sonuçlar gelecekteki kârı gösterir mi?** Hayır. Geçmiş fiyatlar üzerinde, gösterilen masraflarla yapılmış bir simülasyondur; bir işlem kaydı ya da tahmin değildir.

## Geriye dönük test {#backtest}

![Geriye dönük test: solda test ayarları, ortada geçmiş testler](shot:backtest)

Bir DCA ya da Grid ayarını geçmiş fiyatlar üzerinde denersiniz. Gerçek paraya geçmeden önce en güvenli deneme yoludur.

- **Sol panel (Test ayarları):** bot türü, **Aralık** (15 dk, 1 sa, 4 sa, 1 gün), **Dönem** (30 gün ile 2 yıl arası ya da özel tarih; en fazla 3 yıl) ve botun bütün ayarları.
- **Testi çalıştır** testi başlatır; bu sırada mum verisinin indirilme durumu gösterilir. Aynı anda tek test çalışır.
- **Testler:** bu bilgisayarda saklanan son 50 test. Her satırda net sonuç, en büyük düşüş, döngü sayısı ve veri kapsamı yazar.

![Bir test raporu](shot:backtest-report)

Rapor; net K/Z, kapanan döngüler, en büyük düşüş, ücretler, en derin güvenlik emri, likidasyonlar, özkaynak grafiği ve döngü tablosunu gösterir. **Düzenle ve tekrar çalıştır** aynı ayarlarla formu açar.

**Test için neden giriş yapmam gerekiyor?** Geçmiş mum verisi, oturumunuzla ribqa.com sunucusundan alınır.

**Raporda "kapsam" düşük görünüyor, sorun mu?** Kapsam, istenen mumların ne kadarının alınabildiğini gösterir. %95'in altındaysa uyarı çıkar; eksik veriyle test sonucu daha az güvenilirdir.

**Test, botun gerçek sonucunu birebir gösterir mi?** Hayır. Komisyon dahildir, ancak vadeli işlemlerde fonlama ödemeleri, Long bekletme ve risk kapıları testte yoktur. Rapor bunu etiketlerle belirtir. Düşüş, seçilen mum aralığının kapanışlarında okunur; simülasyondaki botlar ise 1 dakikalık mum kullanır. Uzun aralık düşüşün daha azını gösterir.

## Rehber {#guide}

![Rehber sayfası](shot:guide)

DCA ve Grid botlarının uygulama içi el kitabı: nasıl çalıştıkları, sayılarla örnekler, her ayarın anlamı, risk hesabı, geriye dönük test, gerçek para ve terimler sözlüğü. Soldaki **İçindekiler** listesi bölümler arasında gezinmenizi sağlar; formlardaki "Her ayar ne işe yarar?" bağlantıları sizi ilgili bölüme götürür. Rehber Türkçe, İngilizce ve Almancadır; diğer dillerde İngilizce açılır.

## Pozisyonlar ve emirler {#positions}

![Pozisyonlar ve emirler: Simülasyon sekmesi](shot:positions)

Açık olan her şey burada. Simülasyon ve gerçek para ayrı sekmelerdedir ve birbirine karışmaz.

- **Simülasyon sekmesi:** son **Fiyat** ve **Anlık K/Z** ile TradingView, Pine ve kaldırılmış sinyal botlarının açık pozisyonları ve DCA/Grid botlarının açık döngüleri. Solda sembol, bot ve yön filtreleri; sağda toplamlar, pozisyonların ve döngülerin açık K/Z'si ve beyan edilen bakiyeye göre maruziyet.

**"Anlık K/Z" nedir?** Pozisyon son fiyattan kapansa yazılacak sonuç: ücretler dahil, USDT ve pozisyon sermayesinin %'si olarak; kapanan işlemle aynı hesap. Motor, pozisyon açıkken fiyatı 4 saniyede bir okur; henüz fiyatı okunmamış pozisyonda tahmin değil **Fiyat bekleniyor** yazar. **Stop → hedef** çubuğu fiyatın stop (sol) ile hedef (sağ) arasındaki yerini gösterir; çentik girişi gösterir.
- **Borsa sekmesi:** anahtarı kasada olan her borsadaki gerçek pozisyonlar.

![Borsa sekmesi: Binance hesabındaki gerçek pozisyonlar](shot:positions-exchange)

**Kapat düğmesi gerçek emir gönderir mi?**

- **Simülasyon sekmesinde:** hayır. Pozisyon anlık fiyattan kapanmış sayılır. **Tümünü kapat** bütün simülasyon pozisyonlarını ve DCA/Grid döngülerini kapatır ve onay için CLOSE yazmanızı ister. Gerçek parayla çalışan bir DCA/Grid botu varsa onun Binance pozisyonu da kapatılır; uygulama bunu onay penceresinde ayrıca yazar.
- **Borsa sekmesinde:** evet. Her **Kapat** ve **Tümünü kapat**, pozisyonun bulunduğu borsaya gerçek bir azaltma (reduce-only) piyasa emri gönderir ve CLOSE yazmanızı ister. Anahtarı kasaya kabul edilen her emir borsasında çalışır (liste Borsa anahtarları bölümünde). Bu, uygulamanın her sürümünde yapabildiği tek elle yazma işlemidir.

**Kapatma ne zaman tamamlanmış sayılır?** Yalnızca hesap o sembolde sıfır pozisyon gösterdiğinde. Bir kalıntı kalırsa uygulama bir azaltma emri daha gönderir; hesap sıfırlanana kadar stop iptal edilmez ve hiçbir şey kayda geçmez. **Tümünü kapat**, biri başarısız olsa bile her pozisyonu dener ve sonunda hâlâ açık kalanları listeler.

**Borsa sekmesinde düğmeler neden gri?** Hesap bilgisi 60 saniyeden eskiyse kapatma düğmeleri yeni bilgi gelene kadar bekler; eski bilgiyle gerçek emir gönderilmez.

**"Borsa stopu yok" etiketi ne demek?** Gerçek bir pozisyon için borsa, koruyucu zarar durdur emrini onaylamadı. Uygulama bu pozisyonu korumaya çalışır; böyle bir etiket gördüğünüzde pozisyonu borsada da kontrol edin.

## Geçmiş ve istatistik {#history}

![Geçmiş ve istatistik](shot:history)

Kapanan işlemler ve performans istatistikleri.

- **Sol panel (filtreler):** sembol, dönem (bugün, 7, 30 ya da 90 gün), bot, yön ve çıkış nedeni.
- **Orta alan:**
  - Toplamlar: **Net K/Z**, kazanç oranı, **Kâr faktörü**, **Maks düşüş**, işlem sayısı, **Ortalama işlem**, **En iyi işlem** ve **En kötü işlem**.
  - **Zaman içinde net K/Z**: her kapanan işlemden sonraki toplam ve altında her UTC gününün neti (kazançlar yukarı, kayıplar aşağı).
  - **Bota göre**, **Çıkış nedenine göre** ve **Sembole göre**: her biri için işlem sayısı, kayıt (hedefte / stopta kapanan), net ve ortalama sonuç.
  - İşlem tablosu, en altta kapanan döngüleri gösteren **DCA/Grid döngüleri** bölümü (ücretler ve fonlama sonrası, silinen botlar dahil).
- **Sağ panel:** **Seçim** (gösterilen işlemler, dönem, long / short, kazanç / kayıp) ve **Seriler** (şu anki seri, en uzun kazanç ve kayıp serileri).
- Başlıktaki **CSV dışa aktar** işlemleri, **Eski sinyal atlamalarını dışa aktar (0.4.0 öncesi)**, sinyal botlarının sinyaller kaldırılana kadar tuttuğu atlama kaydını dosyaya yazar.

**Rakamlar filtrelere uyar mı?** Evet. Sayfadaki her rakam, toplamlar, grafik ve dökümler dahil, filtrelerden geçen işlemler üzerinden, uygulamanın başka yerlerindeki toplamlarla aynı kurallarla hesaplanır. Üstteki toplamlar kapanan işlemleri kapsar; DCA/Grid döngülerinin toplamları kendi bölümündedir, Pano ikisini toplar.

**Gerçek ve simülasyon işlemleri birlikte mi sayılıyor?** Hayır. Gerçek para destekli sürümde **İstatistik kapsamı** ile **Simülasyon** ya da **Gerçek para** seçilir; ikisi asla toplanmaz.

## Risk ve güvenlik {#risk}

![Risk ve güvenlik: riske genel bakış, bölümler ve risk seviyesi](shot:risk)

Bütün sınırlar ve güvenlik kontrolleri tek yerde. Değişiklikler hemen uygulanır. Soldaki **Bölümler** listesi her bölüme götürür ve durumunu gösterir.

- **Şu anki risk** (üstte): **Bütün stoplar vurursa** (açık pozisyonların mevcut stoplarında yazılacak sonuç, ücretler dahil), **Günlük stopa kalan** (bütün stoplar vurursa tetiklenip tetiklenmeyeceğiyle), **Kullanılan sermaye**, **Kullanılan DCA/Grid bütçesi** ve **Kesiciye kalan**.
- **Açık risk**: her açık pozisyon mevcut stopuyla (breakeven devreye girdiyse **Girişte**), fiyatın stopa uzaklığı ve orada yazılacak sonuçla. En büyük kayıp önce.
- Ardından risk seviyesi ve limitleri, günlük stop, **Long bekletme**, Canlı kapısı, acil durum kontrolleri ile DCA/Grid bütçesi ve kesici. Sağda: bota göre maruziyet ve telefondan uzaktan kontrol.

**"Günlük stopa kalan" nasıl hesaplanır?** Günlük stop, bugün gerçekleşen NET sonuç limite (simülasyon bakiyesinin bir payı) inince tetiklenir. Bugün yapılan kâr alanı büyütür, zarar tüketir. Gerçekleşmemiş zararlar pozisyon kapanana kadar sayılmaz.

**Risk seviyeleri neyi değiştirir?**

| Seviye | Maks. kaldıraç | Maks. pozisyon (TradingView ya da Pine botu başına) | Pozisyon başına sermaye | Günlük stop | DCA/Grid bütçesi |
|---|---|---|---|---|---|
| Temkinli | 2x | 3 | %2 | %2 | %20 |
| Sakin | 3x | 5 | %4 | %4 | %30 |
| Dengeli | 5x | 8 | %6 | %6 | %40 |
| Hırslı | 10x | 12 | %10 | %10 | %60 |
| Açgözlü | 20x | 20 | %15 | %15 | %80 |

Yüzdelerin hepsi **Simülasyon bakiyesi (USDT)** üzerinden hesaplanır. Açgözlü seviyesini seçerken uygulama bir uyarı gösterir ve **Riski anlıyorum** onayı ister.

**Kendi günlük zarar sınırımı koyabilir miyim?** Evet, ama yalnızca daha sıkı bir sınır. Seviyenin sınırından gevşek bir değer yazarsanız seviyenin sınırı geçerli kalır.

**Canlıya hazırlık kontrolü ne yapar?** Gerçek paraya geçmeden önce gereken her şeyi tek seferde okur: Binance adresi, yalnızca işlem yetkili anahtar, bilgisayar saatinin Binance'ten farkı, Futures bakiyesi, tek yönlü pozisyon modu, hiçbir botun tutmadığı pozisyonlar, günlük stop, **Long bekletme**, üyelik ve canlı botlar. Her satır **Tamam**, **Dikkat** ya da **Engel** olarak işaretlenir; sorunlu satırda düzeltileceği yere giden **Düzelt** bağlantısı vardır. Kontrol yalnızca okur, hiçbir emir göndermez. **Kontrol et** ile yeniden çalıştırırsınız.

**Long bekletme nedir?** ribqa.com'un belirlediği bir kapı. Üç durumu vardır. **Kapalı**: hiçbir giriş bekletilmez. **Açık**: yeni long girişler bekler; short'lar sürer. **Okunamadı**: bu okumaya ihtiyaç duyan girişler reddedilir. Bir DCA ya da Grid botu buna yalnızca formunda **Long bekletme açıkken yeni döngüleri beklet** işaretliyse uyar; açık döngüler her durumda sürer. Durum Panoda, burada Risk ve güvenlik sayfasında ve kenar çubuğunda **Risk ve güvenlik** yanındaki noktada görünür.

**Acil durumda ne yaparım?** **Acil durum** bölümünde:

- **Tüm botları durdur:** çalışan her TradingView ve Pine botunda **Durdur**'a basmakla aynıdır. Yeni giriş açılmaz; açık pozisyonlar yönetilmeye devam eder.
- **Tüm DCA ve Grid botlarını duraklat**.
- **Tüm DCA ve Grid döngülerini kapat** (CLOSE yazarak).

Bir borsadaki gerçek pozisyonları kapatmak için **Pozisyonlar ve emirler → Borsa** sekmesini kullanın.

## Ayarlar {#settings}

![Ayarlar: Genel sekmesi](shot:settings-page)

Bölümler solda, her birinin güncel durumuyla listelenir (dil ve tema, gösterilen uyarılar, telefon, anahtar sayısı, sürüm). Sağ panel bu kurulumu özetler: sürüm, güncelleme durumu, derleme, Binance emirlerinin gittiği yer, kasa, anahtarlar, telefon ve gösterilen uyarılar; altında yardım bağlantıları.

- **Genel:** **Dil** (sayı, tutar, tarih ve saat dilimi önizlemesiyle), **Tema** (Açık, Koyu, Yüksek kontrast, Sistem; her biri önizlemeli) ve **Klavye kısayolları**. Örnekler: {{mod}}+1…9 menülere gider, N yeni bot açar, {{mod}}+B kenar çubuğunu daraltır.
- **Bildirimler:** zilin hangi **Uygulama içi uyarılar**ı göstereceği; Güvenlik, Botlar ve işlemler, Piyasa ve bağlantı olarak gruplanır. Her satır uyarının ne zaman çıktığını ve şu an kaç tane olduğunu söyler. Birini gizlemek yalnızca bildirimi gizler; botlar yine buna göre davranır.
- **Cihazlar:** telefondan uzaktan kontrol için eşleştirme, eşlenen telefonun neler yapıp neler yapamayacağı ve eşleştirmenin nasıl korunduğu.
- **Borsa anahtarları:** API anahtarlarınız, hangi anahtarın ekleneceği, bağlantı testleri, kasa ve parolası.
- **Hakkında:** sürüm ve derleme, güncellemeler, kurulum ayrıntıları (sistem, WebView2, uç noktalar, veri klasörü) ve destek için **Tanılama bilgisini kopyala**, verilerinizin nereye gittiği, lisans ve kaynak kod, iletişim. **Tanılama bilgisini kopyala** veri klasörü yolunu ve masa kimliğini içermez.

![Borsa anahtarları sekmesi: kayıtlı anahtarlar ve kasa](shot:accounts)

**Hangi Binance anahtarını eklemeliyim?** Yalnızca işlem (trade) yetkisi olan, **çekim yetkisi kapalı** ve Futures izni açık bir anahtar. Uygulama anahtarı eklerken Binance'e sorarak yetkilerini doğrular; çekim yetkisi açık anahtarları kabul etmez. Anahtar ve gizli anahtar yalnızca bu bilgisayarda, şifreli kasada tutulur; hiçbir sunucuya gönderilmez.

**Hangi borsalarda gerçek emir verilebilir?** Şimdilik yalnızca Binance vadeli işlemleri. Binance emirleri Binance test ağında uçtan uca denendi. Uygulama 14 borsa tanıyor. Yedisinde emir yolu var ve her biri ancak kendi test ağı denemelerini geçince canlıya geçer: Binance geçti; Bybit, OKX, Bitget, Gate, BingX ve Deribit henüz geçmedi, bu yüzden onlar için gerçek parayı açma isteği reddedilir. Anahtarları yine de hesap görünümü ve **Borsa** sekmesinden pozisyon kapatmak için çalışır. Deribit'te pozisyon başına izole teminat olmadığı için denemeden sonra da yeni girişlere kapalı kalır. Diğer yedisi (HTX, Phemex, CoinEx, Kraken Futures, Bitfinex, Hyperliquid, WOO X) yalnızca fiyat verisi ve simülasyon sunar, anahtar almaz. Hyperliquid emirleri kendi test ağında deneniyor ve bu sürümde yer almıyor. WOO X bu sürümde gerçek emir için planlanmadı. Kraken Futures'ta denemenin yapılacağı bir test ağı yok. Her borsanın durumu **Borsa anahtarları** altındaki **Borsalar** tablosunda görünür. MEXC yalnızca fiyat verisidir: vadeli emirleri API ile yalnızca onaylı kurumsal hesaplara açıyor. Bot kararları her borsada Binance fiyatlarıyla verilir. Durum çubuğundaki "Fiyat kaynağı" sayısı, uygulamanın fiyatını okuduğu borsalardır; bu tabloda olmayan, yalnızca fiyat veren borsalar da dahildir.

**Kasa nedir, parolasını unutursam ne olur?** Kasa, anahtarlarınızın bu bilgisayardaki şifreli kaydıdır. Parola kurtarma yoktur: parolayı unutursanız **Kasayı sıfırla** ile kasa ve içindeki bütün anahtarlar silinir ve anahtarlarınızı yeniden eklersiniz. Gerçek para açık bir pozisyonu tutarken kasa kilitlenemez, sıfırlanamaz ve anahtarlar değiştirilemez: **Kaldır** o zaman bunu tutan Canlı botları her birine bağlantıyla listeler. Aksi halde **Kaldır** tek tıktır ve 12 saniye **Geri al** vardır.

**Otomatik kilit süresini nasıl değiştiririm?** **Borsa anahtarları** sekmesindeki **Otomatik kilit süresi** alanından: 5 dk, 15 dk, 30 dk, 1 sa, 4 sa, 8 sa, 12 sa, 24 sa, 1 hafta ya da 1 ay. Süre, penceredeki son işleminizden itibaren sayılır. İçinde anahtar olmayan kasa kilitlenmez. Uzun süreler, bilgisayar açık kaldığı sürece anahtarların da açık kalması demektir.

![Cihazlar sekmesi: telefon eşleştirme](shot:settings-devices)

**Telefonla ne yapabilirim?** Eşleştirilen telefon botların durumunu görebilir, botları durdurabilir ve her şeyi kapatabilir; asıl iş bu bilgisayarda kalır. **QR oluştur** tek kullanımlık, 2 dakika geçerli bir kod üretir. Kodu kimseyle paylaşmayın ve ekran görüntüsünü almayın.

![Hakkında sekmesi: sürüm ve güncellemeler](shot:settings-about)

**Güncellemeler nasıl gelir?** Uygulama açıldıktan kısa süre sonra ve 6 saatte bir güncelleme denetler. Yeni sürüm varsa **Kur ve yeniden başlat** ile kurulur. Her yeniden başlatmadan sonra pozisyonlar ve döngüler geri yüklenir; simülasyonda çalışan botlar başlatma kontrollerinden yeniden geçerlerse kendiliğinden devam eder. Ayrıntılar [DCA botları](#/faq?s=dca-bots) bölümünde. Gerçek paradaki bir bot durmuş gelir ve sizi bekler. Her güncelleme kurulmadan önce uygulamanın içindeki imza anahtarıyla doğrulanır. Gerçek para açıkken güncelleme kurulmaz.

## Hesap {#account}

![Hesap sayfası: ribqa.com hesabı](shot:account)

ribqa.com hesabınız. Giriş yapmadıysanız sayfa hesapsız nelerin çalıştığını yazar; **Giriş yap** ve **Ücretsiz hesap aç** düğmeleri buradadır. Giriş yaptıysanız üstte: adınız ve e-postanız, üyelik durumu ve plan, **Yenile** ve **Çıkış yap**.

- **Üyelik:** plan, abonelik durumu, geçerlilik tarihi (açık betada **Bitiş tarihi yok**) ve **Son denetim**: uygulamanın üyeliği ribqa.com'dan en son ne zaman okuduğu (girişte, açılışta ve **Yenile**'ye basınca).
- **Hesap gerektirenler:** canlı botlar, ribqa.com mum geçmişi üzerinde geriye dönük test, girişten önceki piyasa kontrolleri (fonlama ve emir defteri derinliği), TradingView alarmları, ribqa.com Telegram botunun bildirimleri ve telefon bağlama. Simülasyondaki DCA, Grid ve Pine botları hesapsız çalışır.
- **Bu bilgisayardaki oturum:** servis, girişin saklandığı yer ({{keychain}}) ve TESTNET derlemesinin ayrı giriş yaptığı.
- **ribqa.com'da yönet:** profil ve parola, ödeme ve API anahtarları web sitesinde açılır.
- **Sağ panel:** üyelik, plan, canlı botların işlem açıp açamayacağı, ribqa.com bağlantısı ve borsa anahtarı sayısı.

**Çıkış yap** önce onay ister. Simülasyon botları çalışmaya devam eder. Canlı botlar yeniden giriş yapana kadar yeni işlem açmaz, açık işlemleri yönetilmeye devam eder. Botlar, pozisyonlar, geçmiş ve borsa anahtarları bu bilgisayarda kalır.

**Hesap açmam gerekiyor mu?** Simülasyon için gerekmez. İlk açılışta kasa parolanızı belirleyin; ardından simülasyonda DCA, Grid ve Pine botları kurup çalıştırabilirsiniz. Temkinli ve Sakin risk seviyelerinde Pine botu ve Yeni işlem, ribqa.com'un yalnızca giriş yapanlara gönderdiği fonlama ve emir defteri verisine ihtiyaç duyar; giriş yapana kadar işlem açmaz ve sayfa bunu yazar. Gerçek para için her zaman giriş yapılmış, aktif bir ribqa.com hesabı gerekir. **Giriş yap** düğmesi üst çubukta, Hesap sayfasında ve hesap isteyen her özelliğin yanında bulunur.

**TESTNET sürümünü de kullanıyorum. Neden orada giriş yapmamı istiyor?** Her sürüm kendi oturumunu ve kendi kasa kaydını {{keychain}}'nde tutar; bu yüzden bir sürümde giriş, çıkış ya da kasa sıfırlama diğerini etkilemez. TESTNET sürümünde bir kez giriş yapın. Kasası, orada ilk kez kilidini açtığınızda sürümün kendi kaydına taşınır.
