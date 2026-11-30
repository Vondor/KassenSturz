// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Backup copies in a folder the user chose, the list of a book's backups,
//! and putting a backup back in place of the book (#806).
//!
//! The automatic backups stay in KassenSturz's own data folder (D-033), on
//! the same disk as the book. A folder the user chooses, e.g. on a USB stick
//! or in a folder a sync app uploads, also gets copies, so a broken disk
//! doesn't take the book and every backup with it. The copies have the
//! backups' names (`backup.rs`), are written as `.part` files and then
//! renamed, so a sync tool never uploads half a copy, and the folder keeps
//! the last few of each book. A folder that is missing or full is reported,
//! never an error that stops a backup in the app's own folder or the book
//! from opening.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use kassensturz_core::Timestamp;
use rusqlite::OpenFlags;

use crate::backup::{
    self, exists, parse_name, parse_older_name, partial_path, stamp_time, stem_of,
};
use crate::book_id::BookId;
use crate::error::StoreError;
use crate::{Book, is_book_file, layout};

/// How long a copy in the chosen folder counts as recent, so no other is
/// made when the book opens again: a day.
const RECENT_SECONDS: i64 = 24 * 60 * 60;

/// One backup of a book, as [`backups_of`] lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupFile {
    /// Where it is.
    pub path: PathBuf,
    /// When it was made, from its name.
    pub made: Timestamp,
}

/// The backups of the book with the identity `id` in `folder`, newest
/// first: the files whose names the automatic backups get, with the book's
/// tag in them (`docs/BOOK_FORMAT.md`, D-806). Other files, the backups of
/// other books, even of books with the same name, the older backups without
/// a tag ([`older_backups_of`]) and unfinished `.part` files are left out.
///
/// # Errors
///
/// [`StoreError::Io`] if the folder can't be read, with
/// [`ErrorKind::NotFound`] if it isn't there.
pub fn backups_of(id: &BookId, folder: &Path) -> Result<Vec<BackupFile>, StoreError> {
    let tag = id.tag();
    let mut found: Vec<(Timestamp, u32, PathBuf)> =
        fs::read_dir(crate::backup::listing_dir(folder))?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let (stamp, number) = parse_name(&name, &tag)?;
                let made = stamp_time(stamp)?;
                // A folder or a link with a backup's name isn't one.
                let is_file = entry.file_type().ok()?.is_file();
                is_file.then(|| (made, number, entry.path()))
            })
            .collect();
    found.sort_by_key(|entry| std::cmp::Reverse((entry.0, entry.1)));
    Ok(found
        .into_iter()
        .map(|(made, _, path)| BackupFile { path, made })
        .collect())
}

/// The older backups of a book called like the one at `book` in `folder`,
/// newest first: files named `<name> <time>.ksz` from before books had an
/// identity (layout 34, D-806), and the one made just before that update.
/// Nothing tells whose they are, since a name isn't an identity, so they are
/// never taken for the open book's own: the list to restore from shows them
/// apart and the user chooses one on purpose. They are never removed.
///
/// # Errors
///
/// [`StoreError::Io`] if the folder can't be read, with
/// [`ErrorKind::NotFound`] if it isn't there.
pub fn older_backups_of(book: &Path, folder: &Path) -> Result<Vec<BackupFile>, StoreError> {
    let stem = stem_of(book)?;
    let mut found: Vec<(Timestamp, u32, PathBuf)> =
        fs::read_dir(crate::backup::listing_dir(folder))?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let (stamp, number) = parse_older_name(&name, stem)?;
                let made = stamp_time(stamp)?;
                let is_file = entry.file_type().ok()?.is_file();
                is_file.then(|| (made, number, entry.path()))
            })
            .collect();
    found.sort_by_key(|entry| std::cmp::Reverse((entry.0, entry.1)));
    Ok(found
        .into_iter()
        .map(|(made, _, path)| BackupFile { path, made })
        .collect())
}

/// The identity of the book file at `book`, read without opening it as a
/// book: `None` if it has none (a layout before 34) or can't be read.
#[must_use]
pub fn book_id_of_file(book: &Path) -> Option<BookId> {
    let book = std::path::absolute(book).ok()?;
    if !fs::metadata(&book).ok()?.is_file() || !is_book_file(&book).ok()? {
        return None;
    }
    let conn = crate::lockless::open_read_only(
        &book,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    crate::harden(&conn).ok()?;
    BookId::try_read(&conn)
}

/// The newest backup of the book at `book` in `folder` that this KassenSturz
/// can open, or `None` if there is none or the folder can't be read. It
/// is what the page for a book made by a newer KassenSturz offers: the copy
/// the newer version saved before it updated the book (B-285), found by the
/// book's identity, which a newer layout keeps. A backup this version can't
/// open (a newer layout, a damaged file) is passed over.
pub fn newest_usable_backup(book: &Path, folder: &Path) -> Option<BackupFile> {
    // A damaged file often can't tell who it is: then the backups made
    // under the book's file name are the ones to look at (B-334).
    let mut candidates = match book_id_of_file(book) {
        Some(id) => backups_of(&id, folder).ok()?,
        None => Vec::new(),
    };
    candidates.extend(older_backups_of(book, folder).ok()?);
    if candidates.is_empty() {
        candidates = backups_named_like(book, folder);
    }
    candidates.sort_by_key(|backup| std::cmp::Reverse(backup.made));
    candidates
        .into_iter()
        .find(|backup| check_backup(&backup.path).is_ok())
}

/// The backups in `folder` made under the file name of `book` with any
/// identity tag, newest first. For a damaged book that can't say which one
/// it is (B-334); the checks of a restore still refuse another book's.
fn backups_named_like(book: &Path, folder: &Path) -> Vec<BackupFile> {
    let Ok(stem) = stem_of(book) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<(Timestamp, u32, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let (stamp, number) = crate::backup::parse_any_tagged_name(&name, stem)?;
            let made = stamp_time(stamp)?;
            let is_file = entry.file_type().ok()?.is_file();
            is_file.then(|| (made, number, entry.path()))
        })
        .collect();
    found.sort_by_key(|entry| std::cmp::Reverse((entry.0, entry.1)));
    found
        .into_iter()
        .map(|(made, _, path)| BackupFile { path, made })
        .collect()
}

/// What [`Book::keep_copy`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeptCopy {
    /// It put a new copy there.
    Made(BackupFile),
    /// The folder has a copy of the book from the last day already.
    Recent(BackupFile),
}

/// Why a copy couldn't be kept in the chosen folder, for the plain words
/// the Settings page shows (D-034).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyProblem {
    /// The folder isn't there, or isn't a folder: e.g. a stick that isn't
    /// plugged in, or a folder that was renamed.
    Missing,
    /// The disk is full.
    Full,
    /// The folder can't be written to.
    ReadOnly,
    /// It is KassenSturz's own backup folder.
    SameFolder,
    /// Anything else.
    Other,
}

impl CopyProblem {
    /// What `error`, from [`Book::keep_copy`], says about the folder.
    #[must_use]
    pub fn of(error: &StoreError) -> Self {
        use rusqlite::ErrorCode;
        match error {
            StoreError::Io(kind) => match kind {
                ErrorKind::NotFound | ErrorKind::NotADirectory => Self::Missing,
                ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::FileTooLarge => {
                    Self::Full
                }
                ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => Self::ReadOnly,
                ErrorKind::InvalidInput => Self::SameFolder,
                _ => Self::Other,
            },
            // SQLite writes the new copy (VACUUM INTO).
            StoreError::Database(database) => match database.0.sqlite_error_code() {
                Some(ErrorCode::DiskFull) => Self::Full,
                Some(ErrorCode::ReadOnly | ErrorCode::PermissionDenied) => Self::ReadOnly,
                Some(ErrorCode::CannotOpen) => Self::Missing,
                _ => Self::Other,
            },
            _ => Self::Other,
        }
    }
}

impl Book {
    /// Makes a backup of this book, which is at `book`, in `folder` now, as
    /// before an update (D-033), e.g. before a backup is put in its place.
    /// Returns where it is.
    ///
    /// # Errors
    ///
    /// [`StoreError::Io`] if the folder can't be made or written to.
    pub fn back_up_now(&self, book: &Path, folder: &Path) -> Result<PathBuf, StoreError> {
        backup::back_up(&self.conn, book, folder, self.book_id().as_ref())
    }

    /// Makes a backup of this book, which is at `book`, in `folder`, the
    /// app's own backup folder, when the newest one there is older than
    /// thirty days or there is none, so a month-old state of the book can
    /// still be found (B-255, attack B7 of the security review). Called
    /// when the book is opened. Returns the new backup, or `None` when a
    /// recent one is there. The folder keeps the last ten and the oldest
    /// backup of each of the last twelve months before this one.
    ///
    /// A backup dated in the future, e.g. after the clock was put back,
    /// doesn't count as recent.
    ///
    /// # Errors
    ///
    /// [`StoreError::Io`] if the folder can't be made or written to.
    pub fn keep_monthly_backup(
        &self,
        book: &Path,
        folder: &Path,
    ) -> Result<Option<BackupFile>, StoreError> {
        let now = Timestamp::now();
        let id = self.book_id().ok_or(StoreError::NotABook)?;
        let recent = match backups_of(&id, folder) {
            Ok(found) => found.into_iter().any(|backup| {
                backup.made <= now
                    && now.as_second() - backup.made.as_second() < backup::MONTHLY_SECONDS
            }),
            Err(StoreError::Io(ErrorKind::NotFound)) => false,
            Err(error) => return Err(error),
        };
        if recent {
            return Ok(None);
        }
        let path = backup::back_up(&self.conn, book, folder, Some(&id))?;
        Ok(Some(BackupFile { path, made: now }))
    }

    /// Keeps a copy of this book, which is at `book`, in `copies`, the
    /// folder the user chose, and removes that book's oldest copies there
    /// beyond the last `keep` (#806). If `backups`, the app's own backup
    /// folder, has a backup that `copies` lacks and that is newer than
    /// every copy there, that backup is copied. Then, if no copy there is
    /// from the last day, also that one just copied, a new one of the book
    /// as it is now is made in the same call (D-805), so an old backup never
    /// stands in for today's state. The folder is never made: a missing one
    /// is a stick that isn't plugged in.
    ///
    /// Returns the copy of the book as it is now when one was made, else
    /// the copied backup, else the recent copy that was there. If the
    /// backup was copied but the new copy can't be written, the error is
    /// returned: the copied backup stays, and *Try again* makes the new one.
    ///
    /// # Errors
    ///
    /// [`StoreError::Io`] if `copies` isn't there ([`ErrorKind::NotFound`]),
    /// isn't a folder ([`ErrorKind::NotADirectory`]), is the app's own
    /// backup folder ([`ErrorKind::InvalidInput`]), or can't be written to,
    /// e.g. [`ErrorKind::StorageFull`] or
    /// [`ErrorKind::ReadOnlyFilesystem`]. Nothing else is changed then.
    pub fn keep_copy(
        &self,
        book: &Path,
        backups: &Path,
        copies: &Path,
        keep: usize,
    ) -> Result<KeptCopy, StoreError> {
        let copies = std::path::absolute(copies)?;
        if !fs::metadata(&copies)?.is_dir() {
            return Err(StoreError::Io(ErrorKind::NotADirectory));
        }
        if same_folder(&copies, backups) {
            return Err(StoreError::Io(ErrorKind::InvalidInput));
        }
        let id = self.book_id().ok_or(StoreError::NotABook)?;
        let tag = id.tag();
        let present = backups_of(&id, &copies)?;
        let mut newest_copy = present.first().cloned();
        let newest_backup = backups_of(&id, backups)
            .ok()
            .and_then(|found| found.into_iter().next());
        let mut copied = None;
        if let Some(local) = newest_backup
            && newest_copy
                .as_ref()
                .is_none_or(|copy| local.made > copy.made)
        {
            let name = local
                .path
                .file_name()
                .ok_or(StoreError::Io(ErrorKind::InvalidFilename))?;
            if !exists(&copies.join(name))? {
                let path = copy_file(&local.path, &copies, &tag, keep)?;
                let file = BackupFile {
                    path,
                    made: local.made,
                };
                newest_copy = Some(file.clone());
                copied = Some(file);
            }
        }
        // Copying an older backup keeps that state, but doesn't stand in
        // for the book as it is now (D-805): without a copy from the last
        // day, one is made in the same call.
        let now = Timestamp::now();
        if let Some(copy) = newest_copy
            && copy.made <= now
            && now.as_second() - copy.made.as_second() < RECENT_SECONDS
        {
            return Ok(match copied {
                Some(file) => KeptCopy::Made(file),
                None => KeptCopy::Recent(copy),
            });
        }
        let path = backup::write_backup(&self.conn, book, &copies, keep, Some(&id))?;
        Ok(KeptCopy::Made(BackupFile { path, made: now }))
    }
}

/// Whether `a` and `b` are the same folder; `false` when either can't be
/// told, e.g. the app's own folder has no backups yet.
fn same_folder(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Copies the finished backup `from` into `folder` under its own name,
/// written as a `.part` file first, then removes the oldest copies of the
/// book with the tag `tag` there beyond the last `keep`. Returns the copy's path.
fn copy_file(from: &Path, folder: &Path, tag: &str, keep: usize) -> Result<PathBuf, StoreError> {
    let name = from
        .file_name()
        .ok_or(StoreError::Io(ErrorKind::InvalidFilename))?;
    let path = folder.join(name);
    let partial = partial_path(&path);
    // Claimed first, so no other copy writes there at the same time;
    // readable only by the user, like the backup (B-414).
    crate::private::create_new(&partial)?;
    let copied = copy_and_sync(from, &partial).and_then(|()| {
        // A copy is never put in place of a file that is there.
        if exists(&path)? {
            return Err(StoreError::Io(ErrorKind::AlreadyExists));
        }
        fs::rename(&partial, &path).map_err(StoreError::from)
    });
    if let Err(error) = copied {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    backup::prune(folder, tag, &path, keep);
    Ok(path)
}

/// Opens an existing copy of an older backup for updating its layout and
/// identity, hardened before anything in the file is read (B-245).
fn open_for_adopt(path: &Path) -> Result<rusqlite::Connection, StoreError> {
    let conn = rusqlite::Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    crate::harden(&conn)?;
    Ok(conn)
}

/// Brings the book at `path`, a copy of a backup from before books had an
/// identity, to the current layout with the identity `id` in place of the
/// one the update would make up (B-333). The copy is the user's own; the
/// backup it was made from stays as it was.
fn adopt_identity(path: &Path, id: &BookId) -> Result<(), StoreError> {
    let mut conn = open_for_adopt(path)?;
    let version: i32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    // The checks opening a book makes, before anything in the file runs.
    layout::check_schema(&conn, &layout::MIGRATIONS, layout::FIRST_VERSION, version)
        .map_err(|_| StoreError::NotABook)?;
    layout::migrate(&mut conn, version)?;
    conn.execute(
        "UPDATE book_identity SET book_id = ?1 WHERE id = 1",
        [id.to_bytes().as_slice()],
    )?;
    drop(conn);
    // Windows syncs only files opened for writing.
    OpenOptions::new().write(true).open(path)?.sync_all()?;
    Ok(())
}

/// Copies the file `from` into the file `to`, which the caller has made,
/// and makes sure the copy is on the disk.
///
/// Only the bytes are copied, never the permissions: a backup the user made
/// read-only must still restore, and a read-only copy could not be opened
/// for writing or synced (#1113).
fn copy_and_sync(from: &Path, to: &Path) -> Result<(), StoreError> {
    let mut source = File::open(from)?;
    // Windows syncs only files opened for writing.
    let mut target = OpenOptions::new().write(true).truncate(true).open(to)?;
    io::copy(&mut source, &mut target)?;
    target.sync_all()?;
    Ok(())
}

/// A backup made ready to be put in place of a book (#806): checked, and
/// copied next to the book as `<book>.restore.part`. Made while the book is
/// still open, so making a backup of the book afterwards can't remove the
/// one being restored. [`PreparedRestore::put_in_place`] then renames the
/// copy over the book, once the book is closed, so the book is either the
/// old one or the whole backup, never half of it. Dropped without that, the
/// copy is removed and the book stays as it is.
#[derive(Debug)]
pub struct PreparedRestore {
    partial: PathBuf,
    book: PathBuf,
}

impl PreparedRestore {
    /// Checks the backup at `backup` and copies it next to the book at
    /// `book`. The backup must be a KassenSturz book (D-037) in a layout
    /// this KassenSturz opens, and SQLite's quick check must find nothing
    /// wrong. The backup itself is left as it is.
    ///
    /// # Errors
    ///
    /// - [`StoreError::NotABook`] if `backup` isn't a book or fails the
    ///   check, or is a backup of another book, one with another identity
    ///   than `id`;
    /// - [`StoreError::UnsupportedLayout`] or
    ///   [`StoreError::DevelopmentLayout`] if this KassenSturz can't open
    ///   its layout;
    /// - [`StoreError::Io`] if it can't be read or copied.
    ///
    /// The book isn't changed in any of these cases.
    pub fn new(backup: &Path, book: &Path, id: &BookId) -> Result<Self, StoreError> {
        let backup = std::path::absolute(backup)?;
        let book = std::path::absolute(book)?;
        // A backup of another book never replaces this one (D-806). One
        // from before books had an identity has none to compare: it comes
        // from the list of older backups, which the user picks from on
        // purpose.
        let found = check_backup(&backup)?;
        if found.as_ref().is_some_and(|found| found != id) {
            return Err(StoreError::NotABook);
        }
        let mut partial = book.as_os_str().to_owned();
        partial.push(".restore.part");
        let partial = PathBuf::from(partial);
        // Only a restore that was cut short leaves this name behind.
        match fs::remove_file(&partial) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        // Readable only by the user while the backup is copied (B-414).
        crate::private::create_new(&partial)?;
        let prepared = Self { partial, book };
        copy_and_sync(&backup, &prepared.partial)?;
        // The restored book keeps the book's own permissions, e.g. readable
        // only by the user, whatever the backup file's were (#1113).
        if let Ok(metadata) = fs::metadata(&prepared.book)
            && !metadata.permissions().readonly()
        {
            fs::set_permissions(&prepared.partial, metadata.permissions())?;
        }
        if found.is_none() {
            // The copy is the book's own from now on: it keeps the book's
            // identity, or every backup tied to it, the one made just
            // before this restore among them, would no longer be the
            // book's (B-333).
            if let Err(error) = adopt_identity(&prepared.partial, id) {
                let _ = fs::remove_file(&prepared.partial);
                return Err(error);
            }
        }
        Ok(prepared)
    }

    /// Puts the backup in place of the book, which must be closed by now.
    ///
    /// # Errors
    ///
    /// [`StoreError::Io`] if the rename fails; the book is unchanged then.
    pub fn put_in_place(self) -> Result<(), StoreError> {
        fs::rename(&self.partial, &self.book)?;
        sync_folder(&self.book);
        Ok(())
    }
}

impl Drop for PreparedRestore {
    fn drop(&mut self) {
        // Gone already after a rename.
        let _ = fs::remove_file(&self.partial);
    }
}
/// Checks that `backup` is a book this KassenSturz can open, reading it
/// only.
fn check_backup(backup: &Path) -> Result<Option<BookId>, StoreError> {
    let backup = std::path::absolute(backup)?;
    if !fs::metadata(&backup)?.is_file() || !is_book_file(&backup)? {
        return Err(StoreError::NotABook);
    }
    // A backup that opens only to a damage message must never replace the
    // book it was made to protect, so it faces the checks of opening: the
    // file itself, its layout's tables and guards (B-245, B-417), its
    // references, its balances, its conversions (B-298) and its currencies'
    // totals (B-269, B-416).
    let damaged = |error: StoreError| match crate::integrity::damaged_if_malformed(error) {
        StoreError::Corrupt(_) => StoreError::NotABook,
        other => other,
    };
    // Where the folder refuses file locks this reads a private copy
    // (Q-570, D-776).
    let conn = crate::lockless::open_read_only(
        &backup,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(damaged)?;
    crate::harden(&conn)?;
    crate::integrity::check_file(&conn).map_err(damaged)?;
    let version: i32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        known if (layout::FIRST_VERSION..=layout::VERSION).contains(&known) => {}
        found if (layout::FIRST_DEVELOPMENT_VERSION..layout::FIRST_VERSION).contains(&found) => {
            return Err(StoreError::DevelopmentLayout { found });
        }
        found => return Err(StoreError::UnsupportedLayout { found }),
    }
    layout::check_schema(&conn, &layout::MIGRATIONS, layout::FIRST_VERSION, version)
        .map_err(damaged)?;
    crate::integrity::check_references(&conn).map_err(damaged)?;
    crate::integrity::check_balances(&conn).map_err(damaged)?;
    crate::integrity::check_conversions(&conn).map_err(damaged)?;
    crate::integrity::check_totals(&conn).map_err(damaged)?;
    Ok(BookId::try_read(&conn))
}

/// Makes sure the rename of the file at `path` is on the disk, where the
/// system offers that for folders. Errors are ignored: the file itself is
/// synced, and Windows can't open folders this way.
fn sync_folder(path: &Path) {
    if cfg!(unix)
        && let Some(folder) = path.parent()
        && let Ok(folder) = File::open(folder)
    {
        let _ = folder.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use kassensturz_core::{Account, AccountId, AccountKind, CurrencyCode};
    use rusqlite::Connection;

    use super::*;
    use crate::Computer;
    use crate::test_folder::TempFolder;

    fn computer(folder: &TempFolder) -> Computer {
        Computer {
            name: "Laptop".into(),
            backup_folder: folder.join("Backups"),
        }
    }

    /// A made-up book at `Household.ksz` with one account called `name`.
    fn book_with(folder: &TempFolder, name: &str) -> (Book, PathBuf) {
        let path = folder.join("Household.ksz");
        let mut book = Book::create(&path, &computer(folder)).expect("book made");
        add_account(&mut book, name);
        (book, path)
    }

    fn add_account(book: &mut Book, name: &str) {
        let eur = CurrencyCode::new("EUR").expect("a currency code");
        book.use_currency(eur).expect("currency used");
        book.add_account(&Account {
            id: AccountId::generate(),
            name: name.into(),
            kind: AccountKind::Asset,
            currency: eur,
            account_type: None,
            closed: false,
            parent: None,
            number: None,
            notes: None,
            institution: None,
        })
        .expect("account added");
    }

    fn account_names(book: &Book) -> Vec<String> {
        let mut names: Vec<String> = book
            .accounts(true)
            .expect("accounts")
            .into_iter()
            .map(|account| account.name)
            .collect();
        names.sort();
        names
    }

    /// RVS1 B5, #1488: the folder the Qt dialog gives on Windows has forward
    /// slashes (`C:/RVS1/Backups`); its copies are listed all the same.
    #[test]
    fn a_folder_written_with_forward_slashes_is_listed() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Checking");
        let backups = computer(&folder).backup_folder;
        let made = book.back_up_now(&path, &backups).expect("backed up");
        let id = book.book_id().expect("an identity");
        let slashed = PathBuf::from(backups.to_string_lossy().replace('\\', "/"));
        let found = backups_of(&id, &slashed).expect("listed");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path.file_name(), made.file_name());
    }

    /// B-285: the page for a book made by a newer KassenSturz offers the
    /// newest backup this version can open, not a newer one's or a damaged one.
    #[test]
    fn the_newest_usable_backup_passes_over_ones_this_version_cannot_open() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Checking");
        let backups = computer(&folder).backup_folder;
        assert_eq!(newest_usable_backup(&path, &backups), None, "no folder");
        let usable = book.back_up_now(&path, &backups).expect("backed up");
        // A newer one, made by a newer layout: a copy with a higher version.
        let tag = book.book_id().expect("an identity").tag();
        let newer = backups.join(format!("Household [{tag}] 2099-01-01 00-00-00 UTC.ksz"));
        fs::copy(&usable, &newer).expect("copied");
        Connection::open(&newer)
            .expect("opened")
            .pragma_update(None, "user_version", crate::layout::VERSION + 1)
            .expect("version set");
        // And a damaged one, newer still.
        fs::write(
            backups.join(format!("Household [{tag}] 2100-01-01 00-00-00 UTC.ksz")),
            "damaged",
        )
        .expect("written");
        let found = newest_usable_backup(&path, &backups).expect("one is usable");
        assert_eq!(found.path, usable);
    }

    /// B-328, #1080, D-806: two books with the same file name share nothing.
    #[test]
    fn two_books_with_the_same_name_keep_their_backups_apart() {
        let (folder_a, folder_b) = (TempFolder::new(), TempFolder::new());
        let (book_a, path_a) = book_with(&folder_a, "Alpha Checking");
        let (book_b, path_b) = book_with(&folder_b, "Beta Checking");
        assert_eq!(path_a.file_name(), path_b.file_name());
        // One backup folder, as the app has.
        let backups = computer(&folder_a).backup_folder;
        let (id_a, id_b) = (
            book_a.book_id().expect("an identity"),
            book_b.book_id().expect("an identity"),
        );
        assert_ne!(id_a, id_b);

        // The monthly backup: A's recent one doesn't stand in for B's.
        let first_a = book_a
            .keep_monthly_backup(&path_a, &backups)
            .expect("backed up")
            .expect("A got one");
        let first_b = book_b
            .keep_monthly_backup(&path_b, &backups)
            .expect("backed up")
            .expect("B got its own, not skipped for A's");
        assert_ne!(first_a.path, first_b.path);
        assert_eq!(backups_of(&id_a, &backups).expect("listed").len(), 1);
        assert_eq!(backups_of(&id_b, &backups).expect("listed").len(), 1);

        // Copies in a chosen folder: A's copy is no copy of B.
        let stick = folder_a.join("Stick");
        fs::create_dir(&stick).expect("folder made");
        let copy_a = book_a
            .keep_copy(&path_a, &backups, &stick, 5)
            .expect("copy kept");
        assert!(matches!(copy_a, KeptCopy::Made(_)), "{copy_a:?}");
        let copy_b = book_b
            .keep_copy(&path_b, &backups, &stick, 5)
            .expect("copy kept");
        assert!(
            matches!(copy_b, KeptCopy::Made(_)),
            "B isn't Recent for A's copy: {copy_b:?}"
        );
        assert_eq!(backups_of(&id_a, &stick).expect("listed").len(), 1);
        assert_eq!(backups_of(&id_b, &stick).expect("listed").len(), 1);

        // Pruning: many backups of B never remove A's.
        for _ in 0..(backup::KEEP + 3) {
            book_b.back_up_now(&path_b, &backups).expect("backed up");
        }
        assert_eq!(
            backups_of(&id_b, &backups).expect("listed").len(),
            backup::KEEP
        );
        assert!(first_a.path.exists(), "A's backup was pruned for B's");
        assert_eq!(backups_of(&id_a, &backups).expect("listed").len(), 1);

        // Restoring: B's list never holds A's backup, and A's backup is
        // refused for B even if asked for by name.
        let listed_b = backups_of(&id_b, &backups).expect("listed");
        assert!(listed_b.iter().all(|file| file.path != first_a.path));
        drop((book_a, book_b));
        assert!(matches!(
            PreparedRestore::new(&first_a.path, &path_b, &id_b),
            Err(StoreError::NotABook)
        ));
        assert!(!folder_b.join("Household.ksz.restore.part").exists());
        // Its own backup is fine.
        PreparedRestore::new(&listed_b[0].path, &path_b, &id_b).expect("B's own backup");
    }

    /// D-806: a book that is moved or renamed keeps its backups, and a copy
    /// of the file, being the same book, shares them.
    #[test]
    fn a_renamed_book_keeps_its_backups() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Giro");
        let backups = computer(&folder).backup_folder;
        let id = book.book_id().expect("an identity");
        let made = book.back_up_now(&path, &backups).expect("backed up");
        drop(book);
        let renamed = folder.join("Giro 2027.ksz");
        fs::rename(&path, &renamed).expect("renamed");
        let book = Book::open(&renamed, &computer(&folder)).expect("opens");
        assert_eq!(book.book_id(), Some(id.clone()), "the identity stays");
        let found = backups_of(&id, &backups).expect("listed");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path, made);
        // New backups carry the new name, the same tag, and are one series.
        let newer = book.back_up_now(&renamed, &backups).expect("backed up");
        let name = newer.file_name().and_then(|n| n.to_str()).expect("a name");
        assert!(
            name.starts_with(&format!("Giro 2027 [{}] ", id.tag())),
            "{name}"
        );
        assert_eq!(backups_of(&id, &backups).expect("listed").len(), 2);
    }

    /// D-806: a backup of a book from before layout 34 has no tag. It is
    /// never taken for the open book's own, stays on disk, and a restore from
    /// it is possible because it has no other identity to clash with.
    #[test]
    fn an_older_backup_is_listed_apart_and_never_removed() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Giro");
        let backups = computer(&folder).backup_folder;
        fs::create_dir_all(&backups).expect("folder made");
        let older = backups.join("Household 2026-09-01 09-00-00 UTC.ksz");
        // A real book in the old layout would have no `book_identity`: make
        // a copy and drop it.
        let any = book.back_up_now(&path, &backups).expect("backed up");
        fs::copy(&any, &older).expect("copied");
        Connection::open(&older)
            .and_then(|conn| {
                conn.execute_batch(&crate::layout::undo_layout_38())?;
                conn.execute_batch("DROP INDEX transaction_tags_by_rule; ALTER TABLE transaction_tags DROP COLUMN rule_id; ALTER TABLE transaction_tags DROP COLUMN by_rule; ALTER TABLE changed_transaction_tags DROP COLUMN rule_id; ALTER TABLE changed_transaction_tags DROP COLUMN by_rule; DROP TABLE rule_tags; DROP TABLE changed_rule_tags; DROP TABLE removed_transaction_tags; DROP TABLE changed_removed_transaction_tags; DROP TABLE parked_ai_rule_marks; DROP TABLE book_identity; PRAGMA user_version = 33;")
            })
            .expect("made old");
        fs::remove_file(&any).expect("removed");
        let id = book.book_id().expect("an identity");
        assert!(backups_of(&id, &backups).expect("listed").is_empty());
        let listed = older_backups_of(&path, &backups).expect("listed");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].path, older);
        // Many own backups later, it is still there.
        for _ in 0..(backup::KEEP + 3) {
            book.back_up_now(&path, &backups).expect("backed up");
        }
        assert!(older.exists());
        drop(book);
        // It has no identity to clash with, so the user can restore it.
        PreparedRestore::new(&older, &path, &id).expect("an older backup restores");
    }

    #[test]
    fn opening_makes_a_backup_once_the_newest_is_a_month_old() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Checking");
        let backups = computer(&folder).backup_folder;
        // None yet: one is made, and the folder with it.
        let first = book
            .keep_monthly_backup(&path, &backups)
            .expect("backed up")
            .expect("a backup made");
        assert_eq!(first.path.parent(), Some(backups.as_path()));
        // Recent now: none is added.
        assert_eq!(
            book.keep_monthly_backup(&path, &backups).expect("checked"),
            None
        );
        assert_eq!(names_in(&backups).len(), 1);
        // A backup 31 days old only: a new one is made.
        fs::remove_file(&first.path).expect("removed");
        let old = Timestamp::from_second(Timestamp::now().as_second() - 31 * 24 * 60 * 60)
            .expect("a time")
            .strftime("%Y-%m-%d %H-%M-%S UTC")
            .to_string();
        fs::write(backups.join(format!("Household {old}.ksz")), "made up").expect("written");
        assert!(
            book.keep_monthly_backup(&path, &backups)
                .expect("backed up")
                .is_some()
        );
        assert_eq!(names_in(&backups).len(), 2);
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("folder read")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .into_string()
                    .expect("UTF-8")
            })
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_copy_is_made_once_a_day_and_opens_as_the_book() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Giro");
        let stick = folder.join("Stick");
        fs::create_dir(&stick).expect("folder made");

        let first = book
            .keep_copy(&path, &computer(&folder).backup_folder, &stick, 5)
            .expect("copy kept");
        let KeptCopy::Made(made) = first else {
            panic!("no copy made: {first:?}");
        };
        assert_eq!(made.path.parent(), Some(stick.as_path()));
        // No `.part` is left, and the app's own folder wasn't made for it.
        assert_eq!(names_in(&stick).len(), 1);
        assert!(!computer(&folder).backup_folder.exists());

        // Opened again the same day: the copy is recent, none is added.
        let again = book
            .keep_copy(&path, &computer(&folder).backup_folder, &stick, 5)
            .expect("copy kept");
        assert!(matches!(&again, KeptCopy::Recent(file) if file.path == made.path));
        assert_eq!(names_in(&stick).len(), 1);

        drop(book);
        let other = TempFolder::new();
        let copy = Book::open(&made.path, &computer(&other)).expect("the copy opens");
        assert_eq!(account_names(&copy), ["Giro"]);
    }

    #[test]
    fn a_copy_older_than_a_day_is_followed_by_a_new_one_and_only_keep_are_left() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Giro");
        let stick = folder.join("Stick");
        fs::create_dir(&stick).expect("folder made");
        // Made-up older copies of this book, and files that must stay.
        let tag = book.book_id().expect("an identity").tag();
        for day in 1..=4 {
            fs::write(
                stick.join(format!("Household [{tag}] 2026-10-0{day} 09-00-00 UTC.ksz")),
                "made up",
            )
            .expect("written");
        }
        // Another book with the same name, and a copy from before books had
        // an identity, stay too (D-806).
        let others = [
            "Garden [ffffffffffff] 2026-10-01 09-00-00 UTC.ksz",
            "Household [ffffffffffff] 2026-10-01 09-00-00 UTC.ksz",
            "Household 2026-10-01 09-00-00 UTC.ksz",
            "Household.ksz",
            "Notes.txt",
        ];
        for name in others {
            fs::write(stick.join(name), "made up").expect("written");
        }

        let kept = book
            .keep_copy(&path, &computer(&folder).backup_folder, &stick, 3)
            .expect("copy kept");
        let KeptCopy::Made(made) = kept else {
            panic!("no copy made: {kept:?}");
        };
        let mut expected: Vec<String> = [
            format!("Household [{tag}] 2026-10-03 09-00-00 UTC.ksz"),
            format!("Household [{tag}] 2026-10-04 09-00-00 UTC.ksz"),
            made.path
                .file_name()
                .and_then(|name| name.to_str())
                .expect("name")
                .to_owned(),
        ]
        .into_iter()
        .chain(others.map(String::from))
        .collect();
        expected.sort();
        assert_eq!(names_in(&stick), expected);
    }

    #[test]
    fn a_backup_the_folder_lacks_is_copied_there() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Giro");
        let backups = computer(&folder).backup_folder;
        let local = book.back_up_now(&path, &backups).expect("backed up");
        let stick = folder.join("Stick");
        fs::create_dir(&stick).expect("folder made");

        let kept = book
            .keep_copy(&path, &backups, &stick, 5)
            .expect("copy kept");
        let KeptCopy::Made(made) = kept else {
            panic!("no copy made: {kept:?}");
        };
        // The same file under the same name.
        assert_eq!(made.path.file_name(), local.file_name());
        assert_eq!(
            fs::read(&made.path).expect("copy read"),
            fs::read(&local).expect("backup read")
        );
        assert_eq!(names_in(&stick).len(), 1);
        // It is recent now, so nothing more is added.
        let again = book
            .keep_copy(&path, &backups, &stick, 5)
            .expect("copy kept");
        assert!(matches!(again, KeptCopy::Recent(_)));
        assert_eq!(names_in(&stick).len(), 1);
    }

    /// A file name for a backup of `Household.ksz` made `days` ago.
    fn backup_name_days_ago(book: &Book, days: i64) -> String {
        let made =
            Timestamp::from_second(Timestamp::now().as_second() - days * 86_400).expect("a time");
        let tag = book.book_id().expect("an identity").tag();
        format!(
            "Household [{tag}] {}.ksz",
            made.strftime("%Y-%m-%d %H-%M-%S UTC")
        )
    }

    /// A real backup of the book, renamed as if made `days` ago.
    fn old_backup(book: &Book, path: &Path, backups: &Path, days: i64) -> String {
        let made = book.back_up_now(path, backups).expect("backed up");
        let name = backup_name_days_ago(book, days);
        fs::rename(&made, backups.join(&name)).expect("renamed");
        name
    }

    /// The copy in `made` holds the book as it is now.
    fn holds_now(made: &BackupFile) {
        let copy = Book::open(&made.path, &computer(&TempFolder::new())).expect("the copy opens");
        assert_eq!(account_names(&copy), ["Giro", "Savings"]);
    }

    #[test]
    fn an_old_backup_copied_to_an_empty_folder_is_joined_by_a_copy_of_today() {
        // #1081, D-805: a backup from 20 days ago lacks what was added
        // since, so copying it alone would leave only the old state there.
        let folder = TempFolder::new();
        let (mut book, path) = book_with(&folder, "Giro");
        let backups = computer(&folder).backup_folder;
        let old = old_backup(&book, &path, &backups, 20);
        add_account(&mut book, "Savings");
        let stick = folder.join("Stick");
        fs::create_dir(&stick).expect("folder made");

        let kept = book
            .keep_copy(&path, &backups, &stick, 5)
            .expect("copy kept");
        let KeptCopy::Made(made) = kept else {
            panic!("no copy made: {kept:?}");
        };
        holds_now(&made);
        let names = names_in(&stick);
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(names.contains(&old), "the old backup is kept there too");
        // Both are there now: nothing more until the next day.
        let again = book
            .keep_copy(&path, &backups, &stick, 5)
            .expect("copy kept");
        assert!(matches!(&again, KeptCopy::Recent(file) if file.path == made.path));
        assert_eq!(names_in(&stick).len(), 2);
    }

    #[test]
    fn a_copy_older_than_the_backup_both_over_a_day_old_gets_the_backup_and_today() {
        let folder = TempFolder::new();
        let (mut book, path) = book_with(&folder, "Giro");
        let backups = computer(&folder).backup_folder;
        let old = old_backup(&book, &path, &backups, 20);
        add_account(&mut book, "Savings");
        let stick = folder.join("Stick");
        fs::create_dir(&stick).expect("folder made");
        let older = backup_name_days_ago(&book, 30);
        fs::write(stick.join(&older), "made up").expect("written");

        let kept = book
            .keep_copy(&path, &backups, &stick, 5)
            .expect("copy kept");
        let KeptCopy::Made(made) = kept else {
            panic!("no copy made: {kept:?}");
        };
        holds_now(&made);
        let names = names_in(&stick);
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(names.contains(&old) && names.contains(&older));
    }

    #[test]
    fn a_missing_or_wrong_folder_is_reported_and_nothing_is_written() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Giro");
        let backups = computer(&folder).backup_folder;
        let stick = folder.join("Stick");

        let missing = book.keep_copy(&path, &backups, &stick, 5);
        assert!(
            matches!(missing, Err(StoreError::Io(ErrorKind::NotFound))),
            "{missing:?}"
        );
        // A stick that isn't plugged in: its folder is never made.
        assert!(!stick.exists());

        fs::write(&stick, "a file").expect("written");
        let not_folder = book.keep_copy(&path, &backups, &stick, 5);
        assert!(
            matches!(not_folder, Err(StoreError::Io(ErrorKind::NotADirectory))),
            "{not_folder:?}"
        );

        book.back_up_now(&path, &backups).expect("backed up");
        let same = book.keep_copy(&path, &backups, &backups, 5);
        assert!(
            matches!(same, Err(StoreError::Io(ErrorKind::InvalidInput))),
            "{same:?}"
        );
        assert_eq!(names_in(&backups).len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cant_be_written_leaves_no_part_file() {
        use std::os::unix::fs::PermissionsExt;
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Giro");
        let stick = folder.join("Stick");
        fs::create_dir(&stick).expect("folder made");
        fs::set_permissions(&stick, fs::Permissions::from_mode(0o555)).expect("read-only");
        // Root can write anyway; the check means nothing then.
        if OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(stick.join("probe"))
            .is_ok()
        {
            return;
        }
        let refused = book.keep_copy(&path, &computer(&folder).backup_folder, &stick, 5);
        assert!(matches!(refused, Err(StoreError::Io(_))), "{refused:?}");
        fs::set_permissions(&stick, fs::Permissions::from_mode(0o755)).expect("writable");
        assert!(names_in(&stick).is_empty());
    }

    #[test]
    fn backups_are_listed_newest_first_and_other_files_are_left_out() {
        let folder = TempFolder::new();
        let id = BookId::from_bytes(&[
            0xa1, 0xb2, 0xc3, 0xd4, 0xe5, 0xf6, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        ])
        .expect("an ID");
        for name in [
            "Household [a1b2c3d4e5f6] 2026-10-01 09-00-00 UTC.ksz",
            "Household [a1b2c3d4e5f6] 2026-10-03 09-00-00 UTC.ksz",
            "Household [a1b2c3d4e5f6] 2026-10-03 09-00-00 UTC 2.ksz",
            // The same book, renamed since.
            "Giro [a1b2c3d4e5f6] 2026-10-06 09-00-00 UTC.ksz",
            "Household [a1b2c3d4e5f6] 2026-10-02 09-00-00 UTC.ksz.part",
            "Garden [a1b2c3d4e5f6] 2026-10-04 09-00-00 UTC.ksz.part",
            // Another book with the same name, and an older backup without
            // a tag: neither is listed as this book's (D-806).
            "Household [ffffffffffff] 2026-10-07 09-00-00 UTC.ksz",
            "Household 2026-10-08 09-00-00 UTC.ksz",
            "Household.ksz",
        ] {
            fs::write(folder.join(name), "made up").expect("written");
        }
        fs::create_dir(folder.join("Household [a1b2c3d4e5f6] 2026-10-05 09-00-00 UTC.ksz"))
            .expect("made");

        let listed: Vec<String> = backups_of(&id, folder.path())
            .expect("listed")
            .into_iter()
            .map(|file| {
                file.path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .expect("name")
                    .to_owned()
            })
            .collect();
        assert_eq!(
            listed,
            [
                "Giro [a1b2c3d4e5f6] 2026-10-06 09-00-00 UTC.ksz",
                "Household [a1b2c3d4e5f6] 2026-10-03 09-00-00 UTC 2.ksz",
                "Household [a1b2c3d4e5f6] 2026-10-03 09-00-00 UTC.ksz",
                "Household [a1b2c3d4e5f6] 2026-10-01 09-00-00 UTC.ksz",
            ]
        );
        // The older ones, apart, for the user to choose from on purpose.
        let older: Vec<String> = older_backups_of(Path::new("/books/Household.ksz"), folder.path())
            .expect("listed")
            .into_iter()
            .map(|file| {
                file.path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .expect("name")
                    .to_owned()
            })
            .collect();
        assert_eq!(older, ["Household 2026-10-08 09-00-00 UTC.ksz"]);
        let missing = backups_of(&id, &folder.join("gone"));
        assert!(matches!(missing, Err(StoreError::Io(ErrorKind::NotFound))));
    }

    #[test]
    fn a_backup_is_put_in_place_of_the_closed_book() {
        let folder = TempFolder::new();
        let (mut book, path) = book_with(&folder, "Giro");
        let backups = computer(&folder).backup_folder;
        let backup = book.back_up_now(&path, &backups).expect("backed up");
        add_account(&mut book, "Savings");

        // Made ready while the book is open; then the book is backed up as
        // it is now, often enough that the backup restored is pruned.
        let id = book.book_id().expect("an identity");
        let prepared = PreparedRestore::new(&backup, &path, &id).expect("made ready");
        for _ in 0..backup::KEEP {
            book.back_up_now(&path, &backups).expect("backed up");
        }
        assert!(!backup.exists());
        drop(book);
        prepared.put_in_place().expect("put in place");

        let restored = Book::open(&path, &computer(&folder)).expect("book opens");
        assert_eq!(account_names(&restored), ["Giro"]);
        // No `.part` is left next to the book, and the book as it was
        // before is the newest backup.
        assert!(!folder.join("Household.ksz.restore.part").exists());
        let newest = backups_of(&id, &backups).expect("listed");
        let before = Book::open(&newest[0].path, &computer(&TempFolder::new())).expect("opens");
        assert_eq!(account_names(&before), ["Giro", "Savings"]);
    }

    /// Sets or clears the read-only mark of the file at `path`.
    fn set_read_only(path: &Path, read_only: bool) {
        let mut permissions = fs::metadata(path).expect("metadata").permissions();
        permissions.set_readonly(read_only);
        fs::set_permissions(path, permissions).expect("permissions set");
    }

    /// #1113: a backup the user made read-only restores, and the restored
    /// book is not read-only. Both kinds: one with the book's identity, and
    /// an older one without, whose copy is opened for writing to take it.
    #[test]
    fn a_read_only_backup_restores_to_a_writable_book() {
        let folder = TempFolder::new();
        let (mut book, path) = book_with(&folder, "Giro");
        let backups = computer(&folder).backup_folder;
        let backup = book.back_up_now(&path, &backups).expect("backed up");
        let older = backups.join("Household 2026-09-01 09-00-00 UTC.ksz");
        fs::copy(&backup, &older).expect("copied");
        Connection::open(&older)
            .and_then(|conn| {
                conn.execute_batch(&crate::layout::undo_layout_38())?;
                conn.execute_batch("DROP INDEX transaction_tags_by_rule; ALTER TABLE transaction_tags DROP COLUMN rule_id; ALTER TABLE transaction_tags DROP COLUMN by_rule; ALTER TABLE changed_transaction_tags DROP COLUMN rule_id; ALTER TABLE changed_transaction_tags DROP COLUMN by_rule; DROP TABLE rule_tags; DROP TABLE changed_rule_tags; DROP TABLE removed_transaction_tags; DROP TABLE changed_removed_transaction_tags; DROP TABLE parked_ai_rule_marks; DROP TABLE book_identity; PRAGMA user_version = 33;")
            })
            .expect("made old");
        add_account(&mut book, "Savings");
        let id = book.book_id().expect("an identity");
        drop(book);

        for from in [&backup, &older] {
            set_read_only(from, true);
            let prepared = PreparedRestore::new(from, &path, &id).expect("made ready");
            prepared.put_in_place().expect("put in place");
            assert!(
                !fs::metadata(&path)
                    .expect("metadata")
                    .permissions()
                    .readonly(),
                "{from:?}"
            );
            let mut restored = Book::open(&path, &computer(&folder)).expect("book opens");
            assert_eq!(account_names(&restored), ["Giro"]);
            add_account(&mut restored, "Savings");
            drop(restored);
            // The backup is left as the user made it.
            assert!(
                fs::metadata(from)
                    .expect("metadata")
                    .permissions()
                    .readonly()
            );
            // So the folder can be removed on every system.
            set_read_only(from, false);
        }
    }

    #[test]
    fn a_restore_given_up_leaves_the_book_and_no_part_file() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Giro");
        let backup = book
            .back_up_now(&path, &computer(&folder).backup_folder)
            .expect("backed up");
        let id = book.book_id().expect("an identity");
        drop(book);
        let before = fs::read(&path).expect("book read");
        let prepared = PreparedRestore::new(&backup, &path, &id).expect("made ready");
        assert!(folder.join("Household.ksz.restore.part").exists());
        drop(prepared);
        assert!(!folder.join("Household.ksz.restore.part").exists());
        assert_eq!(fs::read(&path).expect("book read"), before);
    }

    #[test]
    fn a_backup_that_isnt_a_usable_book_changes_nothing() {
        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Giro");
        let id = book.book_id().expect("an identity");
        drop(book);
        let before = fs::read(&path).expect("book read");

        let not_a_book = folder.join("Household 2026-10-01 09-00-00 UTC.ksz");
        fs::write(&not_a_book, "made up").expect("written");
        assert!(matches!(
            PreparedRestore::new(&not_a_book, &path, &id),
            Err(StoreError::NotABook)
        ));

        // A book from a newer KassenSturz.
        let newer = folder.join("Household 2026-10-02 09-00-00 UTC.ksz");
        fs::copy(&path, &newer).expect("copied");
        Connection::open(&newer)
            .and_then(|conn| conn.pragma_update(None, "user_version", layout::VERSION + 1))
            .expect("version set");
        assert!(matches!(
            PreparedRestore::new(&newer, &path, &id),
            Err(StoreError::UnsupportedLayout { .. })
        ));

        assert!(matches!(
            PreparedRestore::new(&folder.join("gone.ksz"), &path, &id),
            Err(StoreError::Io(ErrorKind::NotFound))
        ));
        assert_eq!(fs::read(&path).expect("book read"), before);
        assert!(!folder.join("Household.ksz.restore.part").exists());
    }

    /// A new book, its backups, the backup folder, a kept copy of a backup
    /// and a restored book are readable only by the user, whatever the
    /// umask lets other files be (B-414). A backup folder an older version
    /// made open to everyone is closed at the next backup.
    #[cfg(unix)]
    #[test]
    fn a_book_and_its_backups_are_the_users_alone() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| {
            fs::metadata(path)
                .expect("metadata read")
                .permissions()
                .mode()
                & 0o777
        };
        let folder = TempFolder::new();
        let backups = computer(&folder).backup_folder;
        fs::create_dir_all(&backups).expect("folder made");
        fs::set_permissions(&backups, fs::Permissions::from_mode(0o755)).expect("opened");
        let (book, path) = book_with(&folder, "Giro");
        assert_eq!(mode(&path), 0o600, "the new book");

        let backup = book.back_up_now(&path, &backups).expect("backed up");
        assert_eq!(mode(&backup), 0o600, "the backup");
        assert_eq!(mode(&backups), 0o700, "the backup folder");

        let stick = folder.join("Stick");
        fs::create_dir(&stick).expect("folder made");
        let copy = copy_file(
            &backup,
            &stick,
            &book.book_id().expect("an identity").tag(),
            3,
        )
        .expect("copied");
        assert_eq!(mode(&copy), 0o600, "the kept copy");

        let id = book.book_id().expect("an identity");
        drop(book);
        PreparedRestore::new(&backup, &path, &id)
            .expect("made ready")
            .put_in_place()
            .expect("restored");
        assert_eq!(mode(&path), 0o600, "the restored book");
    }

    /// A backup that another program changed would open only to a damage
    /// message, so it never replaces the book (B-298): one with an extra
    /// trigger (B-245, B-417) and one whose amounts add up past the limit
    /// every change keeps (B-269, B-416).
    #[test]
    fn a_backup_changed_by_another_program_is_refused() {
        let folder = TempFolder::new();
        let path = folder.join("Household.ksz");
        let mut book = Book::create(&path, &computer(&folder)).expect("book made");
        book.use_currency(crate::tests::EUR).expect("currency used");
        let giro = crate::tests::account(&mut book, "Giro", AccountKind::Asset, crate::tests::EUR);
        let savings =
            crate::tests::account(&mut book, "Savings", AccountKind::Asset, crate::tests::EUR);
        for day in 1..=4 {
            let parts = [
                (giro, crate::tests::eur(-10_000)),
                (savings, crate::tests::eur(10_000)),
            ];
            book.add_transaction(&crate::tests::transaction(
                crate::tests::date(2026, 4, day),
                "Own transfer",
                &parts,
            ))
            .expect("added");
        }
        let id = book.book_id().expect("an identity");
        let backups = computer(&folder).backup_folder;
        let planted = book.back_up_now(&path, &backups).expect("backed up");
        let renamed = |name: &str| {
            let to = backups.join(name);
            fs::rename(&planted, &to).expect("renamed");
            to
        };
        let planted = renamed("Household 2026-10-01 09-00-00 UTC.ksz");
        Connection::open(&planted)
            .and_then(|conn| {
                conn.execute_batch(
                    "CREATE TRIGGER planted AFTER INSERT ON splits BEGIN SELECT 1; END;",
                )
            })
            .expect("trigger planted");
        let huge = book.back_up_now(&path, &backups).expect("backed up");
        drop(book);
        let huge_named = backups.join("Household 2026-10-02 09-00-00 UTC.ksz");
        fs::rename(&huge, &huge_named).expect("renamed");
        // 8 parts of 10^18 add up to 8·10^18 without their signs.
        let changed = Connection::open(&huge_named)
            .and_then(|conn| {
                conn.execute("UPDATE splits SET amount = amount * 100000000000000", [])
            })
            .expect("changed");
        assert_eq!(changed, 8);
        let before = fs::read(&path).expect("book read");

        for backup in [&planted, &huge_named] {
            let refused = PreparedRestore::new(backup, &path, &id);
            assert!(
                matches!(refused, Err(StoreError::NotABook)),
                "{}: {:?}",
                backup.display(),
                refused.err()
            );
        }
        assert_eq!(fs::read(&path).expect("book read"), before);
        assert!(!folder.join("Household.ksz.restore.part").exists());
    }

    /// #1403, B-245: backup open paths harden SQLite (`trusted_schema = OFF`,
    /// `defensive = ON`), never create missing files, and block views that use
    /// virtual tables before reading an untrusted book's identity.
    #[test]
    fn backup_open_paths_harden_sqlite_and_never_create_missing_files() {
        use rusqlite::config::DbConfig;

        let folder = TempFolder::new();
        let (book, path) = book_with(&folder, "Giro");
        let backups = computer(&folder).backup_folder;
        let backup = book.back_up_now(&path, &backups).expect("backed up");
        drop(book);

        // `open_for_adopt` hardens the connection and never creates a file.
        let missing = folder.join("missing.ksz");
        assert!(open_for_adopt(&missing).is_err());
        assert!(!missing.exists(), "open_for_adopt must not create a file");

        let conn = open_for_adopt(&backup).expect("opened for adopt");
        assert!(
            !conn
                .db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA)
                .expect("db_config"),
            "trusted_schema must be off"
        );
        assert!(
            conn.db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE)
                .expect("db_config"),
            "defensive mode must be on"
        );
        drop(conn);

        // A hostile book replacing `book_identity` with a view backed by an
        // eponymous virtual table (`pragma_database_list`) returns a fake ID
        // without hardening, and is refused once hardened.
        let hostile = folder.join("Hostile.ksz");
        fs::copy(&backup, &hostile).expect("copied");
        Connection::open(&hostile)
            .and_then(|conn| {
                conn.execute_batch(
                    "DROP TABLE book_identity;
                     CREATE VIEW book_identity AS
                       SELECT 1 AS id, zeroblob(16) AS book_id FROM pragma_database_list LIMIT 1;",
                )
            })
            .expect("hostile view planted");
        assert_eq!(
            book_id_of_file(&hostile),
            None,
            "trusted_schema=OFF must block virtual tables in views"
        );
        assert!(matches!(check_backup(&hostile), Err(StoreError::NotABook)));
    }
}
