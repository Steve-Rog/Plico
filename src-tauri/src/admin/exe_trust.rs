//! Whether non-administrators can change the executable the elevated-launch tasks start.
//!
//! Any process of the user can run those tasks, and Windows starts their command elevated without
//! a prompt. So the command must sit where only administrators can write: otherwise a process
//! could replace it (or put a DLL next to it) and run a task to get administrator rights, as with
//! a per-user install under `%LOCALAPPDATA%`. Pure, so it is tested on every platform;
//! `windows.rs` reads the security descriptors.

const SYSTEM_SID: &str = "S-1-5-18";
const ADMINISTRATORS_SID: &str = "S-1-5-32-544";
const TRUSTED_INSTALLER_SID: &str =
    "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";
/// Stands for the object's owner, which must be trusted anyway.
const OWNER_RIGHTS_SID: &str = "S-1-3-4";
/// In an inheritable entry, stands for whoever creates the child, who could already add it.
const CREATOR_OWNER_SID: &str = "S-1-3-0";

const DELETE: u32 = 0x0001_0000;
const WRITE_DAC: u32 = 0x0004_0000;
const WRITE_OWNER: u32 = 0x0008_0000;
const GENERIC_ALL: u32 = 0x1000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
/// `FILE_ADD_FILE` on a folder.
const FILE_WRITE_DATA: u32 = 0x0002;
/// `FILE_ADD_SUBDIRECTORY` on a folder.
const FILE_APPEND_DATA: u32 = 0x0004;
/// Also lets someone set a reparse point on the file.
const FILE_WRITE_EA: u32 = 0x0010;
const FILE_DELETE_CHILD: u32 = 0x0040;
/// Also lets someone set a reparse point on the file.
const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;

/// Where an object sits on the executable's path, which decides the rights that let someone
/// change what the task starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PathRole {
    /// The executable: rewritten, deleted or re-permissioned.
    Executable,
    /// Its folder: also a planted DLL (first in the DLL search order) or a removed executable.
    /// Its inheritable entries count too: they make the files next to the executable writable.
    Folder,
    /// A folder above it: renamed or removed, then rebuilt. Adding entries is harmless here (the
    /// root of the system drive lets every user create folders).
    Ancestor,
}

impl PathRole {
    /// The role of the `index`-th entry of `Path::ancestors()` of the executable.
    pub(super) fn of_ancestor(index: usize) -> Self {
        match index {
            0 => Self::Executable,
            1 => Self::Folder,
            _ => Self::Ancestor,
        }
    }

    fn unsafe_rights(self) -> u32 {
        let take_over = DELETE | WRITE_DAC | WRITE_OWNER | GENERIC_ALL;
        let write = GENERIC_WRITE
            | FILE_WRITE_DATA
            | FILE_APPEND_DATA
            | FILE_WRITE_EA
            | FILE_WRITE_ATTRIBUTES;
        match self {
            Self::Executable => take_over | write,
            Self::Folder => take_over | write | FILE_DELETE_CHILD,
            Self::Ancestor => take_over | FILE_DELETE_CHILD,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AceKind {
    Allow,
    Deny,
    /// Any other type: not understood, so not trusted.
    Other,
}

/// One entry of a DACL, with its SID as a string (`S-1-…`).
#[derive(Debug, Clone)]
pub(super) struct Ace {
    pub kind: AceKind,
    pub inherit_only: bool,
    pub mask: u32,
    pub sid: String,
}

/// The owner and DACL of a file or folder. `dacl` is `None` for a NULL DACL, which grants
/// everyone full access.
#[derive(Debug, Clone)]
pub(super) struct ObjectSecurity {
    pub owner: String,
    pub dacl: Option<Vec<Ace>>,
}

/// Whether only SYSTEM, Administrators and TrustedInstaller can use this object to change what
/// the task starts. The owner must be one of them too: an owner can always rewrite the DACL.
/// Deny entries are ignored, which can only make the answer stricter.
pub(super) fn is_protected(role: PathRole, security: &ObjectSecurity) -> bool {
    if !is_trusted(&security.owner) {
        return false;
    }

    let Some(dacl) = &security.dacl else {
        return false;
    };

    let unsafe_rights = role.unsafe_rights();
    dacl.iter()
        .filter(|ace| !ace.inherit_only || role == PathRole::Folder)
        .all(|ace| match ace.kind {
            AceKind::Deny => true,
            AceKind::Allow => {
                is_trusted(&ace.sid)
                    || ace.sid == OWNER_RIGHTS_SID
                    || (ace.inherit_only && ace.sid == CREATOR_OWNER_SID)
                    || ace.mask & unsafe_rights == 0
            }
            AceKind::Other => false,
        })
}

fn is_trusted(sid: &str) -> bool {
    [SYSTEM_SID, ADMINISTRATORS_SID, TRUSTED_INSTALLER_SID].contains(&sid)
}

/// The usual form of a path `std::fs::canonicalize` returns on Windows: `\\?\C:\…` becomes
/// `C:\…` and `\\?\UNC\server\…` becomes `\\server\…`, so the task runs the path a user sees.
pub(super) fn without_verbatim_prefix(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }

    match path.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_owned(),
        _ => path.to_owned(),
    }
}

/// The root of a drive-letter path (`C:\`), or `None` for a UNC or volume GUID path.
pub(super) fn drive_root(path: &str) -> Option<&str> {
    let bytes = path.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || &bytes[1..3] != b":\\" {
        return None;
    }

    path.get(..3)
}

#[cfg(test)]
mod tests {
    use super::{
        drive_root, is_protected, without_verbatim_prefix, Ace, AceKind, ObjectSecurity, PathRole,
        ADMINISTRATORS_SID, SYSTEM_SID, TRUSTED_INSTALLER_SID,
    };

    const USER_SID: &str = "S-1-5-21-1-2-3-1001";
    const USERS_SID: &str = "S-1-5-32-545";
    const AUTHENTICATED_USERS_SID: &str = "S-1-5-11";
    const CREATOR_OWNER_SID: &str = "S-1-3-0";
    const FULL_ACCESS: u32 = 0x001F_01FF;
    const READ_EXECUTE: u32 = 0x0012_00A9;
    const MODIFY: u32 = 0x0013_01BF;

    fn allow(sid: &str, mask: u32) -> Ace {
        Ace {
            kind: AceKind::Allow,
            inherit_only: false,
            mask,
            sid: sid.to_owned(),
        }
    }

    fn security(owner: &str, dacl: Vec<Ace>) -> ObjectSecurity {
        ObjectSecurity {
            owner: owner.to_owned(),
            dacl: Some(dacl),
        }
    }

    /// `C:\Program Files\Plico` after a per-machine install.
    fn program_files() -> ObjectSecurity {
        security(
            ADMINISTRATORS_SID,
            vec![
                allow(TRUSTED_INSTALLER_SID, FULL_ACCESS),
                allow(SYSTEM_SID, FULL_ACCESS),
                allow(ADMINISTRATORS_SID, FULL_ACCESS),
                allow(USERS_SID, READ_EXECUTE),
                Ace {
                    inherit_only: true,
                    ..allow(CREATOR_OWNER_SID, FULL_ACCESS)
                },
            ],
        )
    }

    #[test]
    fn per_machine_install_is_protected() {
        for role in [PathRole::Executable, PathRole::Folder, PathRole::Ancestor] {
            assert!(is_protected(role, &program_files()), "{role:?}");
        }
    }

    #[test]
    fn per_user_install_is_not_protected() {
        // `%LOCALAPPDATA%\Plico`: owned by the user, who has full access.
        let local_app_data = security(
            USER_SID,
            vec![
                allow(SYSTEM_SID, FULL_ACCESS),
                allow(ADMINISTRATORS_SID, FULL_ACCESS),
                allow(USER_SID, FULL_ACCESS),
            ],
        );

        assert!(!is_protected(PathRole::Executable, &local_app_data));
        assert!(!is_protected(PathRole::Folder, &local_app_data));
    }

    #[test]
    fn untrusted_owner_is_never_protected() {
        let mut owned_by_user = program_files();
        owned_by_user.owner = USER_SID.to_owned();

        assert!(!is_protected(PathRole::Ancestor, &owned_by_user));
    }

    #[test]
    fn folder_on_a_data_drive_is_not_protected() {
        // A folder an administrator made on a second drive inherits "Modify" for every user.
        let mut folder = program_files();
        folder
            .dacl
            .as_mut()
            .unwrap()
            .push(allow(AUTHENTICATED_USERS_SID, MODIFY));

        assert!(!is_protected(PathRole::Folder, &folder));
        assert!(!is_protected(PathRole::Ancestor, &folder));
    }

    #[test]
    fn creating_files_is_unsafe_only_next_to_the_executable() {
        // The root of the system drive lets every user create files and folders.
        let add_file_and_folder = 0x0000_0006;
        let mut root = program_files();
        root.dacl
            .as_mut()
            .unwrap()
            .push(allow(AUTHENTICATED_USERS_SID, add_file_and_folder));

        assert!(is_protected(PathRole::Ancestor, &root));
        assert!(!is_protected(PathRole::Folder, &root));
        assert!(!is_protected(PathRole::Executable, &root));
    }

    #[test]
    fn inheritable_write_on_the_folder_is_unsafe() {
        // Leaves the folder alone but makes the files next to the executable writable.
        let mut folder = program_files();
        folder.dacl.as_mut().unwrap().push(Ace {
            inherit_only: true,
            ..allow(USERS_SID, MODIFY)
        });

        assert!(!is_protected(PathRole::Folder, &folder));
        assert!(is_protected(PathRole::Ancestor, &folder));
    }

    #[test]
    fn write_attributes_on_the_executable_is_unsafe() {
        let mut exe = program_files();
        exe.dacl
            .as_mut()
            .unwrap()
            .push(allow(USERS_SID, READ_EXECUTE | 0x0100));

        assert!(!is_protected(PathRole::Executable, &exe));
    }

    #[test]
    fn delete_child_on_an_ancestor_is_unsafe() {
        let mut parent = program_files();
        parent
            .dacl
            .as_mut()
            .unwrap()
            .push(allow(USERS_SID, READ_EXECUTE | 0x0040));

        assert!(!is_protected(PathRole::Ancestor, &parent));
    }

    #[test]
    fn null_dacl_and_unknown_entries_are_not_protected() {
        let null_dacl = ObjectSecurity {
            owner: ADMINISTRATORS_SID.to_owned(),
            dacl: None,
        };
        assert!(!is_protected(PathRole::Ancestor, &null_dacl));

        let unknown = security(
            ADMINISTRATORS_SID,
            vec![Ace {
                kind: AceKind::Other,
                ..allow(USERS_SID, READ_EXECUTE)
            }],
        );
        assert!(!is_protected(PathRole::Ancestor, &unknown));
    }

    #[test]
    fn deny_entries_do_not_unprotect() {
        let denied = security(
            ADMINISTRATORS_SID,
            vec![
                allow(ADMINISTRATORS_SID, FULL_ACCESS),
                Ace {
                    kind: AceKind::Deny,
                    ..allow(USER_SID, FULL_ACCESS)
                },
            ],
        );

        assert!(is_protected(PathRole::Executable, &denied));
    }

    #[test]
    fn roles_follow_the_ancestors_order() {
        assert_eq!(PathRole::of_ancestor(0), PathRole::Executable);
        assert_eq!(PathRole::of_ancestor(1), PathRole::Folder);
        assert_eq!(PathRole::of_ancestor(2), PathRole::Ancestor);
        assert_eq!(PathRole::of_ancestor(5), PathRole::Ancestor);
    }

    #[test]
    fn drive_root_only_for_drive_letter_paths() {
        assert_eq!(
            drive_root(r"C:\Program Files\Plico\Plico.exe"),
            Some(r"C:\")
        );
        assert_eq!(drive_root(r"d:\Plico.exe"), Some(r"d:\"));
        assert_eq!(drive_root(r"\\server\share\Plico.exe"), None);
        assert_eq!(drive_root(r"\\?\Volume{1234}\Plico.exe"), None);
        assert_eq!(drive_root("C:"), None);
        assert_eq!(drive_root(r"C:Plico.exe"), None);
    }

    #[test]
    fn verbatim_prefix_is_removed() {
        assert_eq!(
            without_verbatim_prefix(r"\\?\C:\Program Files\Plico\Plico.exe"),
            r"C:\Program Files\Plico\Plico.exe"
        );
        assert_eq!(
            without_verbatim_prefix(r"\\?\UNC\server\share\Plico.exe"),
            r"\\server\share\Plico.exe"
        );
        assert_eq!(
            without_verbatim_prefix(r"\\?\Volume{1234}\Plico.exe"),
            r"\\?\Volume{1234}\Plico.exe"
        );
        assert_eq!(without_verbatim_prefix(r"C:\Plico.exe"), r"C:\Plico.exe");
    }
}
