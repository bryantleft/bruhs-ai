//! Plan my day on Calendar: the day plan's draft, review, apply and undo,
//! with its save recovery. The rules live in `bruhs_models` planning.

use super::*;
use bruhs_ui::press::on_press_view;
use bruhs_ui::zoom::px;

#[cfg(test)]
mod availability_tests;
/// The day plan's wording.
const DAY_PLAN_APPLIED: &str = "Day plan applied.";
const PLAN_MY_DAY_LABEL: &str = "Plan my day";
const DAY_PLAN_KEEP_LABEL: &str = "Keep";
const DAY_PLAN_SAVING: &str = "Saving day plan…";
const DAY_PLAN_SAVING_SHORT: &str = "Saving…";
const DAY_PLAN_NOT_SAVED: &str = "Day plan was not saved.";
const DAY_PLAN_NOT_LOADED: &str =
    "Day-plan recovery has not loaded. Retry loading before planning.";
const DAY_PLAN_REFRESH_LABEL: &str = "Refresh saved tasks and calendar";
const DAY_PLAN_RETRY_LABEL: &str = "Retry day-plan recovery";
const DAY_PLAN_DISMISS_LABEL: &str = "Dismiss";
/// Desktop reads the saved workspace for both recoveries; these say when
/// it could not.
const DAY_PLAN_UNREADABLE: &str =
    "The saved day plan could not be read. Keep this window open and retry.";
const DAY_PLAN_SOURCES_UNREADABLE: &str =
    "Saved tasks and calendar could not be read. Keep this window open and retry.";

/// What the saved workspace held when the day plan's refresh read it again.
enum SavedSources {
    /// The version this window last read or wrote: nothing newer exists.
    Unchanged,
    /// Another instance saved over it.
    Changed,
    Unreadable,
}

impl Workspace {
    pub(super) fn planning_work_items(&self) -> Vec<WorkItem> {
        self.work_items
            .iter()
            .map(DesktopWorkItem::to_work_item)
            .collect()
    }

    pub(super) fn planning_calendar_events(
        &self,
        cx: &Context<'_, Self>,
    ) -> Vec<bruhs_models::CalendarEvent> {
        planning_calendar_events_in(self.visible_calendar_events(cx), local_offset_minutes_east)
    }

    pub(super) fn planning_now(&self) -> Zoned {
        #[cfg(test)]
        if let Some(now) = self.day_plan_test_now {
            return now;
        }
        Zoned::now()
    }

    /// The local focus suggestion, offered once the first unfinished task
    /// is stored and saved with the change that added it.
    pub(super) fn offer_focus_suggestion(&mut self) {
        if self
            .automation_state
            .suggestions
            .iter()
            .any(|suggestion| suggestion.id == bruhs_models::PROTECT_FOCUS_SUGGESTION_ID)
        {
            return;
        }
        self.automation_state.offer_focus_suggestion(
            unfinished_task_count(&self.work_items),
            self.calendar_events.len(),
            EpochMs::now().as_millis(),
        );
    }

    /// Plan my day: Calendar on today's Day view, with the proposed focus
    /// blocks to review above it.
    pub(super) fn plan_my_day(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.active_view != AppView::Calendar {
            self.activate_sidebar_view(AppView::Calendar, window, cx);
        }
        self.calendar_mode = DesktopCalendarMode::Day;
        self.calendar_anchor = self.planning_now().date();
        self.draft_desktop_day_plan(cx);
    }

    /// Keep an applied plan: its blocks stay and Undo goes away.
    pub(super) fn keep_day_plan(&mut self, cx: &mut Context<'_, Self>) {
        if self.day_plan_busy() {
            return;
        }
        self.day_plan_undo = None;
        self.persist_and_notify(cx);
    }

    /// Calendar's Plan my day button: a sun, with its words when the bar
    /// has room.
    pub(super) fn render_plan_my_day_button(
        &self,
        words: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        web_button(
            "plan-my-day",
            WebButtonVariant::Ghost,
            if words {
                WebButtonSize::Default
            } else {
                WebButtonSize::IconDefault
            },
            ButtonState::disabled_if(self.day_plan_proposal.is_some() || self.day_plan_busy()),
        )
        .debug_selector(|| "desktop-day-plan".to_string())
        .aria_label(PLAN_MY_DAY_LABEL)
        .tooltip(|window, cx| bruhs_ui::tooltip::Tooltip::new(PLAN_MY_DAY_LABEL).build(window, cx))
        .map(|el| on_press_view(el, cx, |this, window, cx| this.plan_my_day(window, cx)))
        .child(
            svg()
                .path(assets::SUN_ICON_PATH)
                .size(px(theme::ICON_PX))
                .flex_shrink_0()
                .text_color(theme::rambutan_400()),
        )
        .when(words, |el| el.child(PLAN_MY_DAY_LABEL))
        .into_any_element()
    }

    /// Above the calendar: the day plan's recovery, its applied banner and
    /// the review, or nothing while there is no plan to show.
    pub(super) fn render_day_plan_strip(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let mut rows = self.render_day_plan_recovery(cx);
        rows.extend(self.render_day_plan_applied(cx));
        rows.extend(self.render_day_plan_review(cx));
        (!rows.is_empty()).then(|| {
            div()
                .id("desktop-day-plan-strip")
                .debug_selector(|| "desktop-day-plan-strip".to_string())
                .flex_shrink_0()
                .max_h(relative(0.5))
                .overflow_y_scroll()
                .px(px(PAGE_GUTTER_PX))
                .py_3()
                .border_b_1()
                .border_color(theme::longan_800())
                .flex()
                .flex_col()
                .gap_2()
                .children(rows)
                .into_any_element()
        })
    }

    pub(super) fn draft_desktop_day_plan(&mut self, cx: &mut Context<'_, Self>) {
        let now = self.planning_now();
        let result = native_day_plan_window(now.date()).and_then(|window| {
            bruhs_models::propose_day_plan_with_availability(
                EpochMs::saturating_from_i64(now.as_millis()).as_f64(),
                window,
                &self.planning_work_items(),
                &self.planning_calendar_events(cx),
                &self.scheduling_preferences.availability,
                local_offset_minutes_east,
            )
        });
        match result {
            Ok(proposal) => {
                self.day_plan_proposal = Some(proposal);
                self.day_plan_error = None;
            }
            Err(error) => self.day_plan_error = Some(error.to_string()),
        }
        cx.notify();
    }

    pub(super) fn apply_desktop_day_plan(&mut self, cx: &mut Context<'_, Self>) {
        if self.day_plan_busy() {
            return;
        }
        let Some(proposal) = self.day_plan_proposal.as_ref() else {
            return;
        };
        if !self.day_plan_loaded {
            self.day_plan_error = Some(DAY_PLAN_NOT_LOADED.into());
            cx.notify();
            return;
        }
        if !self.save_status.is_saved() {
            self.day_plan_error =
                Some("Finish saving current changes before applying the day plan.".into());
            cx.notify();
            return;
        }
        let now = self.planning_now();
        let result = native_day_plan_window(now.date()).and_then(|window| {
            bruhs_models::prepare_day_plan_with_availability(
                proposal,
                &self.planning_work_items(),
                &self.planning_calendar_events(cx),
                window,
                now.as_millis(),
                &self.scheduling_preferences.availability,
                local_offset_minutes_east,
            )
        });
        let prepared = match result {
            Ok(prepared) => prepared,
            Err(error) => {
                self.day_plan_error = Some(error.to_string());
                self.day_plan_proposal = None;
                cx.notify();
                return;
            }
        };
        let events = prepared
            .added_events
            .iter()
            .map(|event| {
                Some(DesktopCalendarEvent {
                    id: event.id.clone(),
                    title: event.title.clone(),
                    start_at: local_datetime_from_ms(event.start_at_ms)?,
                    end_at: local_datetime_from_ms(event.end_at_ms)?,
                    all_day: event.all_day,
                    color: event.color.clone(),
                    notes: event.notes.clone(),
                    ..Default::default()
                })
            })
            .collect::<Option<Vec<_>>>();
        let Some(events) = events else {
            self.day_plan_error =
                Some("A planned time cannot be represented locally. Review a new plan.".into());
            cx.notify();
            return;
        };
        for changed in prepared.changed_tasks {
            if let Some(current) = self
                .work_items
                .iter_mut()
                .find(|task| task.id == changed.id)
            {
                current.planning = changed.planning;
                current.updated_at = current
                    .updated_at
                    .max(EpochMs::saturating_from_i64(now.as_millis()));
            }
        }
        self.calendar_events.extend(events);
        self.day_plan_undo = Some(DesktopAppliedPlan {
            ownership: prepared.ownership,
        });
        self.day_plan_proposal = None;
        self.day_plan_error = None;
        self.save_day_plan(cx);
    }

    pub(super) fn undo_desktop_day_plan(&mut self, cx: &mut Context<'_, Self>) {
        if self.day_plan_busy() {
            return;
        }
        let Some(applied) = self.day_plan_undo.as_ref() else {
            return;
        };
        if !self.day_plan_loaded {
            self.day_plan_error = Some(DAY_PLAN_NOT_LOADED.into());
            cx.notify();
            return;
        }
        if !self.save_status.is_saved() {
            self.day_plan_error =
                Some("Finish saving current changes before undoing the day plan.".into());
            cx.notify();
            return;
        }
        let now = self.planning_now();
        let prepared = match bruhs_models::prepare_day_plan_undo(
            &applied.ownership,
            &self.planning_work_items(),
            &self.planning_calendar_events(cx),
            now.as_millis(),
        ) {
            Ok(prepared) => prepared,
            Err(error) => {
                self.day_plan_error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        for changed in prepared.changed_tasks {
            if let Some(current) = self
                .work_items
                .iter_mut()
                .find(|task| task.id == changed.id)
            {
                current.planning = changed.planning;
                current.updated_at = current
                    .updated_at
                    .max(EpochMs::saturating_from_i64(now.as_millis()));
            }
        }
        self.calendar_events
            .retain(|event| !prepared.removed_event_ids.contains(&event.id));
        self.day_plan_undo = None;
        self.day_plan_error = None;
        self.save_day_plan(cx);
    }

    /// Web `DayPlanState::busy`: a day plan's save or a recovery read is
    /// running.
    pub(super) fn day_plan_busy(&self) -> bool {
        self.day_plan_saving || self.day_plan_reading
    }

    /// Saves an applied or undone plan and waits for that save, so Calendar
    /// can say whether it reached the disk.
    fn save_day_plan(&mut self, cx: &mut Context<'_, Self>) {
        self.persist_and_notify(cx);
        // A workspace without a state file (most tests) saves nothing.
        self.day_plan_saving = self.save_status == SaveStatus::Saving;
    }

    /// The save carrying a day plan ended. Once it is on disk Calendar stops
    /// saying "Saving…"; when it failed, Calendar says so and offers the web's
    /// recovery.
    pub(super) fn finish_day_plan_save(&mut self) {
        if self.save_status.is_saved() && self.day_plan_error.as_deref() == Some(DAY_PLAN_NOT_SAVED)
        {
            // A later save, such as the save strip's Retry, carried the plan.
            self.day_plan_error = None;
        }
        if !self.day_plan_saving {
            return;
        }
        match self.save_status {
            // A later batch carries the plan.
            SaveStatus::Saving => {}
            SaveStatus::Saved => self.day_plan_saving = false,
            SaveStatus::Failed(_) | SaveStatus::Conflict | SaveStatus::RecoveryRequired(_) => {
                self.day_plan_saving = false;
                self.day_plan_error = Some(DAY_PLAN_NOT_SAVED.into());
            }
        }
    }

    #[cfg(not(test))]
    fn saved_workspace_path(&self) -> Option<PathBuf> {
        desktop_state_path()
    }

    /// Tests save only when they opt in with a file of their own.
    #[cfg(test)]
    fn saved_workspace_path(&self) -> Option<PathBuf> {
        self.persistence_test_path.clone()
    }

    /// Web "Refresh saved tasks and calendar". The web re-reads its stores
    /// because another tab may have changed them. Desktop has one writer
    /// per workspace, so its saved tasks and calendar are never newer than
    /// this window's unless another instance saved over them. The saved
    /// workspace is read again off the UI thread: when it is still the
    /// version this window last read or wrote, the window's records stay
    /// (they hold every unsaved change), the error clears and a failed
    /// save is tried again; when another instance changed it, Calendar says so
    /// and saving pauses, as the save strip's conflict does.
    pub(super) fn refresh_day_plan_sources(&mut self, cx: &mut Context<'_, Self>) {
        if self.day_plan_busy() {
            return;
        }
        if !self.day_plan_loaded {
            self.day_plan_error = Some(DAY_PLAN_NOT_LOADED.into());
            cx.notify();
            return;
        }
        if let SaveStatus::RecoveryRequired(_) = self.save_status {
            // Saving is paused until the saved workspace is recovered.
            self.day_plan_error = self.save_status.alert().map(str::to_string);
            cx.notify();
            return;
        }
        let Some(path) = self.saved_workspace_path() else {
            self.finish_day_plan_refresh(SavedSources::Unchanged, cx);
            return;
        };
        self.day_plan_reading = true;
        cx.notify();
        let coordinator = self.persistence.clone();
        cx.spawn(async move |workspace, cx| {
            let sources = cx
                .background_spawn(async move {
                    // Holding the writer's lock keeps a save from landing
                    // between the two reads.
                    let Ok(expected) = coordinator.write_lock.lock() else {
                        return SavedSources::Unreadable;
                    };
                    let sources = match DiskVersion::read(&path) {
                        Ok(actual) if actual == *expected => SavedSources::Unchanged,
                        Ok(_) => SavedSources::Changed,
                        Err(_) => SavedSources::Unreadable,
                    };
                    drop(expected);
                    sources
                })
                .await;
            let _ = workspace.update(cx, |this, cx| this.finish_day_plan_refresh(sources, cx));
        })
        .detach();
    }

    fn finish_day_plan_refresh(&mut self, sources: SavedSources, cx: &mut Context<'_, Self>) {
        self.day_plan_reading = false;
        match sources {
            SavedSources::Unchanged => {
                self.day_plan_error = None;
                if matches!(self.save_status, SaveStatus::Failed(_)) {
                    self.save_day_plan(cx);
                }
            }
            SavedSources::Changed => {
                self.day_plan_error = Some(SaveError::Conflict.to_string());
                self.save_status = SaveStatus::Conflict;
            }
            SavedSources::Unreadable => {
                self.day_plan_error = Some(DAY_PLAN_SOURCES_UNREADABLE.into());
            }
        }
        cx.notify();
    }

    /// Web "Retry day-plan recovery": read the saved day plan again after
    /// the saved workspace could not be read at startup, from the state
    /// file or its backup as startup does. Only the plan's undo receipt is
    /// restored; saving stays paused until the workspace is recovered.
    pub(super) fn retry_day_plan_recovery(&mut self, cx: &mut Context<'_, Self>) {
        if self.day_plan_loaded || self.day_plan_busy() {
            return;
        }
        let Some(path) = self.saved_workspace_path() else {
            self.finish_day_plan_recovery(Ok(None), cx);
            return;
        };
        self.day_plan_reading = true;
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let receipt = cx
                .background_spawn(async move {
                    match load_desktop_state_with_backup(&path) {
                        (Some(state), _, _) => Ok(state.day_plan_undo),
                        // No saved workspace: no plan to recover.
                        (None, None, _) => Ok(None),
                        (None, Some(_), _) => Err(()),
                    }
                })
                .await;
            let _ = workspace.update(cx, |this, cx| this.finish_day_plan_recovery(receipt, cx));
        })
        .detach();
    }

    fn finish_day_plan_recovery(
        &mut self,
        receipt: Result<Option<DesktopAppliedPlan>, ()>,
        cx: &mut Context<'_, Self>,
    ) {
        self.day_plan_reading = false;
        match receipt {
            Ok(receipt) => {
                if self.day_plan_undo.is_none() {
                    self.day_plan_undo = receipt;
                }
                self.day_plan_loaded = true;
                self.day_plan_error = None;
            }
            Err(()) => self.day_plan_error = Some(DAY_PLAN_UNREADABLE.into()),
        }
        cx.notify();
    }

    /// A quiet text action beside the day plan's messages.
    fn day_plan_text_action(
        id: &'static str,
        label: &'static str,
        color: Hsla,
        hover: Hsla,
        min_height: f32,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .debug_selector(move || format!("desktop-{id}"))
            .flex_shrink_0()
            .min_h(px(min_height))
            .flex()
            .items_center()
            .rounded(px(4.0))
            .font_family(theme::UI_FONT_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(theme::APP_UI_TEXT_SIZE_PX))
            .text_color(color)
            .hover(move |el| el.text_color(hover))
            .cursor_pointer()
            .tab_index(0)
            .role(Role::Button)
            .aria_label(label)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|el| el.border_color(theme::persimmon_400()))
            .child(label)
    }

    /// The day plan's recovery above the calendar: the error with Dismiss
    /// and "Refresh saved tasks and calendar" while no review is open,
    /// "Saving day plan…" while busy, and "Retry day-plan recovery" while
    /// the saved plan is unread.
    fn render_day_plan_recovery(&self, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let busy = self.day_plan_busy();
        let reviewing = self.day_plan_proposal.is_some();
        let mut rows = Vec::new();
        if let Some(error) = self.day_plan_error.clone().filter(|_| !reviewing) {
            rows.push(
                div()
                    .id("desktop-day-plan-error")
                    .debug_selector(|| "desktop-day-plan-error".to_string())
                    .role(Role::Alert)
                    .aria_label(error.clone())
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(theme::lychee_400().opacity(0.2))
                    .bg(theme::lychee_500().opacity(0.1))
                    .px_3()
                    .py_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(theme::CODE_FONT_FAMILY)
                            .text_size(px(13.0))
                            .text_color(theme::lychee_200())
                            .child(error),
                    )
                    .child(
                        Self::day_plan_text_action(
                            "day-plan-dismiss",
                            DAY_PLAN_DISMISS_LABEL,
                            theme::lychee_200(),
                            theme::lychee_100(),
                            theme::CONTROL_XS_PX,
                        )
                        .on_click(cx.listener(
                            |this, _event, _window, cx| {
                                this.day_plan_error = None;
                                cx.notify();
                            },
                        )),
                    )
                    .into_any_element(),
            );
            if !busy {
                rows.push(
                    div()
                        .flex()
                        .child(
                            Self::day_plan_text_action(
                                "day-plan-refresh",
                                DAY_PLAN_REFRESH_LABEL,
                                theme::persimmon_300(),
                                theme::persimmon_200(),
                                theme::CONTROL_PX,
                            )
                            .px_2()
                            .on_click(cx.listener(
                                |this, _event, _window, cx| {
                                    this.refresh_day_plan_sources(cx);
                                },
                            )),
                        )
                        .into_any_element(),
                );
            }
        }
        if busy {
            rows.push(
                div()
                    .id("desktop-day-plan-saving")
                    .debug_selector(|| "desktop-day-plan-saving".to_string())
                    .role(Role::Status)
                    .aria_label(DAY_PLAN_SAVING)
                    .font_family(theme::CODE_FONT_FAMILY)
                    .text_size(px(13.0))
                    .text_color(theme::rambutan_400())
                    .child(DAY_PLAN_SAVING)
                    .into_any_element(),
            );
        }
        if !self.day_plan_loaded && !busy {
            rows.push(
                div()
                    .flex()
                    .child(
                        Self::day_plan_text_action(
                            "day-plan-retry",
                            DAY_PLAN_RETRY_LABEL,
                            theme::persimmon_300(),
                            theme::persimmon_200(),
                            theme::CONTROL_XS_PX,
                        )
                        .on_click(cx.listener(
                            |this, _event, _window, cx| {
                                this.retry_day_plan_recovery(cx);
                            },
                        )),
                    )
                    .into_any_element(),
            );
        }
        rows
    }

    /// The proposed focus blocks to review, with Cancel and Apply plan.
    fn render_day_plan_review(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        self.day_plan_proposal.as_ref().map(|proposal| {
            let rows = proposal
                .blocks
                .iter()
                .map(|block| {
                    let start = local_datetime_from_ms(block.start_at_ms)
                        .map_or_else(String::new, |time| {
                            time.format(crate::clock_format::pattern()).to_string()
                        });
                    let end = local_datetime_from_ms(block.end_at_ms)
                        .map_or_else(String::new, |time| {
                            time.format(crate::clock_format::pattern()).to_string()
                        });
                    div()
                        .flex()
                        .gap_3()
                        .px_2()
                        .py_1()
                        .text_size(px(12.0))
                        .child(
                            div()
                                .w(px(105.0))
                                .text_color(theme::persimmon_300())
                                .child(format!("{start} to {end}")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_color(theme::rambutan_200())
                                .child(block.task_title.clone()),
                        )
                        .into_any_element()
                })
                .collect::<Vec<_>>();
            div()
                .rounded(px(12.0))
                .border_1()
                .border_color(theme::persimmon_400().opacity(0.25))
                .bg(theme::persimmon_500().opacity(0.08))
                .p_4()
                .flex()
                .flex_col()
                .gap_2()
                // Web shows the error inside the open review.
                .when_some(self.day_plan_error.clone(), |card, error| {
                    card.child(
                        div()
                            .id("desktop-day-plan-review-error")
                            .debug_selector(|| "desktop-day-plan-review-error".to_string())
                            .role(Role::Alert)
                            .aria_label(error.clone())
                            .font_family(theme::CODE_FONT_FAMILY)
                            .text_size(px(13.0))
                            .text_color(theme::lychee_200())
                            .child(error),
                    )
                })
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::rambutan_100())
                        .child(format!("Review {} focus block(s)", proposal.blocks.len())),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme::rambutan_400())
                        .child("Using saved working hours and existing calendar commitments."),
                )
                .children(rows)
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            web_button(
                                "cancel-day-plan",
                                WebButtonVariant::Ghost,
                                WebButtonSize::Small,
                                ButtonState::Enabled,
                            )
                            .debug_selector(|| "desktop-day-plan-cancel".to_string())
                            .aria_label("Cancel")
                            .child("Cancel")
                            .on_click(cx.listener(
                                |this, _event, _window, cx| {
                                    this.day_plan_proposal = None;
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            web_button(
                                "apply-day-plan",
                                WebButtonVariant::Primary,
                                WebButtonSize::Small,
                                ButtonState::disabled_if(
                                    proposal.blocks.is_empty() || self.day_plan_busy(),
                                ),
                            )
                            .debug_selector(|| "desktop-day-plan-apply".to_string())
                            .aria_label("Apply plan")
                            .child("Apply plan")
                            .on_click(cx.listener(
                                |this, _event, _window, cx| {
                                    this.apply_desktop_day_plan(cx);
                                },
                            )),
                        ),
                )
                .into_any_element()
        })
    }

    /// "Day plan applied." with Keep and Undo, or "Saving…" while busy.
    fn render_day_plan_applied(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        self.day_plan_undo.as_ref()?;
        let busy = self.day_plan_busy();
        Some(
            div()
                .id("desktop-day-plan-applied")
                .debug_selector(|| "desktop-day-plan-applied".to_string())
                .role(Role::Status)
                .aria_label(DAY_PLAN_APPLIED)
                .rounded(px(8.0))
                .border_1()
                .border_color(theme::pandan_400().opacity(0.2))
                .bg(theme::pandan_500().opacity(0.1))
                .px_3()
                .py_2()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .font_family(theme::CODE_FONT_FAMILY)
                .text_size(px(13.0))
                .text_color(theme::pandan_200())
                .child(DAY_PLAN_APPLIED)
                .map(|banner| {
                    if busy {
                        banner.child(
                            div()
                                .font_family(theme::UI_SMALL_FONT_FAMILY)
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(12.0))
                                .text_color(theme::pandan_300().opacity(0.7))
                                .child(DAY_PLAN_SAVING_SHORT),
                        )
                    } else {
                        banner.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    web_button(
                                        "desktop-keep-day-plan",
                                        WebButtonVariant::Ghost,
                                        WebButtonSize::Small,
                                        ButtonState::Enabled,
                                    )
                                    .debug_selector(|| "desktop-day-plan-keep".to_string())
                                    .aria_label("Keep the day plan")
                                    .tooltip(|window, cx| {
                                        bruhs_ui::tooltip::Tooltip::new(
                                            "Keep the blocks and stop offering Undo",
                                        )
                                        .build(window, cx)
                                    })
                                    .text_color(theme::pandan_100())
                                    .child(DAY_PLAN_KEEP_LABEL)
                                    .on_click(cx.listener(
                                        |this, _event, _window, cx| {
                                            this.keep_day_plan(cx);
                                        },
                                    )),
                                )
                                .child(
                                    web_button(
                                        "desktop-undo-day-plan",
                                        WebButtonVariant::Ghost,
                                        WebButtonSize::Small,
                                        ButtonState::Enabled,
                                    )
                                    .debug_selector(|| "desktop-day-plan-undo".to_string())
                                    .aria_label("Undo")
                                    .text_color(theme::pandan_100())
                                    .child("Undo")
                                    .on_click(cx.listener(
                                        |this, _event, _window, cx| {
                                            this.undo_desktop_day_plan(cx);
                                        },
                                    )),
                                ),
                        )
                    }
                })
                .into_any_element(),
        )
    }
}

fn native_day_plan_window(
    date: Date,
) -> Result<bruhs_models::DayPlanWindow, bruhs_models::DayPlanChangeError> {
    let next = date
        .succ()
        .ok_or(bruhs_models::DayPlanChangeError::InvalidWindow)?;
    let at = |date: Date| {
        EpochMs::new(instant_from_wall_clock(
            date.at(Time::MIDNIGHT),
            local_offset_minutes_east,
        ))
        .map(EpochMs::as_f64)
        .map_err(|_| bruhs_models::DayPlanChangeError::InvalidWindow)
    };
    Ok(bruhs_models::DayPlanWindow {
        start_at_ms: at(date)?,
        end_at_ms: at(next)?,
    })
}

/// Events as the shared planners read them, at their UTC instants in the
/// zone `offset_at` describes. Every event is kept: a time in the repeated
/// hour of a fall-back day used to have no single local reading and was
/// dropped from day plans and from slot search.
pub(super) fn planning_calendar_events_in(
    events: Vec<DesktopCalendarEvent>,
    offset_at: impl Fn(i64) -> i32 + Copy,
) -> Vec<bruhs_models::CalendarEvent> {
    events
        .into_iter()
        .map(|event| {
            let (start_ms, end_ms) = event.instants_in(offset_at);
            let read_only = event.is_read_only();
            bruhs_models::CalendarEvent {
                id: event.id,
                title: event.title,
                start_at_ms: EpochMs::saturating_from_i64(start_ms).as_f64(),
                end_at_ms: EpochMs::saturating_from_i64(end_ms).as_f64(),
                all_day: event.all_day,
                color: event.color,
                notes: event.notes,
                created_at: 0,
                updated_at: 0,
                source: if read_only {
                    bruhs_models::EventSource::Google
                } else {
                    bruhs_models::EventSource::Local
                },
                google_event_id: None,
                calendar_id: None,
                attendees: Vec::new(),
                organizer: None,
                location: None,
                conferencing: None,
                recurring_event_id: None,
                html_link: event.provider.and_then(|provider| provider.html_link),
            }
        })
        .collect()
}

#[cfg(test)]
mod clock_tests {
    use super::{native_day_plan_window, Date, EpochMs};
    use bruhs_time::Zone;

    #[test]
    fn native_planning_date_preserves_boundaries_on_dst_transition_dates() {
        const CHILD: &str = "BRUHS_PLANNING_CLOCK_TEST_CHILD";
        let zone = std::env::var(CHILD)
            .ok()
            .or_else(|| cfg!(windows).then(|| String::from("system")));
        if let Some(zone) = zone {
            for (month, day, la_start, la_end) in [
                (3, 8, 1_772_956_800_000_i64, 1_773_039_600_000_i64),
                (11, 1, 1_793_516_400_000_i64, 1_793_606_400_000_i64),
            ] {
                let date = Date::new(2026, month, day).unwrap();
                let window = native_day_plan_window(date).unwrap();
                let (start, end) = if zone == "America/Los_Angeles" {
                    (la_start, la_end)
                } else if zone == "system" {
                    let local = |hour| {
                        Zone::local()
                            .resolve(date.and_hms(hour, 0, 0).unwrap())
                            .single()
                            .unwrap()
                            .as_millis()
                    };
                    (local(9), local(18))
                } else {
                    (
                        bruhs_time::DateTime::new(2026, month, day, 0, 0, 0)
                            .expect("a valid date")
                            .in_zone(&bruhs_time::Zone::UTC)
                            .single()
                            .unwrap()
                            .as_millis(),
                        bruhs_time::DateTime::new(2026, month, day + 1, 0, 0, 0)
                            .expect("a valid date")
                            .in_zone(&bruhs_time::Zone::UTC)
                            .single()
                            .unwrap()
                            .as_millis(),
                    )
                };
                assert_eq!(
                    window.start_at_ms,
                    EpochMs::saturating_from_i64(start).as_f64(),
                    "{zone} {date}"
                );
                assert_eq!(
                    window.end_at_ms,
                    EpochMs::saturating_from_i64(end).as_f64(),
                    "{zone} {date}"
                );
            }
            return;
        }
        // TZ is per child process, never mutated in the parallel test runner.
        let full_name = concat!(
            module_path!(),
            "::native_planning_date_preserves_boundaries_on_dst_transition_dates"
        );
        let (_, name) = full_name.split_once("::").unwrap();
        for zone in ["America/Los_Angeles", "UTC"] {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name, "--nocapture"])
                .env(CHILD, zone)
                .env("TZ", zone)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{zone}: {} {}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            assert!(
                String::from_utf8_lossy(&result.stdout).contains("1 passed; 0 failed"),
                "The timezone child must execute the selected native test."
            );
        }
    }
}
