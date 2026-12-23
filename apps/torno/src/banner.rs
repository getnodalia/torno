//! The loading banner over the setup's frames: Torno's portrait on a photograph of a mechanic at
//! work, with the step that runs (`torno_ui_egui::starting`). The Nodalia apps share it.

use nodalia_splash::{Colors, Progress, Splash};
use torno_ui_egui::starting::Starting;

const BACKDROP: &[u8] = include_bytes!("../../../assets/branding/splash/torno.jpg");
/// Who made the photograph, as the banner prints it.
const CREDIT: &str = "Lewis Hine, 1920";
/// The portrait's side in pixels, twice its size on the banner.
const ICON: u32 = 256;

/// The banner; its colours are the theme's when it is drawn ([`show`]). It stays at least `stay`
/// seconds, as chosen in Preferences.
pub fn new(stay: u64) -> Splash {
    let splash = Splash::new("Torno", torno_ui_egui::help::VERSION, colors()).with_backdrop_jpeg(BACKDROP).with_credit(CREDIT);
    let splash = match stay {
        0 => splash,
        seconds => splash.with_min_visible(std::time::Duration::from_secs(seconds.min(10))),
    };
    match crate::app_icon::rgba(ICON as usize) {
        Ok(rgba) => splash.with_icon_rgba(rgba, ICON, ICON),
        Err(e) => {
            log::warn!("loading banner icon: {e}");
            splash
        }
    }
}

/// One frame of the banner, in the theme the preferences applied.
pub fn show<T>(banner: &mut Splash, setup: &Starting<T>, ui: &mut egui::Ui) {
    banner.set_colors(colors());
    let (share, label) = setup.progress();
    let progress = Progress::detached();
    progress.step(share, &label);
    banner.ui(ui, &progress);
}

fn colors() -> Colors {
    let t = torno_theme::Tokens::get();
    Colors::new(t.app_bar, t.panel, t.text, t.text_dim, t.accent, t.border)
}
