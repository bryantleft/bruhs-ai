use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Create a project folder under the canonical user home, or return it if it already exists.
pub fn create_project_folder(path: &Path, home: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "An absolute folder path is required",
        ));
    }
    let home = fs::canonicalize(home)?;
    let mut ancestor = path;
    let mut missing = Vec::new();
    let mut directory = loop {
        match fs::canonicalize(ancestor) {
            Ok(directory) => break checked_directory(directory, &home)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                missing.push(ancestor.file_name().ok_or(error)?);
                ancestor = ancestor
                    .parent()
                    .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
            }
            Err(error) => return Err(error),
        }
    };
    for part in missing.into_iter().rev() {
        let child = directory.join(part);
        match fs::create_dir(&child) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        directory = checked_directory(fs::canonicalize(child)?, &home)?;
    }
    Ok(directory)
}

fn checked_directory(directory: PathBuf, home: &Path) -> io::Result<PathBuf> {
    if !directory.starts_with(home) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Path must be within your home directory",
        ));
    }
    if !fs::metadata(&directory)?.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            "Path is not a directory",
        ));
    }
    Ok(directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_folder_creation_is_confined_to_home_and_can_be_retried() {
        let fixture = bruhs_os::temp::tempdir().unwrap();
        let home = fixture.path().join("home");
        fs::create_dir(&home).unwrap();
        let project = home.join("work/new-project");
        let created = create_project_folder(&project, &home).unwrap();
        assert_eq!(created, fs::canonicalize(&project).unwrap());
        assert_eq!(create_project_folder(&project, &home).unwrap(), created);
        let outside = fixture.path().join("outside/project");
        assert_eq!(
            create_project_folder(&outside, &home).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(!outside.exists());
    }
}
