// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `layout/sealed.rs`, on temporary folders. As its child
//! module they reach its private items.

use super::*;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

/// An empty folder with the layout of a new vault.
fn layout() -> (TempDir, Sealed) {
    (TempDir::new().unwrap(), Sealed::new(VaultKey::generate()))
}

/// Stores a file called `name` holding `contents` in `folder`, as the vault
/// does, and tells where.
fn store(layout: &Sealed, folder: &Path, name: &str, contents: &[u8]) -> PathBuf {
    let place = layout.place(folder, name).unwrap();
    fs::write(&place, layout.stored(name, contents).unwrap()).unwrap();
    place
}

/// Makes a folder called `name` in `folder`, as the vault does.
fn make_folder(layout: &Sealed, folder: &Path, name: &str) -> PathBuf {
    let place = layout.place(folder, name).unwrap();
    fs::create_dir(&place).unwrap();
    layout.name_folder(&place, name).unwrap();
    place
}

/// The names `folder` lists, in order.
fn names(layout: &Sealed, folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = layout
        .entries(folder)
        .unwrap()
        .into_iter()
        .map(|item| item.name)
        .collect();
    names.sort();
    names
}

fn file_name(path: &Path) -> &str {
    path.file_name().unwrap().to_str().unwrap()
}

fn kind(result: io::Result<()>) -> io::ErrorKind {
    result.unwrap_err().kind()
}

#[test]
fn a_file_sits_under_a_random_name_and_is_listed_by_its_own() {
    let (folder, layout) = layout();
    let place = store(&layout, folder.path(), "Plan.md", b"the plan");

    assert!(is_random_name(file_name(&place)), "{place:?}");
    let listed = layout.entries(folder.path()).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Plan.md");
    assert_eq!(listed[0].path, place);
    assert!(listed[0].kind.is_file());
    assert_eq!(layout.place(folder.path(), "Plan.md").unwrap(), place);

    let stored = fs::read(&place).unwrap();
    assert!(stored.starts_with(b"age-encryption.org/v1\n"));
    let shown = String::from_utf8_lossy(&stored);
    assert!(!shown.contains("Plan.md") && !shown.contains("the plan"));
    assert_eq!(layout.contents(stored).unwrap(), b"the plan");
    assert!(layout.key().is_some());
    assert_eq!(format!("{layout:?}"), "Sealed", "no name is printed");
}

#[test]
fn a_free_name_gets_a_new_random_place_each_time() {
    let (folder, layout) = layout();
    let one = layout.place(folder.path(), "Plan.md").unwrap();
    let other = layout.place(folder.path(), "Plan.md").unwrap();
    assert_ne!(one, other);
    for place in [&one, &other] {
        assert_eq!(place.parent(), Some(folder.path()));
        assert!(is_random_name(file_name(place)));
        assert!(!place.exists());
    }
    assert!(layout.place(&folder.path().join("missing"), "a").is_err());
}

#[test]
fn random_names_have_one_form() {
    let name = random_name().unwrap();
    assert_eq!(name.len(), 24);
    assert!(name.bytes().all(|byte| ALPHABET.contains(&byte)), "{name}");
    assert_ne!(name, random_name().unwrap());
    assert!(is_random_name(&name));
    for other in [
        "",
        "Plan.md",
        FOLDER_NAME_FILE,
        "abcdefghijklmnopqrstuvwx.age",
        "abcdefghijklmnopqrstuvw",
        "abcdefghijklmnopqrstuvwxy",
        "ABCDEFGHIJKLMNOPQRSTUVWX",
        "abcdefghijklmnopqrstuvw1",
        ".bcdefghijklmnopqrstuvwx",
    ] {
        assert!(!is_random_name(other), "{other}");
    }
}

#[test]
fn a_folder_is_listed_by_the_name_sealed_inside_it() {
    let (folder, layout) = layout();
    let projects = make_folder(&layout, folder.path(), "projects");
    store(&layout, &projects, "Plan.md", b"plan");

    assert!(is_random_name(file_name(&projects)));
    let listed = layout.entries(folder.path()).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "projects");
    assert!(listed[0].kind.is_dir());
    assert_eq!(layout.place(folder.path(), "projects").unwrap(), projects);
    assert_eq!(names(&layout, &projects), ["Plan.md"]);
    let name_file = fs::read(projects.join(FOLDER_NAME_FILE)).unwrap();
    assert!(!String::from_utf8_lossy(&name_file).contains("projects"));

    // A folder that has a name keeps it.
    layout.name_folder(&projects, "other").unwrap();
    assert_eq!(names(&layout, folder.path()), ["projects"]);
    assert!(
        layout
            .name_folder(&folder.path().join("missing"), "a")
            .is_err()
    );
}

#[cfg(unix)]
#[test]
fn only_entries_this_vault_sealed_are_listed() {
    let (folder, layout) = layout();
    let root = folder.path();
    let plan = store(&layout, root, "Plan.md", b"plan");
    let random = |letter: &str| root.join(letter.repeat(24));

    // What another program left, under any name.
    fs::write(root.join("notes.txt"), "plain").unwrap();
    fs::write(root.join(".abc.pothi-tmp"), "half written").unwrap();
    fs::write(random("b"), "# a plain note").unwrap();
    // Another vault's file.
    let other = Sealed::new(VaultKey::generate());
    fs::write(random("c"), other.stored("Theirs.md", b"").unwrap()).unwrap();
    // A link, even to a file of this vault.
    symlink(&plan, random("d")).unwrap();
    // A folder with no name, and one whose name is a link.
    fs::create_dir(random("e")).unwrap();
    fs::create_dir(random("f")).unwrap();
    symlink(&plan, random("f").join(FOLDER_NAME_FILE)).unwrap();

    assert_eq!(names(&layout, root), ["Plan.md"]);
    assert!(layout.entries(&root.join("missing")).is_err());
}

#[test]
fn of_two_entries_with_one_name_the_first_is_listed() {
    let (folder, layout) = layout();
    let root = folder.path();
    let sealed = layout.stored("Plan.md", b"first").unwrap();
    fs::write(root.join("a".repeat(24)), sealed).unwrap();
    let sealed = layout.stored("Plan.md", b"second").unwrap();
    fs::write(root.join("b".repeat(24)), sealed).unwrap();

    let listed = layout.entries(root).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path, root.join("a".repeat(24)));
    assert_eq!(layout.place(root, "Plan.md").unwrap(), listed[0].path);
}

#[test]
fn a_name_is_told_once_and_again_only_when_its_file_changed() {
    let (folder, layout) = layout();
    let root = folder.path();
    let place = store(&layout, root, "Plan.md", b"plan");
    assert_eq!(names(&layout, root), ["Plan.md"]);

    // Other bytes of the same length at the same moment: the file looks
    // as it did, so it is not opened again.
    let before = fs::metadata(&place).unwrap();
    let mut file = fs::OpenOptions::new().write(true).open(&place).unwrap();
    file.write_all(&vec![b'x'; usize::try_from(before.len()).unwrap()])
        .unwrap();
    file.set_modified(before.modified().unwrap()).unwrap();
    drop(file);
    assert_eq!(names(&layout, root), ["Plan.md"]);

    // A later moment: it is opened again, and found to be no sealed file.
    let file = fs::OpenOptions::new().write(true).open(&place).unwrap();
    file.set_modified(SystemTime::now() + Duration::from_mins(1))
        .unwrap();
    drop(file);
    assert_eq!(names(&layout, root), [""; 0]);
}

#[test]
fn an_entry_another_program_brought_is_found_by_its_name() {
    let (folder, layout) = layout();
    let root = folder.path();
    store(&layout, root, "Plan.md", b"plan");
    assert_eq!(names(&layout, root), ["Plan.md"]);

    let brought = root.join("z".repeat(24));
    fs::write(&brought, layout.stored("Ideas.md", b"ideas").unwrap()).unwrap();
    assert_eq!(layout.place(root, "Ideas.md").unwrap(), brought);
}

#[cfg(unix)]
#[test]
fn a_new_name_is_looked_for_among_what_came_since_and_told_names_stay() {
    let (folder, layout) = layout();
    let root = folder.path();
    let plan = store(&layout, root, "Plan.md", b"plan");
    assert_eq!(names(&layout, root), ["Plan.md"]);

    // Another program brings an entry with a name already told, a file no
    // key of this vault opens, and a link: none of them takes a name.
    let twin = root.join("a".repeat(24));
    fs::write(&twin, layout.stored("Plan.md", b"twin").unwrap()).unwrap();
    fs::write(root.join("b".repeat(24)), b"not sealed").unwrap();
    symlink(&plan, root.join("c".repeat(24))).unwrap();
    fs::write(root.join("notes.txt"), b"not an entry").unwrap();

    assert_eq!(layout.place(root, "Plan.md").unwrap(), plan);
    let free = layout.place(root, "Ideas.md").unwrap();
    assert!(!free.exists());
    assert_eq!(layout.place(root, "Plan.md").unwrap(), plan);

    // A folder never listed is listed in full for its first lookup.
    let fresh = Sealed::new(VaultKey::generate());
    assert!(!fresh.place(root, "Plan.md").unwrap().exists());
    assert_eq!(
        kind(fresh.place(&root.join("missing"), "Plan.md").map(drop)),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        kind(layout.place(&plan, "Plan.md").map(drop)),
        io::ErrorKind::NotADirectory
    );
}

#[cfg(unix)]
#[test]
fn renaming_a_file_keeps_its_place_contents_and_mode() {
    let (folder, layout) = layout();
    let root = folder.path();
    let plan = store(&layout, root, "Plan.md", b"plan");
    store(&layout, root, "Ideas.md", b"ideas");
    fs::set_permissions(&plan, fs::Permissions::from_mode(0o640)).unwrap();

    layout.rename(&plan, root, "Roadmap.md").unwrap();
    assert_eq!(names(&layout, root), ["Ideas.md", "Roadmap.md"]);
    assert_eq!(layout.place(root, "Roadmap.md").unwrap(), plan);
    assert_eq!(layout.contents(fs::read(&plan).unwrap()).unwrap(), b"plan");
    let mode = fs::metadata(&plan).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o640);
    let leftovers = fs::read_dir(root).unwrap().count();
    assert_eq!(leftovers, 2, "no temporary file stays");

    // A taken name is refused and nothing changes.
    assert_eq!(
        kind(layout.rename(&plan, root, "Ideas.md")),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(
        kind(layout.rename(&plan, root, "Roadmap.md")),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(names(&layout, root), ["Ideas.md", "Roadmap.md"]);
}

#[test]
fn moving_an_entry_keeps_its_random_name() {
    let (folder, layout) = layout();
    let root = folder.path();
    let plan = store(&layout, root, "Plan.md", b"plan");
    let projects = make_folder(&layout, root, "projects");
    let archive = make_folder(&layout, root, "archive");

    // A file moves under the name it has: its bytes are not written again.
    let sealed = fs::read(&plan).unwrap();
    layout.rename(&plan, &projects, "Plan.md").unwrap();
    let moved = projects.join(file_name(&plan));
    assert_eq!(fs::read(&moved).unwrap(), sealed);
    assert_eq!(names(&layout, root), ["archive", "projects"]);
    assert_eq!(names(&layout, &projects), ["Plan.md"]);

    // It moves and takes another name in one call.
    layout.rename(&moved, &archive, "Old plan.md").unwrap();
    assert_eq!(names(&layout, &projects), [""; 0]);
    assert_eq!(names(&layout, &archive), ["Old plan.md"]);
    let moved = archive.join(file_name(&plan));
    assert_eq!(layout.contents(fs::read(moved).unwrap()).unwrap(), b"plan");

    // A folder moves with what it holds, and takes another name.
    layout.rename(&archive, &projects, "2026").unwrap();
    assert_eq!(names(&layout, root), ["projects"]);
    assert_eq!(names(&layout, &projects), ["2026"]);
    let moved = projects.join(file_name(&archive));
    assert_eq!(names(&layout, &moved), ["Old plan.md"]);
    layout.rename(&moved, &projects, "2027").unwrap();
    assert_eq!(names(&layout, &projects), ["2027"]);
    assert_eq!(names(&layout, &moved), ["Old plan.md"]);

    // A name the target folder has is refused before anything moves.
    let other = store(&layout, root, "2027", b"");
    assert_eq!(
        kind(layout.rename(&other, &projects, "2027")),
        io::ErrorKind::AlreadyExists
    );
    assert!(other.exists());
}

#[cfg(unix)]
#[test]
fn renaming_what_is_no_entry_fails() {
    let (folder, layout) = layout();
    let root = folder.path();
    let plan = store(&layout, root, "Plan.md", b"plan");
    assert_eq!(
        kind(layout.rename(&root.join("a".repeat(24)), root, "New.md")),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        kind(layout.rename(Path::new("/"), root, "New.md")),
        io::ErrorKind::InvalidInput
    );
    let link = root.join("b".repeat(24));
    symlink(&plan, &link).unwrap();
    assert_eq!(
        kind(layout.rename(&link, root, "New.md")),
        io::ErrorKind::InvalidInput
    );
    assert!(
        layout
            .rename(&plan, &root.join("missing"), "New.md")
            .is_err()
    );
    assert_eq!(names(&layout, root), ["Plan.md"]);
}

#[test]
fn a_folder_is_removed_only_when_it_holds_no_entry() {
    let (folder, layout) = layout();
    let root = folder.path();
    let projects = make_folder(&layout, root, "projects");
    let plan = store(&layout, &projects, "Plan.md", b"plan");

    assert_eq!(
        kind(layout.remove_empty_folder(&projects)),
        io::ErrorKind::DirectoryNotEmpty
    );
    assert_eq!(names(&layout, root), ["projects"]);

    fs::remove_file(plan).unwrap();
    layout.remove_empty_folder(&projects).unwrap();
    assert!(!projects.exists());
    assert_eq!(names(&layout, root), [""; 0]);
    assert!(layout.remove_empty_folder(&projects).is_err());

    // A folder that lost its name file is removed all the same.
    let bare = root.join("a".repeat(24));
    fs::create_dir(&bare).unwrap();
    layout.remove_empty_folder(&bare).unwrap();
    assert!(!bare.exists());
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_removed_keeps_its_name() {
    let (folder, layout) = layout();
    let root = folder.path();
    let projects = make_folder(&layout, root, "projects");

    // Its parent takes no changes, so the folder itself can't go.
    fs::set_permissions(root, fs::Permissions::from_mode(0o500)).unwrap();
    let removed = layout.remove_empty_folder(&projects);
    fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();

    assert!(removed.is_err());
    assert_eq!(names(&layout, root), ["projects"]);

    // Its name file can't go either: nothing changes.
    fs::set_permissions(&projects, fs::Permissions::from_mode(0o500)).unwrap();
    let removed = layout.remove_empty_folder(&projects);
    fs::set_permissions(&projects, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(kind(removed), io::ErrorKind::PermissionDenied);
    assert_eq!(names(&layout, root), ["projects"]);
}

#[test]
fn a_large_file_is_listed_by_reading_its_start_and_renamed_whole() {
    let (folder, layout) = layout();
    let root = folder.path();
    let image = vec![9_u8; 400_000];
    let place = store(&layout, root, "Sunset.png", &image);
    // Cut off far past its start, it still tells its name and no longer
    // opens.
    let sealed = fs::read(&place).unwrap();
    let cut = root.join("c".repeat(24));
    fs::write(&cut, &sealed[..sealed.len() - 100_000]).unwrap();
    fs::remove_file(&place).unwrap();
    assert_eq!(names(&layout, root), ["Sunset.png"]);
    assert_eq!(
        kind(layout.rename(&cut, root, "Dusk.png")),
        io::ErrorKind::InvalidData
    );

    fs::write(&cut, sealed).unwrap();
    layout.rename(&cut, root, "Dusk.png").unwrap();
    assert_eq!(names(&layout, root), ["Dusk.png"]);
    assert_eq!(layout.contents(fs::read(&cut).unwrap()).unwrap(), image);
}

#[test]
fn a_folder_of_many_entries_is_listed_whole_whichever_were_told_before() {
    let (folder, layout) = layout();
    let root = folder.path();
    let mut expected = Vec::new();
    for number in 0..300 {
        let name = format!("Note {number:03}.md");
        let sealed = layout.stored(&name, name.as_bytes()).unwrap();
        fs::write(root.join(random_name().unwrap()), sealed).unwrap();
        expected.push(name);
    }
    // Entries that tell no name, spread among the others.
    for letter in ["a", "m", "z"] {
        fs::write(root.join(letter.repeat(24)), "not sealed").unwrap();
    }
    assert_eq!(names(&layout, root), expected);
    for item in layout.entries(root).unwrap() {
        let contents = layout.contents(fs::read(&item.path).unwrap()).unwrap();
        assert_eq!(
            contents,
            item.name.as_bytes(),
            "each name with its own file"
        );
    }

    // Told once, most are not told again; the new ones are.
    for number in 300..400 {
        let name = format!("Note {number:03}.md");
        store(&layout, root, &name, b"");
        expected.push(name);
    }
    assert_eq!(names(&layout, root), expected);
}

#[test]
fn an_entry_told_twice_is_one_entry_and_another_with_its_name_is_left_out() {
    let (folder, layout) = layout();
    let place = store(&layout, folder.path(), "Plan.md", b"the plan");
    let other = folder.path().join(random_name().unwrap());
    fs::write(&other, layout.stored("Plan.md", b"another plan").unwrap()).unwrap();
    let found = |path: &Path| {
        let kind = fs::symlink_metadata(path).unwrap().file_type();
        let disk = file_name(path).to_owned();
        Found::at(folder.path(), disk, kind, &Names::default()).unwrap()
    };
    let mut names = Names::default();

    // A listing and a lookup running together both tell the same entry.
    assert!(names.take(&found(&place), "Plan.md"));
    assert!(names.take(&found(&place), "Plan.md"));
    assert_eq!(names.told.len(), 1);
    assert_eq!(
        names.by_name.get("Plan.md").map(String::as_str),
        Some(file_name(&place))
    );

    assert!(!names.take(&found(&other), "Plan.md"));
    assert_eq!(names.told.len(), 1);
}
