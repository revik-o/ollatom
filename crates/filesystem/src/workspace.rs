use crate::CommitCompletion;
use crate::FilesystemError;
use cap_fs_ext::DirExt;
use cap_std::ambient_authority;
use cap_std::fs::Dir;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs::canonicalize;
use std::io::Error;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::io::ErrorKind;

mod file;

pub use crate::FilesystemIdentity as DirectoryIdentity;

#[derive(Clone, Debug)]
pub struct WorkspaceDirectory {
    directory: Arc<Dir>,
    canonical_directory_path: Arc<PathBuf>,
    filesystem_identity: DirectoryIdentity,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceRelativePath(PathBuf);

#[derive(Clone, Debug)]
pub struct WorkspaceFile {
    workspace_directory: WorkspaceDirectory,
    relative_path: WorkspaceRelativePath,
}

#[derive(Clone)]
pub enum WorkspaceCapability {
    Directory(WorkspaceDirectory),
    File(WorkspaceFile),
    Rename {
        source: WorkspaceFile,
        destination: WorkspaceFile,
    },
}

impl std::fmt::Debug for WorkspaceCapability {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Directory(_) => "WorkspaceCapability::Directory(..)",
            Self::File(_) => "WorkspaceCapability::File(..)",
            Self::Rename { .. } => "WorkspaceCapability::Rename { .. }",
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AtomicMetadataPolicy {
    ContentOnly,
    PreserveSupported,
    RequirePreserved,
}

pub struct PreparedAtomicWrite {
    parent_directory: Arc<Dir>,
    destination_name: OsString,
    temporary_name: OsString,
    destination_path: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct AtomicCommitIdentifier(u64);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AtomicCommitStatus {
    Pending,
    Succeeded,
    Failed(String),
}

pub struct AtomicCommitHandle {
    operation_identifier: AtomicCommitIdentifier,
    completion: CommitCompletion,
}

impl WorkspaceDirectory {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, FilesystemError> {
        let requested_path = path.as_ref().to_owned();

        tokio::task::spawn_blocking(move || Self::open_blocking(requested_path))
            .await
            .map_err(|source| FilesystemError::throw_filesystem_operation_task_failed(path.as_ref(), source))?
    }

    pub fn open_blocking(path: impl AsRef<Path>) -> Result<Self, FilesystemError> {
        let requested_path = path.as_ref();
        let canonical_directory_path =
            canonicalize(requested_path).map_err(|source| io_error(requested_path, source))?;

        let directory = Dir::open_ambient_dir(&canonical_directory_path, ambient_authority())
            .map_err(|source| io_error(&canonical_directory_path, source))?;

        let dir_metadata = directory
            .dir_metadata()
            .map_err(|source| io_error(&canonical_directory_path, source))?;

        if !dir_metadata.is_dir() {
            return Err(FilesystemError::NotRegularFile {
                path: canonical_directory_path,
            });
        }

        let filesystem_identity = DirectoryIdentity::from_metadata(&canonical_directory_path, &dir_metadata)?;

        Ok(Self {
            directory: Arc::new(directory),
            canonical_directory_path: Arc::new(canonical_directory_path),
            filesystem_identity,
        })
    }

    pub fn canonical_directory_path(&self) -> &Path {
        self.canonical_directory_path.as_path()
    }

    pub fn filesystem_identity(&self) -> &DirectoryIdentity {
        &self.filesystem_identity
    }

    pub fn visit_regular_files(
        &self,
        should_stop: impl Fn() -> bool,
        skip_directory: impl Fn(&std::ffi::OsStr) -> bool,
        visit_file: impl FnMut(&Path) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        self.walk_regular_files(usize::MAX, false, should_stop, skip_directory, visit_file)?;
        Ok(())
    }

    pub(crate) fn walk_regular_files(
        &self,
        mut remaining: usize,
        skip_unreadable: bool,
        should_stop: impl Fn() -> bool,
        skip_directory: impl Fn(&std::ffi::OsStr) -> bool,
        mut visit_file: impl FnMut(&Path) -> std::io::Result<()>,
    ) -> std::io::Result<bool> {
        let is_skippable = |error: &Error| {
            if !skip_unreadable {
                return false;
            }

            if matches!(
                error.kind(),
                ErrorKind::PermissionDenied | ErrorKind::NotFound | ErrorKind::NotADirectory
            ) {
                return true;
            }
            
            #[cfg(unix)]
            if error.raw_os_error() == Some(nix::libc::ELOOP) {
                return true;
            }
            
            false
        };

        let mut pending = VecDeque::from([PathBuf::new()]);

        while let Some(relative_directory) = pending.pop_front() {
            if should_stop() {
                return Err(Error::from(ErrorKind::Interrupted));
            }

            let directory = if relative_directory.as_os_str().is_empty() {
                self.directory.try_clone()?
            } else {
                match self.open_subdirectory_nofollow(&relative_directory) {
                    Ok(child) => child,
                    Err(error) if is_skippable(&error) => continue,
                    Err(error) => return Err(error),
                }
            };

            let entries = match directory.entries() {
                Ok(entries) => entries,
                Err(error) if !relative_directory.as_os_str().is_empty() && is_skippable(&error) => {
                    continue;
                }
                Err(error) => return Err(error),
            };

            let mut children = Vec::new();
            
            for entry in entries {
                if should_stop() {
                    return Err(Error::from(ErrorKind::Interrupted));
                }
                
                let Some(next_remaining) = remaining.checked_sub(1) else {
                    return Ok(true);
                };
                
                remaining = next_remaining;
                
                let (name, kind) = match entry.and_then(|entry| Ok((entry.file_name(), entry.file_type()?))) {
                    Ok(entry) => entry,
                    Err(error) if is_skippable(&error) => continue,
                    Err(error) => return Err(error),
                };

                if kind.is_dir() && !skip_directory(&name) {
                    children.push(relative_directory.join(name));
                } else if kind.is_file() {
                    visit_file(&relative_directory.join(name))?;
                }
            }

            children.sort_unstable();
            pending.extend(children);
        }

        Ok(false)
    }

    fn open_subdirectory_nofollow(&self, relative_directory: &Path) -> std::io::Result<Dir> {
        let mut current = self.directory.try_clone()?;

        for component in relative_directory.components() {
            let Component::Normal(segment) = component else {
                return Err(Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "subdirectory path must contain only normal components",
                ));
            };
        
            current = current.open_dir_nofollow(segment)?;
        }
        
        Ok(current)
    }

    pub fn file(&self, path: impl AsRef<Path>) -> Result<WorkspaceFile, FilesystemError> {
        Ok(WorkspaceFile {
            workspace_directory: self.clone(),
            relative_path: WorkspaceRelativePath::new(path)?,
        })
    }
}

impl WorkspaceRelativePath {
    pub fn new(path: impl AsRef<Path>) -> Result<Self, FilesystemError> {
        let path = path.as_ref();
        let valid = !path.as_os_str().is_empty()
            && !path.is_absolute()
            && path
                .components()
                .all(|component| matches!(component, Component::Normal(_)));

        if !valid {
            return Err(FilesystemError::InvalidWorkspaceRelativePath { path: path.to_owned() });
        }

        Ok(Self(path.to_owned()))
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

fn map_open_error(path: &Path, source: Error) -> FilesystemError {
    #[cfg(unix)]
    if source.raw_os_error() == Some(nix::libc::ELOOP) {
        return FilesystemError::SymbolicLinkNotAllowed { path: path.to_owned() };
    }

    io_error(path, source)
}

pub(crate) fn io_error(path: impl Into<PathBuf>, source: Error) -> FilesystemError {
    FilesystemError::from_input_output_operation(path, source)
}
