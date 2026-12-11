//! Read projections for browsing/searching without copying conversation history.
use super::InboxConversation;
use super::InboxSource;
use serde::{Deserialize, Serialize};

// Uses the same mounted-row budget as the web task list. The diagnostic native
// inbox fixture exercises 100/1,000/10,000 records; see the performance goal report.
pub const INBOX_PAGE_SIZE: usize = 100;
// Both inbox surfaces display one truncated mono line, at most 1,024px wide.
// 160 scalars cover that line at their 11–14px font sizes; search keeps full text.
const PREVIEW_CHARS: usize = 160;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxFilter {
    #[default]
    Inbox,
    Unread,
    Snoozed,
    Archived,
    All,
}

impl InboxFilter {
    pub const ALL: [Self; 5] = [
        Self::Inbox,
        Self::Unread,
        Self::Snoozed,
        Self::Archived,
        Self::All,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Inbox => "Inbox",
            Self::Unread => "Unread",
            Self::Snoozed => "Snoozed",
            Self::Archived => "Archived",
            Self::All => "All",
        }
    }

    pub const fn empty_message(self) -> &'static str {
        match self {
            Self::Inbox => "Your inbox is clear.",
            Self::Unread => "No unread conversations.",
            Self::Snoozed => "No snoozed conversations.",
            Self::Archived => "No archived conversations.",
            Self::All => "No conversations yet.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InboxCard {
    pub id: String,
    pub source: InboxSource,
    pub subject: String,
    pub sender: String,
    pub preview: String,
    pub unread: bool,
    pub important: bool,
    /// A reply draft is saved in the conversation.
    pub has_draft: bool,
    pub message_at_ms: i64,
}

impl From<&InboxConversation> for InboxCard {
    fn from(conversation: &InboxConversation) -> Self {
        let last_message = conversation.last_message();
        Self {
            id: conversation.id.clone(),
            source: conversation.source,
            subject: conversation.subject.clone(),
            sender: conversation
                .participants
                .first()
                .map_or("Unknown", |person| person.display_name.as_str())
                .to_owned(),
            preview: preview(last_message.map_or("Draft only", |message| message.body.as_str())),
            unread: conversation.unread,
            important: conversation.labels.iter().any(|label| label == "important"),
            has_draft: !conversation.draft_body().is_empty(),
            message_at_ms: last_message
                .map_or(conversation.created_at_ms, |message| message.sent_at_ms),
        }
    }
}

/// The first `PREVIEW_CHARS` characters on one line, in one allocation.
fn preview(body: &str) -> String {
    let end = body
        .char_indices()
        .nth(PREVIEW_CHARS)
        .map_or(body.len(), |(index, _)| index);
    body[..end].replace('\n', " ")
}

/// Whether `lower` is `original.to_lowercase()`, without allocating for
/// ASCII text.
fn lowercases_to(original: &str, lower: &str) -> bool {
    if original.is_ascii() {
        // An ASCII original lowercases byte for byte, and `lower` holds no
        // uppercase ASCII, so ignoring ASCII case compares exactly.
        original.as_bytes().eq_ignore_ascii_case(lower.as_bytes())
    } else {
        original.to_lowercase() == lower
    }
}

/// Where a conversation came from: its source and, when the source has
/// several, which account. The Inbox sidebar lists one row per account.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InboxAccount {
    pub source: InboxSource,
    /// The account's own name, such as an address; empty when the source
    /// did not give one.
    pub label: String,
}

impl InboxAccount {
    pub fn of(conversation: &InboxConversation) -> Self {
        Self {
            source: conversation.source,
            label: conversation.account_label.trim().to_owned(),
        }
    }

    /// The account's name, or "<source> account" when it has none: the
    /// bare source would read as the app's own control of that name (the
    /// top bar's Email button, say).
    pub fn name(&self) -> std::borrow::Cow<'_, str> {
        if self.label.is_empty() {
            format!("{} account", self.source.label()).into()
        } else {
            self.label.as_str().into()
        }
    }
}

/// An account with how many of its conversations are unread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboxAccountRow {
    pub account: InboxAccount,
    pub unread: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InboxCounts {
    pub open: usize,
    pub unread: usize,
    pub needs_reply: usize,
    pub snoozed: usize,
}

#[derive(PartialEq, Eq)]
struct Entry {
    card: InboxCard,
    account: InboxAccount,
    fields: Vec<String>,
    archived: bool,
    snoozed_until: Option<i64>,
    needs_reply: bool,
    updated_at: i64,
}

#[derive(PartialEq, Eq)]
pub struct InboxDirectory(Vec<Entry>);

/// The text a conversation is searched by: subject, each participant's
/// name and address, then every message.
fn search_sources(conversation: &InboxConversation) -> impl Iterator<Item = &str> {
    std::iter::once(conversation.subject.as_str())
        .chain(
            conversation
                .participants
                .iter()
                .flat_map(|person| [person.display_name.as_str(), person.address.as_str()]),
        )
        .chain(
            conversation
                .messages
                .iter()
                .map(|message| message.body.as_str()),
        )
}

impl InboxDirectory {
    pub fn new(conversations: &[InboxConversation]) -> Self {
        Self::build(conversations, |_| None)
    }

    /// The directory of `conversations` as they are now, keeping this
    /// directory's lowercased search text for each conversation whose text
    /// still lowercases to it. Cards, triage state and order are always
    /// read afresh, so the result equals [`InboxDirectory::new`].
    pub fn refresh(self, conversations: &[InboxConversation]) -> Self {
        let mut previous: std::collections::HashMap<String, Vec<String>> = self
            .0
            .into_iter()
            .map(|entry| (entry.card.id, entry.fields))
            .collect();
        Self::build(conversations, |conversation| {
            let fields = previous.remove(&conversation.id)?;
            let mut sources = search_sources(conversation);
            let unchanged = fields.iter().all(|field| {
                sources
                    .next()
                    .is_some_and(|source| lowercases_to(source, field))
            }) && sources.next().is_none();
            unchanged.then_some(fields)
        })
    }

    fn build(
        conversations: &[InboxConversation],
        mut reuse: impl FnMut(&InboxConversation) -> Option<Vec<String>>,
    ) -> Self {
        let mut entries = conversations
            .iter()
            .map(|conversation| Entry {
                card: InboxCard::from(conversation),
                account: InboxAccount::of(conversation),
                fields: reuse(conversation).unwrap_or_else(|| {
                    search_sources(conversation)
                        .map(str::to_lowercase)
                        .collect()
                }),
                archived: conversation.archived,
                snoozed_until: conversation.snoozed_until_ms,
                needs_reply: conversation.needs_reply(),
                updated_at: conversation.updated_at_ms,
            })
            .collect::<Vec<_>>();
        entries.sort_unstable_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.card.id.cmp(&b.card.id))
        });
        Self(entries)
    }

    /// Updates one conversation's unread flag in place, keeping its card,
    /// search text and order intact. Returns whether the entry was found.
    pub fn set_unread(&mut self, id: &str, unread: bool) -> bool {
        let Some(entry) = self.0.iter_mut().find(|entry| entry.card.id == id) else {
            return false;
        };
        entry.card.unread = unread;
        true
    }

    /// Conversations in `filter` that match `query`, from `account` alone
    /// when one is given.
    pub fn matching(
        &self,
        query: &str,
        filter: InboxFilter,
        account: Option<&InboxAccount>,
        now: i64,
    ) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        self.0
            .iter()
            .enumerate()
            .filter(|(_, entry)| account.is_none_or(|account| entry.account == *account))
            .filter(|(_, entry)| {
                let in_filter = match filter {
                    InboxFilter::Inbox => {
                        !entry.archived && entry.snoozed_until.is_none_or(|until| until <= now)
                    }
                    InboxFilter::Unread => entry.card.unread && !entry.archived,
                    InboxFilter::Snoozed => entry.snoozed_until.is_some_and(|until| until > now),
                    InboxFilter::Archived => entry.archived,
                    InboxFilter::All => true,
                };
                in_filter
                    && (query.is_empty() || entry.fields.iter().any(|field| field.contains(&query)))
            })
            .map(|(index, _)| index)
            .collect()
    }

    pub fn page(&self, matches: &[usize], page: usize) -> Vec<InboxCard> {
        let start = Self::page_start(matches.len(), page);
        matches
            .iter()
            .skip(start)
            .take(INBOX_PAGE_SIZE)
            .filter_map(|index| self.0.get(*index))
            .map(|entry| entry.card.clone())
            .collect()
    }

    pub fn page_start(total: usize, page: usize) -> usize {
        page.min(total.saturating_sub(1) / INBOX_PAGE_SIZE) * INBOX_PAGE_SIZE
    }

    /// Every account with a conversation, in source order then by name,
    /// with its unread count.
    pub fn accounts(&self) -> Vec<InboxAccountRow> {
        let mut rows: Vec<InboxAccountRow> = Vec::new();
        for entry in &self.0 {
            let unread = usize::from(entry.card.unread && !entry.archived);
            match rows.iter_mut().find(|row| row.account == entry.account) {
                Some(row) => row.unread += unread,
                None => rows.push(InboxAccountRow {
                    account: entry.account.clone(),
                    unread,
                }),
            }
        }
        rows.sort_by(|a, b| {
            let order = |source| InboxSource::ALL.iter().position(|s| *s == source);
            order(a.account.source)
                .cmp(&order(b.account.source))
                .then_with(|| a.account.name().cmp(&b.account.name()))
        });
        rows
    }

    /// Each filter's count, over `account` alone when one is given.
    pub fn counts(&self, account: Option<&InboxAccount>, now: i64) -> InboxCounts {
        let mut counts = InboxCounts::default();
        for entry in self
            .0
            .iter()
            .filter(|entry| account.is_none_or(|account| entry.account == *account))
        {
            let snoozed = entry.snoozed_until.is_some_and(|until| until > now);
            counts.open += usize::from(!entry.archived && !snoozed);
            counts.unread += usize::from(entry.card.unread && !entry.archived);
            counts.needs_reply += usize::from(entry.needs_reply && !entry.archived);
            counts.snoozed += usize::from(snoozed);
        }
        counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InboxMessage;

    #[test]
    fn displayed_message_date_does_not_change_when_a_draft_is_saved() {
        let mut conversation = InboxConversation::new(InboxSource::Email, "Launch", vec![], 10);
        assert_eq!(InboxCard::from(&conversation).message_at_ms, 10);
        conversation.receive(InboxMessage::incoming("Ada", "Original message", 20));
        conversation.upsert_draft("Unsent reply", 40);
        let card = InboxCard::from(&conversation);
        assert_eq!(card.message_at_ms, 20);
        assert_eq!(card.preview, "Original message");
        conversation.send_draft(50);
        assert_eq!(InboxCard::from(&conversation).message_at_ms, 50);
    }

    fn records(count: usize) -> Vec<InboxConversation> {
        (0..count)
            .map(|i| {
                let at = i64::try_from(i).unwrap();
                let mut item =
                    InboxConversation::new(InboxSource::Email, format!("Subject {i}"), vec![], at);
                item.id = format!("conversation-{i:04}");
                item.receive(InboxMessage::incoming(
                    "Person",
                    format!("{}\nDeep CAFÉ 世界 {i}", "🦀".repeat(200)),
                    at,
                ));
                item
            })
            .collect()
    }

    #[test]
    fn a_refresh_equals_a_fresh_directory_after_any_edit() {
        let mut items = records(6);
        let mut directory = InboxDirectory::new(&items);
        let edits: [fn(&mut Vec<InboxConversation>); 10] = [
            // Same length, one character changed: no timestamp or count moves.
            |items| {
                let body = &mut items[0].messages[0].body;
                *body = body.replacen('🦀', "🦞", 1);
            },
            // The same, in ASCII text.
            |items| items[4].subject = items[4].subject.replace("Subject", "Subjekt"),
            // Case only: the lowercased search text stays the same.
            |items| items[1].subject = items[1].subject.to_uppercase(),
            |items| items[2].upsert_draft("Unsent ΟΔΟΣ reply", 7),
            |items| items[2].upsert_draft("Unsent ΟΔΟΣ reply, longer", 8),
            |items| {
                items[3].receive(InboxMessage::incoming("Person", "A new Σ message", 9));
            },
            |items| {
                items[4].participants.push(super::super::InboxParticipant {
                    id: "added".into(),
                    display_name: "Zoë".into(),
                    address: "ZOE@EXAMPLE.COM".into(),
                    person_id: None,
                })
            },
            |items| items[5].mark_read(true),
            |items| {
                items.remove(1);
            },
            |items| items.reverse(),
        ];
        for edit in edits {
            edit(&mut items);
            directory = directory.refresh(&items);
            assert!(directory == InboxDirectory::new(&items));
        }
        // The draft's final sigma lowercases as `str::to_lowercase` does.
        let found = |query: &str| directory.matching(query, InboxFilter::All, None, 10).len();
        assert_eq!(found("οδος reply, longer"), 1);
        assert_eq!(found("οδοσ reply"), 0);
        assert_eq!(found("unsent οδος reply,"), 1);
    }

    #[test]
    fn set_unread_matches_a_fresh_directory() {
        let mut items = records(4);
        let mut directory = InboxDirectory::new(&items);
        items[1].mark_read(true);
        assert!(directory.set_unread(&items[1].id, false));
        assert!(directory == InboxDirectory::new(&items));
        items[1].mark_read(false);
        assert!(directory.set_unread(&items[1].id, true));
        assert!(directory == InboxDirectory::new(&items));
        assert!(!directory.set_unread("missing", false));
    }

    #[test]
    fn previews_keep_160_characters_on_one_line() {
        assert_eq!(preview("a\nb"), "a b");
        let long = format!("{}\n{}", "é".repeat(159), "x".repeat(10));
        let short = preview(&long);
        assert_eq!(short.chars().count(), PREVIEW_CHARS);
        assert!(short.ends_with(' '));
        assert_eq!(preview(""), "");
    }

    #[test]
    fn pages_reach_every_record_and_clamp_after_filters_or_deletion() {
        let directory = InboxDirectory::new(&records(205));
        let matches = directory.matching("", InboxFilter::All, None, 500);
        let all = (0..3)
            .flat_map(|page| directory.page(&matches, page))
            .map(|card| card.id)
            .collect::<Vec<_>>();
        assert_eq!(all.len(), 205);
        assert_eq!(
            all.iter().collect::<std::collections::HashSet<_>>().len(),
            205
        );
        assert_eq!(all[0], "conversation-0204");
        assert_eq!(all[204], "conversation-0000");
        assert_eq!(directory.page(&matches, usize::MAX).len(), 5);
        let narrowed = directory.matching("DEEP café 世界 204", InboxFilter::All, None, 500);
        assert_eq!(
            directory.page(&narrowed, usize::MAX)[0].id,
            "conversation-0204"
        );
        assert!(directory.page(&[], usize::MAX).is_empty());
        assert_eq!(InboxDirectory::page_start(0, usize::MAX), 0);
    }

    #[test]
    fn previews_are_bounded_but_search_keeps_full_message_and_participant_fields() {
        let mut items = records(1);
        items[0].participants.push(super::super::InboxParticipant {
            id: "person".into(),
            display_name: "Renée".into(),
            address: "ADDRESS@EXAMPLE.COM".into(),
            person_id: None,
        });
        let directory = InboxDirectory::new(&items);
        for query in ["renée", "address@example.com", "DEEP café 世界 0"] {
            assert_eq!(directory.matching(query, InboxFilter::All, None, 1), [0]);
        }
        let card = &directory.page(&[0], 0)[0];
        assert_eq!(card.preview.chars().count(), PREVIEW_CHARS);
        assert_eq!(card.sender, "Renée");
        assert!(!card.preview.contains("Deep"));
        assert!(directory
            .matching("Renée Subject", InboxFilter::All, None, 1)
            .is_empty());
    }

    #[test]
    fn counts_and_filter_membership_follow_snooze_deadlines_and_triage() {
        let mut items = records(3);
        items[0].set_archived(true);
        items[1].snooze_until(Some(10));
        items[2].mark_read(true);
        let directory = InboxDirectory::new(&items);
        assert_eq!(
            directory.counts(None, 5),
            InboxCounts {
                open: 1,
                unread: 1,
                needs_reply: 2,
                snoozed: 1
            }
        );
        assert_eq!(directory.counts(None, 10).open, 2);
        for (filter, expected) in [
            (InboxFilter::Inbox, 1),
            (InboxFilter::Unread, 1),
            (InboxFilter::Snoozed, 1),
            (InboxFilter::Archived, 1),
            (InboxFilter::All, 3),
        ] {
            assert_eq!(directory.matching("", filter, None, 5).len(), expected);
        }
    }

    #[test]
    fn each_account_lists_once_with_its_unread_and_narrows_the_list() {
        let conversation = |source, account: &str, unread, at| {
            let mut conversation = InboxConversation::new(source, "Hello", vec![], at);
            conversation.account_label = account.into();
            conversation.unread = unread;
            conversation
        };
        let directory = InboxDirectory::new(&[
            conversation(InboxSource::Slack, "", true, 1),
            conversation(InboxSource::Email, "work@example.com", true, 2),
            conversation(InboxSource::Email, " home@example.com ", false, 3),
            conversation(InboxSource::Email, "work@example.com", true, 4),
        ]);
        let rows = directory.accounts();
        let names: Vec<_> = rows
            .iter()
            .map(|row| (row.account.name().into_owned(), row.unread))
            .collect();
        // Email before Slack, as the sources are ordered; a blank account is
        // named for its source.
        assert_eq!(
            names,
            [
                ("home@example.com".to_string(), 0),
                ("work@example.com".to_string(), 2),
                ("Slack account".to_string(), 1)
            ]
        );
        let work = &rows[1].account;
        assert_eq!(
            directory
                .matching("", InboxFilter::All, Some(work), 0)
                .len(),
            2
        );
        assert_eq!(directory.counts(Some(work), 0).unread, 2);
        assert_eq!(directory.counts(None, 0).unread, 3);
    }
}
