use crate::lang::{t, tf};
use crate::panel::{Item::*, show};

#[cfg(windows)]
pub const SITE: &str = "https://rezaahmadi.ir";
/// A heart in the icon font.
#[cfg(windows)]
pub const HEART: &str = "\u{EB52}";
/// What stands before and after the heart.
pub fn credit() -> [&'static str; 2] { [t!("توسط رضا احمدی با", "Made by Reza Ahmadi with"), t!("برای ایرانیان", "for Iranians")] }
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn about() {
    show(t!("درباره من", "About"), &[
        Title(&tf!("AvaType نسخهٔ {VERSION}", "AvaType {VERSION}")),
        Text(t!("AvaType (آواتایپ) گفتار فارسی و انگلیسی را به متن تبدیل می‌کند و در هر برنامه‌ای که باز است، همان‌جا که مکان‌نما قرار دارد، می‌نویسد. کافی است روی دکمهٔ شناور کلیک کنید یا کلید میانبر را بزنید و حرف بزنید.", "AvaType turns Persian and English speech into text and types it where your cursor is, in any program. Click the floating button or press the shortcut, and speak.")),
        Text(t!("•  تایپ همزمان با حرف زدن\n•  فرمان‌های صوتی، نیم‌فاصله و نوشتن عددها با رقم\n•  واژه‌نامهٔ شخصی برای اسم‌ها و اصطلاحات\n•  تبدیل فایل صوتی و ویس به متن و زیرنویس", "•  Types while you speak\n•  Voice commands and automatic corrections\n•  A personal word list for names and terms\n•  Audio files and voice messages to text and subtitles")),
        Text(t!("تشخیص گفتار روی همین کامپیوتر انجام می‌شود و صدای شما به جایی فرستاده نمی‌شود. اینترنت فقط برای گرفتن نسخهٔ جدید برنامه به کار می‌رود.", "Speech is recognized on this computer and your voice is not sent anywhere. The internet is used only to get new versions.")),
        Link(t!("تشخیص گفتار با کتابخانهٔ متن‌باز tinyasr:", "Speech recognition library:"), "https://github.com/dkaraush/tinyasr"),
        Link(t!("نرم‌افزار آزاد (GPL). کد برنامه:", "Free software (GPL). Source code:"), crate::update::PROJECT),
        Credit,
    ], &[t!("بستن", "Close")]);
}
