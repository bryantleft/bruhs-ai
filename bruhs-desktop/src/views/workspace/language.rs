//! Apply the device language to the workspace.
use super::*;
pub(super) use crate::views::language::Language;

impl Workspace {
    pub(super) fn ui_language(&self) -> Language {
        self.system_language
    }
    pub(super) fn refresh_language_ui(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let language = self.ui_language();
        self.sidebar_search.update(cx, |field, cx| {
            field.set_placeholder(
                language.text(sidebar_ui::SIDEBAR_SEARCH_PLACEHOLDER),
                window,
                cx,
            )
        });
        let prompt = language.text("Search");
        self.settings_search
            .update(cx, |input, cx| input.set_placeholder(prompt, window, cx));
        self.settings_search_catalog.clear();
        self.refresh_settings_search(cx);
    }
}
