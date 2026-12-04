use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// Fails if `path` exists, symbolic link included. Mode 0600 where files have modes; on Windows the file
/// inherits the ACL of the user's profile folder.
///
/// # Errors
/// `path` exists, or cannot be created.
pub fn create_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn created_for_its_owner_only_and_never_over_an_existing_path() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("bonk-private-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("secret.json");
        drop(create_private(&path)?);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path)?.permissions().mode() & 0o777,
                0o600
            );
        }
        assert_eq!(
            create_private(&path).map(drop).map_err(|e| e.kind()),
            Err(io::ErrorKind::AlreadyExists)
        );
        std::fs::remove_dir_all(&dir)
    }
}
