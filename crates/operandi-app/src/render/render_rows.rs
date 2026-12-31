//! The Render item's rows as channel rows (GitHub #41): each row names its
//! channel (`operandi_core::render_channels`) just before it is drawn, and
//! gets the light, key click, selection and right-click menu every other
//! channel row has (UIC-112, UIC-119, UIC-326).
use crate::Operandi;
use operandi_core::animation::ChannelKey;
use operandi_core::render_channels;
use operandi_core::render_settings::RenderSettings;

/// What a tab's rows are drawn against: the app, for their channels'
/// lights, and a new scene's settings, their defaults.
pub(crate) struct RenderRows<'a> {
    app: &'a Operandi,
    defaults: RenderSettings,
}

impl<'a> RenderRows<'a> {
    pub(crate) fn new(app: &'a Operandi) -> Self {
        Self {
            app,
            defaults: RenderSettings::new_scene(),
        }
    }

    /// The next row is the Render item's colour channel `name`.
    pub(crate) fn colour(&self, name: &str) {
        self.app.render_colour_row(name);
    }

    /// The next row is the Render item's channel `name`.
    pub(crate) fn channel(&self, name: &str) {
        self.app.render_row(&[name]);
    }
}

/// The defaults read as plain settings: `defaults.samples`.
impl std::ops::Deref for RenderRows<'_> {
    type Target = RenderSettings;
    fn deref(&self) -> &RenderSettings {
        &self.defaults
    }
}

impl Operandi {
    /// The next row is the Render item's colour channel `name`.
    pub(crate) fn render_colour_row(&self, name: &str) {
        let parts = ["r", "g", "b"].map(|p| format!("{name}.{p}"));
        self.render_row(&parts.each_ref().map(String::as_str));
    }

    /// The next row is these channels of the Render item (a colour's
    /// three). The row works out its own None / Constant light.
    pub(crate) fn render_row(&self, names: &[&str]) {
        let keys: Vec<ChannelKey> = names.iter().map(|n| render_channels::key(n)).collect();
        debug_assert!(
            keys.iter()
                .all(|k| operandi_core::animation::read(&self.editor.scene, k).is_some()),
            "the Render item has no channel {names:?}"
        );
        if let Some(light) = self.row_light(&keys) {
            light.give();
        }
    }
}
