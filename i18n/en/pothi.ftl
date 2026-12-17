# Pothi's English text, the fallback for every other language.

## Window title. $note is the open note's name without `.md`.

window-title = { $note } - Pothi
# The open note has changes that are not saved yet.
window-title-unsaved = *{ $note } - Pothi
# No note is open: the built-in welcome note shows.
welcome-title = Welcome - Pothi

## Header bar buttons (shown as tooltips).

open-folder = Open folder
try-again = Try again

## The folder picker.

choose-folder = Choose a folder of notes

## Dialogs. $note is the note's name without `.md`.

save-failed-title = { $note } couldn't be saved
save-failed-body = { $reason }. Try saving again, or let your changes go?
dont-save = Don't save
changed-title = { $note } changed on disk
changed-body = Another program changed this note after you opened it. Overwrite it with your version, or let your changes go?
overwrite = Overwrite
reload = Reload
deleted-title = { $note } was deleted
deleted-body = This note was deleted or moved on disk after you opened it. Save your version to put it back?
save-again = Save again
cancel = Cancel
scratch-title = Discard the text you typed?
scratch-body = No note is open, so this text can't be saved. Copy it into a note to keep it.
discard = Discard

## Creating, renaming and trashing notes and folders: the header buttons,
## a navigation entry's menu, and the file dialog. $name is the entry's
## name, without `.md` for a note.

new-note = New note
new-folder = New folder
collapse-folders = Collapse all folders
sort-files-by = Sort files by
tree-order-a-to-z = Name, A to Z
tree-order-z-to-a = Name, Z to A
tree-order-newest-first = Changed, newest first
tree-order-oldest-first = Changed, oldest first
sort-files-a-to-z = Sort files by name, A to Z
sort-files-z-to-a = Sort files by name, Z to A
sort-files-newest-first = Sort files by when they changed, newest first
sort-files-oldest-first = Sort files by when they changed, oldest first
file-tree-order-not-saved = The file tree's order could not be saved in the config file. It holds until Pothi closes.
encrypted-vault = Encrypted vault
tree-filter = Filter by name
tree-filter-none = No name holds this.
vault-empty = No notes here yet. The New note button above starts one.
rename = Rename
move-to-trash = Move to trash
open-containing-folder = Open containing folder
copy-full-path = Copy full path
copy-relative-path = Copy relative path
show-in-folder-failed = Couldn't open the containing folder: { $reason }
open-address-failed = Couldn't open the link: { $reason }
link-question-title = Open this link?
link-question-body = It opens outside Pothi, in your browser or mail program.
link-question-site = Site: { $site }
link-question-open = Open
not-a-note-or-folder = it is not a note or a folder
create = Create
name = Name
vault-top = Top of the vault
rename-title = Rename or move { $name }
trash-title = Move { $name } to the trash?
trash-note-body = You can restore it from the trash.
trash-folder-body = Everything in this folder goes with it. You can restore it from the trash.
problem-slash = A name can't contain /.
problem-control = A name can't contain line breaks or other control characters.
problem-hidden = A name starting with . would hide it.
problem-taken = That folder already has something with this name.
drop-taken = { $folder } already has something named { $name }, so it was not moved.
backlinks = Backlinks
backlinks-no-note = Open a note to see which notes link to it.
backlinks-none = No other note links here.
find-note = Find a note
close-tab = Close tab
toggle-split = Split view
focus-other-pane = Go to the note beside
split-show = Show { $note }
next-tab = Next tab
previous-tab = Previous tab
go-back = Back
go-forward = Forward
config-problem = Some settings in config.toml were not applied: { $problem }
switcher-placeholder = Type a few letters of a note's name, or > and a command's
switcher-template-placeholder = Type a few letters of a template's name
switcher-no-command = No command matches.
command-palette = Command palette
open-daily-note = Open today's note
insert-template = Insert a template
insert-template-menu = Insert a template...
switcher-no-template = No template matches. Templates are the notes in the "{ $folder }" folder.
template-unreadable = The template could not be read.
command-palette-menu = Command palette...
switcher-create = Create { $name }
switcher-none = No note matches.
context-panel = Context
saved = Saved
unsaved = Unsaved changes
saving = Saving
caret-place = Ln { $line }, Col { $column }
word-count = { $count ->
    [one] { $count } word
   *[other] { $count } words
}
selected-words = { $count ->
    [one] { $count } word selected
   *[other] { $count } words selected
}
backlink-count = { $count ->
    [one] { $count } backlink
   *[other] { $count } backlinks
}

# Reopening the last vault at start (D49)
reopen-failed = { $folder } couldn't be reopened: { $reason }

## The outline (D59)
outline = Outline
outline-none = This note has no headings.
outline-untitled = Untitled heading

## Note versions (D53)
plugin-not-started = The plugin { $name } was not started: { $reason }
plugin-reason-missing = the plugins folder holds no file { $file }.
plugin-reason-unread = its file could not be read.
plugin-reason-not-a-plugin = its file is not a Pothi plugin.
plugin-reason-asks-unknown = it asks for something Pothi does not offer ({ $asked }).
plugin-reason-not-granted = it asks for more than its settings allow ({ $permissions }).
plugin-reason-failed-start = it stopped while starting.
settings-plugins = Plugins
settings-plugins-reading = Reading the plugins...
settings-plugins-folder = Turning a plugin on allows what it asks for. Pothi also lists the plugins in { $folder }. A plugin there is someone's code: turn on only what you trust.
settings-plugins-no-folder = Turning a plugin on allows what it asks for.
plugin-from-pothi = Comes with Pothi.
plugin-from-folder = From your plugins folder.
plugin-asks-nothing = Asks for nothing.
plugin-reads-notes = Reads your notes.
plugin-changes-notes = Changes your notes.
plugin-unusable = Cannot be used: { $reason }
plugin-asks-more = It asks for more than was allowed, so it does not run. Turn it off and on again to allow what it asks for now.
plugin-stopped = The plugin { $name } stopped and was turned off until the vault opens again.
plugin-edit-stale = { $note } changed, so the plugin's change was not made.
plugin-rows-more = { $count ->
    [one] and { $count } more row
   *[other] and { $count } more rows
}
tags = Tags
tags-none = No note of this vault carries a tag.
tags-more = { $count ->
    [one] and { $count } more note
   *[other] and { $count } more notes
}. Find in vault lists them all by its tag filter.
versions = Versions
versions-reading = Reading versions
versions-none = No earlier versions yet. Pothi keeps one when you start editing after a pause.
versions-failed = Versions couldn't be read: { $reason }
version-today = Today, { $time }
version-yesterday = Yesterday, { $time }
version-on = { $date }, { $time }
version-unknown-time = At an unknown time
all-versions = All versions
version-from = Version from { $when }
version-failed = This version couldn't be read: { $reason }
version-same = This version is the same as the note now.
version-changes = Restoring it brings back { $added ->
    [one] { $added } line
   *[other] { $added } lines
} and removes { $removed ->
    [one] { $removed } line
   *[other] { $removed } lines
}.
restore-version = Restore this version
unchanged-lines = { $count ->
    [one] { $count } unchanged line
   *[other] { $count } unchanged lines
}
rows-left-out = { $count ->
    [one] and { $count } more line
   *[other] and { $count } more lines
}

## Renames that keep links on their notes (D54)

links-updated = { $count ->
    [one] Links updated in { $count } note
   *[other] Links updated in { $count } notes
}
links-missed = { $count ->
    [one] Some links in { $notes } could not be updated. It changed on disk, can't be written, or holds links Pothi can't rewrite.
   *[other] Some links in { $count } notes could not be updated: { $notes }. They changed on disk, can't be written, or hold links Pothi can't rewrite.
}
names-and-more = { $count ->
    [one] { $names } and { $count } more
   *[other] { $names } and { $count } more
}

## Images and embeds in a note (D55), shown in an image's place. $target is
## the embed's target as written; $address is a web address.
embed-outside = Images from the web aren't loaded: { $address }
embed-missing = Not found in the vault: { $target }
embed-unsupported = Pothi can't show this kind of file: { $target }
embed-no-heading = No heading "{ $heading }" in { $target }
embed-note-unreadable = Can't read this note: { $target }
embed-too-large = Too large to show: { $target }
embed-unreadable = Can't read this image: { $target }
embed-over-memory = Not shown, to keep memory free: { $target }

## Encrypted vaults (D56). $folder is the vault folder's name.
new-encrypted-vault = New encrypted vault
choose-new-vault-folder = Choose a new or empty folder for the encrypted vault
new-vault-folder-taken = { $folder } already holds files, and an encrypted vault needs a new or empty folder. To encrypt the notes of a folder, use "Encrypt a folder" in the Vault menu.
lock-vault = Lock the vault
password = Password
new-password = New password
repeat-password = The new password again
recovery-key = Recovery key
unlock = Unlock
unlocking = Unlocking...
creating-vault = Creating...
set-password = Set the password
use-recovery-key = Use the recovery key
use-password = Use the password
unlock-title = Unlock { $folder }
unlock-body = This vault is encrypted. Its notes open with its password.
recover-title = Recover { $folder }
recover-body = Type the recovery key shown when the vault was made, then choose a new password.
new-vault-title = New encrypted vault in { $folder }
new-vault-body = Every note and name in this vault is encrypted under a password. Pothi cannot reset it: without the password or the recovery key shown next, the notes are lost.
problem-wrong-password = That is not this vault's password.
problem-wrong-recovery-key = That is not this vault's recovery key.
problem-not-a-recovery-key = That is no recovery key: a character is missing or mistyped.
problem-password-short = Use at least { $count } characters.
problem-password-mismatch = The two passwords differ.
recovery-key-title = Write down the recovery key
recovery-key-body = If the password is forgotten, only this key opens the vault. Write it on paper and keep it away from this computer. It is shown this once.
recovery-key-kept = I have written it down
recovery-key-copy = Copy
recovery-key-copied = Copied. Pothi empties the clipboard in { $seconds } seconds. A clipboard history keeps what it has seen: remove the key from it.

## Importing files into the vault (D66). $count counts files and folders,
## $name is a file's name and $path its place in the vault.
import-files = Import files
import-folder = Import a folder
choose-import-files = Choose notes and images to import
choose-import-folder = Choose a folder to import
import-confirm-title = Import into the vault
import-confirm-one = { $name } will be copied into this folder of the vault:
import-confirm-several = { $count } chosen files will be copied into this folder of the vault:
import-confirm = Import
import-folder-gone = That folder is no longer in the vault. Pick another.
import-into = Into: { $folder }
importing = Importing
importing-progress = { $count ->
    [one] { $count } file or folder brought in so far.
   *[other] { $count } files and folders brought in so far.
}
import-stop = Stop
import-stopping = Stopping...
import-clash-title = { $name } is already in the vault
import-clash-body = The vault has { $path }. The file being imported can stay out, or come in beside it under a numbered name. Nothing is replaced.
import-clash-leave-out = Leave it out
import-clash-keep-both = Keep both
import-clash-for-all = { $count ->
    [one] Do the same for the 1 other
   *[other] Do the same for the { $count } others
}
import-finished = Import finished
import-stopped = Import stopped
import-summary = Brought in: notes { $notes }, images { $images }, folders { $folders }.
import-originals = The originals are where they were. Pothi did not change or delete them.
import-originals-readable = The originals are where they were, not encrypted: other programs can still read them. Pothi did not change or delete them.
import-left-out = { $count ->
    [one] 1 was left out:
   *[other] { $count } were left out:
}
import-left-out-line = { $name }: { $reason }
import-and-more = and { $count } more
import-reason-clash = a file of this name is already in the vault
import-reason-hidden = hidden
import-reason-link = a link
import-reason-unsupported = neither a note nor an image
import-reason-too-large = larger than 64 MiB
import-reason-bad-name = its name can't be used in a vault
import-reason-inside-vault = part of this vault's own folder
import-reason-name-taken = its name is taken
import-reason-failed = { $error }

## Encrypting a folder into a new vault (D74)
encrypt-folder = Encrypt a folder
choose-folder-to-encrypt = Choose the folder of notes to encrypt
encrypt-already-encrypted = { $folder } is an encrypted vault already.
encrypt-no-place = No free name for a new vault beside { $folder }.
encrypt-password-note = Everything in { $folder } is copied into this new vault beside it. The folder itself stays as it is until you choose to move it to the trash.
encrypt-checking = Checking the copies
encrypt-checking-progress = { $count ->
    [one] 1 file read back and compared
   *[other] { $count } files read back and compared
}
encrypt-finished = Encrypted copy made
encrypt-from = From: { $folder }
encrypt-check-passed = { $count ->
    [one] The 1 note or image was read back from the vault and is the same as its original.
   *[other] All { $count } notes and images were read back from the vault and are the same as their originals.
}
encrypt-check-failed = { $count ->
    [one] 1 file is not the same in the vault as in the old folder, so the old folder stays as it is:
   *[other] { $count } files are not the same in the vault as in the old folder, so the old folder stays as it is:
}
encrypt-not-checked = The copies were not checked, so the old folder stays as it is.
encrypt-trash-offer = You can now move the old folder to the trash. Its notes stay readable there until you empty the trash.
encrypt-trash-left-out = { $count ->
    [one] 1 entry of the old folder is not in the vault (listed above). It would go to the trash with the folder.
   *[other] { $count } entries of the old folder are not in the vault (listed above). They would go to the trash with the folder.
}
encrypt-move-to-trash = Move old folder to trash
encrypt-trash-moving = Moving the old folder to the trash...
encrypt-trash-moved = The old folder is in the trash. Its notes stay readable there until you empty the trash.
encrypt-trash-failed = The old folder could not be moved to the trash: { $reason }

## Exporting from a vault as plain files (D75)
export-vault = Export the vault
export-entry = Export...
choose-export-folder = Choose a folder to export into
export-failed = The export could not start: { $reason }
export-inside-vault = Choose a folder outside the vault: plain files are never written into the vault's own folder.
export-confirm-title = Export as plain files
export-confirm-body = A copy will be written to: { $target }
export-keeps = The vault keeps what it holds. Nothing in it changes.
export-readable = The exported files are not encrypted: other programs can read them.
export-confirm = Export
exporting = Exporting
exporting-progress = { $count ->
    [one] 1 file or folder written
   *[other] { $count } files and folders written
}
export-finished = Export finished
export-stopped = Export stopped
export-summary = Written: notes { $notes }, images { $images }, folders { $folders }.
export-to = To: { $target }
export-not-written = { $count ->
    [one] 1 entry was not written:
   *[other] { $count } entries were not written:
}
export-not-written-line = { $name }: { $reason }
close = Close
table-row = Table row
table-insert-row-above = Insert row above
table-insert-row-below = Insert row below
table-move-row-up = Move row up
table-move-row-down = Move row down
table-delete-row = Delete row
table-column = Table column
table-insert-column-left = Insert column left
table-insert-column-right = Insert column right
table-move-column-left = Move column left
table-move-column-right = Move column right
table-delete-column = Delete column
table-align = Align column
table-align-left = Left
table-align-center = Centre
table-align-right = Right
table-align-default = None
table-show-markdown = Show table as markdown

## The menu bar (D72)

menu-file = File
menu-edit = Edit
menu-view = View
menu-vault = Vault
menu-help = Help
open-folder-menu = Open folder...
import-files-menu = Import files...
encrypt-folder-menu = Encrypt a folder...
export-vault-menu = Export the vault...
import-folder-menu = Import a folder...
find-note-menu = Find a note...
new-encrypted-vault-menu = New encrypted vault...
save = Save
quit = Quit
undo = Undo
redo = Redo
cut = Cut
copy = Copy
paste = Paste
select-all = Select all
file-tree = File tree
toggle-fold = Fold or unfold the section
about = About Pothi
about-version = Version { $version }
about-license = License: { $license }
about-config = Settings: { $path }
about-body = Notes in markdown, kept as plain files in a folder you choose.

## The settings screen (D73)
settings = Settings
settings-editor = Editor
settings-text-size = Text size
settings-encrypted-vaults = Encrypted vaults
settings-lock-after = Lock when left alone for
settings-minutes = { $count ->
    [one] 1 minute
   *[other] { $count } minutes
}
settings-shortcuts-app = Shortcuts: Pothi
settings-shortcuts-editing = Shortcuts: editing
settings-shortcuts-tables = Shortcuts: tables
settings-no-shortcut = No shortcut
settings-change = Change
settings-remove = Remove the shortcut
settings-reset = Back to the usual shortcut
settings-recording = Press the new shortcut. Escape cancels.
settings-not-a-shortcut = { $chord } can't be a shortcut: hold Ctrl, Alt, or Super (Cmd on a Mac), or use a function key.
settings-taken = { $chord } already runs "{ $command }". Remove it there first.
settings-not-saved = The setting was not saved. { $reason }
settings-set-aside = Saved, with something set aside: { $problem }
settings-no-file = This computer has no settings folder, so settings can't be saved.
settings-file = Saved in { $path }. Comments and other settings in that file are kept.
command-open-settings = Open or close the settings
command-toggle-context = Show or hide the Context panel
command-toggle-file-tree = Show or hide the file tree
command-word-left = Move a word left
command-word-right = Move a word right
command-select-word-left = Select a word left
command-select-word-right = Select a word right
command-line-start = Go to the line's start
command-line-end = Go to the line's end
command-select-to-line-start = Select to the line's start
command-select-to-line-end = Select to the line's end
command-document-start = Go to the note's start
command-document-end = Go to the note's end
command-select-to-document-start = Select to the note's start
command-select-to-document-end = Select to the note's end
command-delete-word-backward = Delete the word before the caret
command-delete-word-forward = Delete the word after the caret
command-indent = Indent the list item
command-outdent = Outdent the list item
command-toggle-task = Tick or untick the task
command-align-left = Align column left
command-align-center = Align column centre
command-align-right = Align column right
command-align-default = Align column: none

## The search across the vault's notes (D79): its command and its dialog.
## $lines is how many lines hold the text looked for and $notes in how
## many notes, $count how many notes could not be read, $note a note's
## name and $line the number of a line in it.

find-in-vault = Find in vault
find-in-vault-menu = Find in vault...
replace-in-vault = Replace in vault
replace-in-vault-menu = Replace in vault...
vault-replace-question = Replace it in { $lines ->
    [one] { $lines } line
   *[other] { $lines } lines
} of { $notes ->
    [one] { $notes } note
   *[other] { $notes } notes
}? Each note's text from before is kept among its versions.
vault-replace-question-cut = Replace it in every note the search reads? They hold more than the { $lines } lines listed. Each note's text from before is kept among its versions.
vault-replace-running = Replacing...
vault-replace-done = Replaced { $places ->
    [one] { $places } place
   *[other] { $places } places
} in { $notes ->
    [one] { $notes } note
   *[other] { $notes } notes
}
vault-replace-stopped = Stopped after { $places ->
    [one] { $places } place
   *[other] { $places } places
} in { $notes ->
    [one] { $notes } note
   *[other] { $notes } notes
}
vault-replace-missed = { $count ->
    [one] { $count } note holds the text and stays as it was
   *[other] { $count } notes hold the text and stay as they were
}
vault-search-title = Find in vault
vault-search-placeholder = Text to find in every note
vault-search-names = Notes named: plan, 2026-*
vault-search-tags = Tagged: work, idea
vault-search-everywhere = Whole vault
vault-search-idle = Type the text to look for
vault-search-reading = Searching...
vault-search-found = { $lines ->
    [one] { $lines } line
   *[other] { $lines } lines
} in { $notes ->
    [one] { $notes } note
   *[other] { $notes } notes
}
vault-search-cut = The first { $lines } lines, in { $notes } notes. Narrow the search to see the rest.
vault-search-unread = { $count ->
    [one] { $count } note
   *[other] { $count } notes
} could not be read
vault-search-line = { $note }, line { $line }
vault-search-open = Open

## The search in the open note (D77): its commands, and the bar over the
## note. $count is how many places hold the text looked for, $place the
## number of the one selected.

find-in-note = Find in note
find-in-note-menu = Find in note...
replace-in-note = Replace in note
replace-in-note-menu = Replace in note...
find-next = Find next
find-previous = Find previous
search-placeholder = Find in note
search-replacement-placeholder = Replace with
search-nothing = No results
search-invalid-pattern = Not a valid pattern
search-found = { $count } found
search-at = { $place } of { $count }
# The button that makes the case of letters count; its tooltip follows.
search-case-mark = Aa
search-match-case = Match case
search-words-mark = W
search-whole-words = Whole words
search-pattern-mark = {".*"}
search-pattern = Regular expression
search-toggle-replace = Show or hide replacing
search-close = Close the search
search-replace = Replace
search-replace-all = Replace all

## Formatting commands (D78): the Format menu of the editor's menu, and
## the commands' names in the settings. $level is a heading's level, 1 to
## 6.

menu-format = Format
format-bold = Bold
format-italic = Italic
format-strikethrough = Strikethrough
format-code = Inline code
format-link = Link
format-heading = Heading { $level }
