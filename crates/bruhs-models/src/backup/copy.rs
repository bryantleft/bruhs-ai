//! Every string the Backup section and its routes show. Templates name their
//! values in braces (`{size}`); [`super::fill`] puts the values in.

pub const BACKUP_TITLE: &str = "Backup";
pub const BACKUP_DESCRIPTION: &str =
    "Encrypted archive of threads, bruhs, vault, mail, and meetings.";
pub const MAKE_GROUP: &str = "Make a backup";
pub const RESTORE_GROUP: &str = "Restore";
pub const KEPT_GROUP: &str = "Kept from earlier restores";

// Fields and buttons.
pub const PASSWORD: &str = "Password";
pub const PASSWORD_AGAIN: &str = "Password again";
pub const PASSWORD_HINT: &str = "At least 12 characters. Without it the backup can't be opened.";
pub const MAKE_BACKUP: &str = "Make backup";
pub const CHOOSE_FILE: &str = "Choose backup file";
pub const OPEN_BACKUP: &str = "Open backup";
pub const REPLACE: &str = "Replace my data";
pub const CANCEL: &str = "Cancel";
pub const PUT_BACK: &str = "Put back";
pub const DELETE: &str = "Delete";
pub const KEEP: &str = "Keep";
/// Offered on a kept set whose delete was cut short: its keychain items
/// are gone, so it can't be put back (B Task 8 R3-M2).
pub const DELETE_AGAIN: &str = "Delete it again";

// Options.
pub const KEYCHAIN_OPTION: &str = "Saved logins, keys and app tokens";
pub const AUDIO_OPTION: &str = "Meeting audio";
pub const BROWSERS_OPTION: &str = "Bruh browser sign-ins";
/// Under a switch when there is nothing to add; else its item count or
/// size.
pub const OPTION_NONE: &str = "None yet";
pub const COUNT_ITEM: &str = "item";
pub const COUNT_ITEMS: &str = "items";
pub const OUTSIDE_ROOTS: &str = "Not backed up, outside Bruhs' folders: {list}.";

// Progress.
pub const JOB_COLLECTING: &str = "Reading your data: {done} of {total}";
pub const JOB_KEYCHAIN: &str = "Reading your keychain";
pub const JOB_WRITING: &str = "Writing the backup: {done} of {total}";
pub const JOB_CHECKING: &str = "Checking the backup: {done} of {total}";
pub const JOB_PREPARING: &str = "Preparing your data for this computer";
/// A step this build doesn't know, from a newer server.
pub const JOB_WORKING: &str = "Working: {done} of {total}";
/// While the Settings page reads `GET /api/backup`.
pub const BACKUP_LOADING: &str = "Reading what Bruhs keeps";
pub const CREATED_DESKTOP: &str = "Saved {name}, {size}.";
/// Warnings on a made backup. `{n}` counts owner files and folders left
/// out by name (a folder counts once), `{name}` is a bruh's name.
pub const SKIPPED_NAME: &str = "{n} file or folder with a name a backup can't hold was left out.";
pub const SKIPPED_NAMES: &str =
    "{n} files or folders with names a backup can't hold were left out.";
pub const BROWSER_BUSY: &str = "{name}'s browser was busy, so its sign-ins aren't in this backup.";
pub const BACKUP_STOPPED: &str = "The backup was stopped. Nothing was saved.";
/// `{n}` counts files that changed while they were read; each holds the
/// part that was there when the backup listed it (ruling B Task 6 I2).
pub const CHANGED_FILE: &str =
    "{n} file changed while Bruhs read it, so its copy may be incomplete.";
pub const CHANGED_FILES: &str =
    "{n} files changed while Bruhs read them, so their copies may be incomplete.";
/// `{n}` counts keychain items a catalog names that the keychain doesn't
/// hold (D5).
pub const MISSING_ITEM: &str =
    "{n} keychain item wasn't in your keychain, so it isn't in this backup.";
pub const MISSING_ITEMS: &str =
    "{n} keychain items weren't in your keychain, so they aren't in this backup.";
pub const BRUHS_UNCOUNTED: &str =
    "Bruhs couldn't count your bruhs, so this backup's summary shows none. They are in it.";

// What a backup holds, shown before a restore: a label, then its value.
pub const PREVIEW_MADE_LABEL: &str = "Made";
pub const PREVIEW_MADE: &str = "{date}, {app} app, Bruhs {version}";
/// A backup a newer Bruhs made: this one may drop settings only that one
/// knows when it next saves them.
pub const PREVIEW_NEWER_LABEL: &str = "Newer Bruhs";
pub const PREVIEW_NEWER: &str =
    "This is Bruhs {running}. Settings only the newer one has can be lost. Update Bruhs first to keep them.";
pub const PREVIEW_HOLDS_LABEL: &str = "Holds";
/// Each value is a count with its noun, from the `COUNT_*` pairs.
pub const PREVIEW_COUNTS: &str = "{bruhs}, {entries}, {items}, {files}, {size}";
pub const COUNT_BRUH: &str = "bruh";
pub const COUNT_BRUHS: &str = "bruhs";
pub const COUNT_VAULT_ENTRY: &str = "vault entry";
pub const COUNT_VAULT_ENTRIES: &str = "vault entries";
pub const COUNT_KEYCHAIN_ITEM: &str = "keychain item";
pub const COUNT_KEYCHAIN_ITEMS: &str = "keychain items";
pub const COUNT_FILE: &str = "file";
pub const COUNT_FILES: &str = "files";
pub const PREVIEW_PATHS_LABEL: &str = "Paths";
pub const PREVIEW_REWRITE: &str = "{from} becomes {to}";
/// Folders outside the old home, which a restore leaves where they are.
pub const PREVIEW_OUTSIDE_LABEL: &str = "Not moved";
pub const PREVIEW_MISSING_LABEL: &str = "Not included";
/// A backup made by the old web app holds its browser data, which no
/// app restores any more.
pub const PREVIEW_WEB: &str = "web app browser data";
pub const PREVIEW_NO_KEYCHAIN: &str = "keychain items (vault entries need their values again)";
pub const PREVIEW_NO_AUDIO: &str = "meeting audio";
pub const PREVIEW_NO_BROWSERS: &str = "Bruh browser sign-ins";
pub const PREVIEW_SKIPPED_LINK: &str = "{n} link";
pub const PREVIEW_SKIPPED_LINKS: &str = "{n} links";
pub const PREVIEW_SKIPPED_NAME: &str = "{n} file with a name a backup can't hold";
pub const PREVIEW_SKIPPED_NAMES: &str = "{n} files with names a backup can't hold";
pub const PREVIEW_CHANGED_LABEL: &str = "May be incomplete";
pub const PREVIEW_CHANGED_FILE: &str = "{n} file changed while it was read";
pub const PREVIEW_CHANGED_FILES: &str = "{n} files changed while they were read";

// Restoring.
pub const REPLACE_WARNING: &str =
    "Bruhs restarts to replace this computer's data. Today's data is kept until you delete it.";
pub const STOPPING: &str =
    "Bruhs is stopping to finish the restore. This page reconnects when it's back.";
pub const RESTORED: &str = "Restored. Your bruhs are paused: resume them on their pages.";

// Kept sets and the last backup.
pub const PRE_RESTORE_LINE: &str = "From before the restore on {date}: {size}.";
/// A kept set's row: this title over its size.
pub const PRE_RESTORE_TITLE: &str = "Before the restore on {date}";
pub const DELETE_PRE_RESTORE_CONFIRM: &str = "Delete this copy? It can't be brought back.";
pub const PUT_BACK_CONFIRM: &str = "Put this copy back? Today's data is kept aside.";
pub const LAST_BACKUP_LINE: &str = "Last backup: {date} from the {app} app, {size}.";

// Errors.
pub const PASSWORD_SHORT: &str = "Use at least 12 characters.";
pub const PASSWORD_LONG: &str = "Keep the password under 1 KB.";
pub const PASSWORD_CONTROL: &str = "Passwords can't contain control characters.";
pub const PASSWORD_BLANK: &str = "Use more than spaces in the password.";
pub const PASSWORDS_DIFFER: &str = "The passwords don't match.";
pub const WRONG_PASSWORD: &str = "That password doesn't open this backup, or the file was changed.";
pub const NOT_A_BACKUP: &str = "This isn't a Bruhs backup.";
pub const NEWER_BACKUP: &str =
    "This backup comes from a newer Bruhs. Update Bruhs, then try again.";
pub const UNSAFE_ENTRY: &str = "This backup holds a file Bruhs won't write. Nothing was changed.";
pub const DAMAGED: &str = "This backup is damaged. Nothing was changed.";
/// Two entries a case-insensitive or accent-insensitive volume would give
/// one name (`Notes` and `notes`, or an "é" typed two ways).
pub const NAMES_CLASH: &str =
    "This backup holds two files whose names differ only in case or accents. Nothing was changed.";
pub const ROOTS_OVERLAP: &str =
    "This backup's two data folders overlap on this computer. Nothing was changed.";
pub const NO_SPACE: &str = "There isn't enough free disk space. Free {size} and try again.";
/// More files and folders than a restore takes (B Task 7 I1).
pub const BACKUP_TOO_MANY: &str =
    "This backup would hold more files than a restore can take. Move some files out of Bruhs' folders, then try again.";
/// `keychain.json` over the restore's cap (B Task 7 N1).
pub const KEYCHAIN_TOO_LARGE: &str =
    "Your saved logins and keys are too large for one backup. Leave them out or remove some, then try again.";
pub const FILE_CHANGED: &str = "A file changed while Bruhs was reading it. Try again.";
/// A file in Bruhs' own folders whose name a restore would refuse (B Task 5
/// I2 ruling). Owner files with such names are left out and counted.
pub const DATA_NAME_REFUSED: &str =
    "A file in Bruhs' own folders has a name a backup can't hold, so no backup was made.";
/// A data root whose own path isn't UTF-8 (B Task 5 ruling).
pub const ROOT_NAME_REFUSED: &str =
    "A Bruhs data folder has a name a backup can't hold, so no backup was made.";
/// This build's own release name is one a restore would refuse (final
/// re-review m6): a backup it made would never open.
pub const RELEASE_NAME_REFUSED: &str =
    "This Bruhs build has a release name a backup can't hold, so no backup was made.";
pub const KEYCHAIN_NEEDS_YOU: &str =
    "Your keychain needs you. Allow access on this computer, or leave out saved logins and keys.";
pub const KEYCHAIN_ITEM_REFUSED: &str = "That keychain item isn't one of Bruhs' own.";
pub const KEYCHAIN_READ_FAILED: &str = "Bruhs couldn't read its keychain items. Try again.";
pub const KEYCHAIN_SET_UNREADABLE: &str = "The saved keychain items could not be opened.";
pub const BACKUP_BUSY: &str = "A backup or restore is already running.";
pub const RESTORE_PENDING: &str = "A restore is waiting to finish. Start Bruhs again to finish it.";
pub const RESTORE_CANT_MOVE: &str =
    "Bruhs can't move some of its data. Check the folder's permissions, then restore again.";
pub const RESTORE_CANT_MAP: &str = "Bruhs couldn't fit this backup to this computer's folders.";
pub const NOTHING_TO_PUT_BACK: &str =
    "This set only holds files Bruhs kept aside during a restore that didn't finish. There is nothing to put back.";
pub const PARKED_STAYED: &str =
    "Some files Bruhs kept aside during a restore that didn't finish stayed in the set you put back.";
pub const RESTORE_ROLLED_BACK: &str =
    "The restore couldn't finish, so your data was put back as it was. Nothing was replaced.";
pub const CONFIRM_REPLACE: &str = "Confirm that your data will be replaced.";
pub const RECORDING_FIRST: &str = "Stop the meeting recording first.";
pub const QUIT_DESKTOP_FIRST: &str =
    "Quit the Bruhs desktop app first, or restore from the desktop app.";
pub const SERVICE_TOO_OLD: &str =
    "The background service runs an older Bruhs. Update it in Settings, then restore.";
pub const DESTINATION_EXISTS: &str = "A file with that name is already there.";
pub const DESTINATION_INSIDE: &str = "Save the backup outside Bruhs' own folders.";
pub const DESTINATION_MISSING: &str = "That folder doesn't exist.";
pub const DESTINATION_NAME_LONG: &str = "Use a shorter file name.";
pub const SOURCE_MISSING: &str = "That backup file isn't there anymore.";
pub const OWNER_ONLY_BACKUP: &str = "Open Bruhs from its own address to make or restore a backup.";
pub const UNSUPPORTED_PLATFORM: &str = "Backup runs on macOS and Linux.";
pub const INVALID_REQUEST: &str = "That request isn't one Bruhs understands.";
/// A failure status with no sentence of the server's own to show. `{status}`
/// is the HTTP status (both apps' generic wording).
pub const SERVER_ANSWERED: &str = "The server answered HTTP {status}.";
/// A success whose body isn't what was asked for.
pub const UNREADABLE_REPLY: &str = "The server sent a reply this app could not read.";
pub const GONE: &str = "That backup isn't here anymore.";
/// The restore's applier didn't start (ruling F22 a): nothing was stopped.
pub const RESTORE_NOT_STARTED: &str =
    "Bruhs couldn't start the restore, so nothing was replaced. Try again.";
/// The background service didn't stop (ruling F22 a): the restore was
/// taken back and this server keeps running.
pub const SERVICE_NOT_STOPPED: &str =
    "Bruhs couldn't stop the background service, so nothing was replaced. Try again.";
/// A restore that was called off but couldn't be taken back (B Task 12
/// M2): it stays scheduled.
pub const RESTORE_AT_NEXT_START: &str =
    "Bruhs couldn't finish the restore now. It finishes the next time Bruhs starts.";

// Final review, core
/// `{n}` counts today's keychain items a restore couldn't remove after
/// swapping the data in (final review B-I2). They do no harm: the data
/// kept aside holds them too.
pub const ITEM_STAYED: &str =
    "{n} keychain item from before the restore stayed in your keychain. The data kept aside holds it too.";
pub const ITEMS_STAYED: &str =
    "{n} keychain items from before the restore stayed in your keychain. The data kept aside holds them too.";
/// Today's items seal larger than a put back can read (final review B
/// minor): the restore is dropped before anything moves.
pub const KEEP_ITEMS_TOO_LARGE: &str =
    "Your saved logins and keys are too large to keep aside, so nothing was replaced. Remove some, then restore again.";

// Final review, server
/// `BRUHS_REACTIVE_DB` is a relative path (final review C-I1): whether a
/// server still holds that database can't be told, so no restore starts.
pub const REACTIVE_DB_RELATIVE: &str =
    "BRUHS_REACTIVE_DB is a relative path, so Bruhs can't restore. Set it to a full path, then restore again. Nothing was replaced.";

/// Every constant above, for the copy rule test.
pub const ALL_COPY: &[&str] = &[
    BACKUP_TITLE,
    BACKUP_DESCRIPTION,
    MAKE_GROUP,
    RESTORE_GROUP,
    KEPT_GROUP,
    PASSWORD,
    PASSWORD_AGAIN,
    PASSWORD_HINT,
    MAKE_BACKUP,
    CHOOSE_FILE,
    OPEN_BACKUP,
    REPLACE,
    CANCEL,
    PUT_BACK,
    DELETE,
    KEEP,
    DELETE_AGAIN,
    KEYCHAIN_OPTION,
    AUDIO_OPTION,
    BROWSERS_OPTION,
    OPTION_NONE,
    COUNT_ITEM,
    COUNT_ITEMS,
    OUTSIDE_ROOTS,
    JOB_COLLECTING,
    JOB_KEYCHAIN,
    JOB_WRITING,
    JOB_CHECKING,
    JOB_PREPARING,
    JOB_WORKING,
    BACKUP_LOADING,
    CREATED_DESKTOP,
    SKIPPED_NAME,
    SKIPPED_NAMES,
    BROWSER_BUSY,
    BACKUP_STOPPED,
    CHANGED_FILE,
    CHANGED_FILES,
    MISSING_ITEM,
    MISSING_ITEMS,
    BRUHS_UNCOUNTED,
    PREVIEW_MADE_LABEL,
    PREVIEW_MADE,
    PREVIEW_NEWER_LABEL,
    PREVIEW_NEWER,
    PREVIEW_HOLDS_LABEL,
    PREVIEW_COUNTS,
    COUNT_BRUH,
    COUNT_BRUHS,
    COUNT_VAULT_ENTRY,
    COUNT_VAULT_ENTRIES,
    COUNT_KEYCHAIN_ITEM,
    COUNT_KEYCHAIN_ITEMS,
    COUNT_FILE,
    COUNT_FILES,
    PREVIEW_PATHS_LABEL,
    PREVIEW_REWRITE,
    PREVIEW_OUTSIDE_LABEL,
    PREVIEW_MISSING_LABEL,
    PREVIEW_WEB,
    PREVIEW_NO_KEYCHAIN,
    PREVIEW_NO_AUDIO,
    PREVIEW_NO_BROWSERS,
    PREVIEW_SKIPPED_LINK,
    PREVIEW_SKIPPED_LINKS,
    PREVIEW_SKIPPED_NAME,
    PREVIEW_SKIPPED_NAMES,
    PREVIEW_CHANGED_LABEL,
    PREVIEW_CHANGED_FILE,
    PREVIEW_CHANGED_FILES,
    REPLACE_WARNING,
    STOPPING,
    RESTORED,
    PRE_RESTORE_LINE,
    PRE_RESTORE_TITLE,
    DELETE_PRE_RESTORE_CONFIRM,
    PUT_BACK_CONFIRM,
    LAST_BACKUP_LINE,
    PASSWORD_SHORT,
    PASSWORD_LONG,
    PASSWORD_CONTROL,
    PASSWORD_BLANK,
    PASSWORDS_DIFFER,
    WRONG_PASSWORD,
    NOT_A_BACKUP,
    NEWER_BACKUP,
    UNSAFE_ENTRY,
    DAMAGED,
    NAMES_CLASH,
    ROOTS_OVERLAP,
    NO_SPACE,
    BACKUP_TOO_MANY,
    KEYCHAIN_TOO_LARGE,
    FILE_CHANGED,
    DATA_NAME_REFUSED,
    ROOT_NAME_REFUSED,
    RELEASE_NAME_REFUSED,
    KEYCHAIN_NEEDS_YOU,
    KEYCHAIN_ITEM_REFUSED,
    KEYCHAIN_READ_FAILED,
    KEYCHAIN_SET_UNREADABLE,
    BACKUP_BUSY,
    RESTORE_PENDING,
    RESTORE_CANT_MOVE,
    RESTORE_CANT_MAP,
    RESTORE_ROLLED_BACK,
    NOTHING_TO_PUT_BACK,
    PARKED_STAYED,
    CONFIRM_REPLACE,
    RECORDING_FIRST,
    QUIT_DESKTOP_FIRST,
    SERVICE_TOO_OLD,
    DESTINATION_EXISTS,
    DESTINATION_INSIDE,
    DESTINATION_MISSING,
    DESTINATION_NAME_LONG,
    SOURCE_MISSING,
    OWNER_ONLY_BACKUP,
    UNSUPPORTED_PLATFORM,
    INVALID_REQUEST,
    SERVER_ANSWERED,
    UNREADABLE_REPLY,
    GONE,
    RESTORE_NOT_STARTED,
    SERVICE_NOT_STOPPED,
    RESTORE_AT_NEXT_START,
    // Final review, core
    ITEM_STAYED,
    ITEMS_STAYED,
    KEEP_ITEMS_TOO_LARGE,
    // Final review, server
    REACTIVE_DB_RELATIVE,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_follows_the_rules() {
        for text in ALL_COPY {
            assert!(
                !text.contains(" - ")
                    && !text.contains('—')
                    && !text.contains('–')
                    && !text.contains('·'),
                "{text}"
            );
            assert!(!text.starts_with("- ") && !text.contains('•'), "{text}");
        }
    }

    #[test]
    fn all_copy_lists_every_constant() {
        let declared = include_str!("copy.rs")
            .lines()
            .filter(|line| line.starts_with("pub const ") && line.contains(": &str"))
            .count();
        assert_eq!(ALL_COPY.len(), declared);
    }
}
