# Geoinfocom Desktop

Windows uchun Yangi yil ish stoli: shimol yog'dusi sekin harakatlanadigan qishki manzara,
"Yangi yilgacha … qoldi" sanog'i va pastki panelda shabadada tebranadigan chiroqlar.

![Ko'rinish](docs/preview.png)

## O'rnatish

1. [Releases](https://github.com/overlordbyte/geoinfocom-desktop/releases/latest) sahifasidan
   `geoinfocom-desktop.exe` ni yuklab oling.
2. Ikki marta bosing. Windows "Windows protected your PC" desa: **More info → Run anyway**.

Dastur o'zini `%LOCALAPPDATA%\GeoinfocomDesktop` ga ko'chiradi va Windows bilan birga
ishga tushadi. Administrator huquqi kerak emas. Windows 10 va 11 da ishlaydi.

## Nima qiladi

| Qatlam | Tavsif |
| --- | --- |
| Fon | Tog'lar, muzlagan ko'l, archa, kiyiklar, oy va Qorbobo chanasi. |
| Shimol yog'dusi | Ish stoli belgilarining orqasida sekin to'lqinlanadi (sekundiga ~10 kadr, faqat yuqori qism qayta chiziladi). |
| Sanoq | O'ng tomonda, oltin hoshiyali bayramona kartochkada (qizil "flip-soat" raqamlari): "Yangi yilgacha N KUN qoldi", soat va daqiqa, ostida Geoinfocom imzosi. 1-yanvar kuni tabrik ko'rinadi. |
| Pastki panel | Panel ustida qor qatlami va kichik chiroqlar: ketma-ket yonib-o'chadi (bir necha xil o'yin navbatma-navbat almashadi), shabadada tebranadi, sichqoncha tegsa qimirlaydi, bosishlarga xalaqit bermaydi. |

O'yin, video yoki taqdimot to'liq ekranda ochilganda bezaklar yashirinadi va animatsiya
to'xtaydi; oyna kattalashtirilib ish stoli ko'rinmay qolganda ham aurora to'xtaydi.

## Sozlamalar

Pastki o'ng burchakdagi (tray) belgini bosing:

- Pastki panel bezagi, jonli shimol yog'dusi: yoqish/o'chirish
- Windows bilan birga ishga tushsin
- Avtomatik yangilansin / Yangilanishni tekshirish
- **Chiqish**: bezaklar yopiladi va avvalgi fon rasmi qaytariladi

## Avtomatik yangilanish

Dastur ishga tushgandan 30 soniya o'tib, keyin har 6 soatda GitHub'dagi so'nggi relizni
tekshiradi. Yangi versiya bo'lsa (internet mavjud bo'lganda), `geoinfocom-desktop.exe` ni
yuklab oladi, uni relizdagi `.sha256` bilan solishtiradi, o'zini almashtiradi va qayta
ishga tushadi. Internet bo'lmasa hech narsa qilmaydi va keyinroq yana urinadi.

Yangi versiya chiqarish (dasturchilar uchun):

1. `Cargo.toml` dagi versiyani oshiring (masalan `1.0.1`) va `main` ga yuklang.
2. GitHub'da **Actions → Release → Run workflow** ni bosing (yoki `v1.0.1` tegini yuklang).

GitHub Actions exe ni yig'adi va `v1.0.1` relizini chiqaradi; ishlab turgan barcha kompyuterlar
bir necha soat ichida o'zi yangilanadi.

## Manbadan yig'ish

```sh
cargo build --release                      # Windows'da: target\release\geoinfocom-desktop.exe
cargo run --release -- --preview out.png 1920x1080   # istalgan OS'da ko'rinishni PNG ga chizadi
cargo test
```

Kod tuzilishi (`src/`):

- `scene.rs`: manzara va harakatlanuvchi aurora
- `countdown.rs`: Yangi yil sanog'i va Geoinfocom imzosi
- `garland.rs`: chiroqlar fizikasi (Verlet arqon + mayatnik chiroqlar, shabada, sichqoncha)
- `decor.rs`: pastki panel uchun qor
- `layout.rs`: har xil ekran o'lchamlarida joylashuv
- `platform.rs`: Windows qismi (fon, oynalar, tray, avtoishga tushish)
- `updater.rs`: GitHub relizlaridan yangilanish
- `preview.rs`: `--preview` rejimi

## Litsenziya

Kod: [MIT](LICENSE). Great Vibes shrifti: [SIL Open Font License](assets/OFL.txt).
Archa tasviri Geoinfocom tomonidan taqdim etilgan.
