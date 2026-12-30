use super::super::{
    AtomicCommitHandle, AtomicCommitIdentifier, AtomicCommitStatus, AtomicMetadataPolicy, PreparedAtomicWrite,
    WorkspaceFile, io_error,
};
#[cfg(windows)]
use crate::permissions::windows_file_access;
use crate::{
    CommitCompletion, FilesystemError, allocate_monotonic_identifier,
    permissions::restrict_capability_file_to_current_user,
};
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::OpenOptions;
use cap_std::fs::OpenOptionsExt;
use std::{
    ffi::OsString,
    io::{ErrorKind, Write},
    process,
    sync::{Arc, atomic::AtomicU64},
};
use tokio::task::spawn_blocking;

static NEXT_ATOMIC_COMMIT_IDENTIFIER: AtomicU64 = AtomicU64::new(1);

impl WorkspaceFile {
    pub async fn write_atomically(
        &self,
        contents: Vec<u8>,
        metadata_policy: AtomicMetadataPolicy,
    ) -> Result<AtomicCommitStatus, FilesystemError> {
        Ok(self
            .prepare_atomic_write(contents, metadata_policy)
            .await?
            .start_commit()?
            .wait()
            .await)
    }

    pub async fn prepare_atomic_write(
        &self,
        contents: Vec<u8>,
        metadata_policy: AtomicMetadataPolicy,
    ) -> Result<PreparedAtomicWrite, FilesystemError> {
        let this = self.clone();

        spawn_blocking(move || this.prepare_atomic_write_blocking(contents, metadata_policy))
            .await
            .map_err(|source| self.operation_task_failed(source))?
    }

    fn prepare_atomic_write_blocking(
        &self,
        contents: Vec<u8>,
        metadata_policy: AtomicMetadataPolicy,
    ) -> Result<PreparedAtomicWrite, FilesystemError> {
        if metadata_policy == AtomicMetadataPolicy::RequirePreserved {
            return Err(FilesystemError::AtomicMetadataPolicyUnsupported {
                path: self.owned_relative_path(),
            });
        }

        let (parent, destination_name) = self.open_parent()?;

        if let Ok(metadata) = parent.symlink_metadata(&destination_name)
            && metadata.file_type().is_symlink()
        {
            return Err(FilesystemError::SymbolicLinkNotAllowed {
                path: self.owned_relative_path(),
            });
        }

        let mut options = OpenOptions::new();

        options.write(true).create_new(true).follow(FollowSymlinks::No);

        #[cfg(unix)]
        options.mode(0o600);

        #[cfg(windows)]
        options
            .access_mode(
                windows_file_access::FILE_GENERIC_WRITE
                    | windows_file_access::FILE_READ_ATTRIBUTES
                    | windows_file_access::READ_CONTROL
                    | windows_file_access::WRITE_DAC,
            )
            .share_mode(windows_file_access::FILE_SHARE_NONE);

        let (temporary_name, temporary_file) = loop {
            let identifier = next_atomic_commit_identifier()?.0;
            let temporary_name = OsString::from(format!(".ollatom-atomic-{}-{identifier}.tmp", process::id()));

            match parent.open_with(&temporary_name, &options) {
                Ok(file) => break (temporary_name, file),
                Err(source) if source.kind() == ErrorKind::AlreadyExists => continue,
                Err(source) => return Err(io_error(&self.relative_path.0, source)),
            }
        };

        let prepared = PreparedAtomicWrite {
            parent_directory: Arc::new(parent),
            destination_name,
            temporary_name,
            destination_path: self.owned_relative_path(),
        };
        let mut temporary_file = temporary_file;

        restrict_capability_file_to_current_user(&mut temporary_file)
            .map_err(|source| io_error(&self.relative_path.0, source))?;

        temporary_file
            .write_all(&contents)
            .and_then(|()| temporary_file.sync_all())
            .map_err(|source| io_error(&self.relative_path.0, source))?;

        if metadata_policy == AtomicMetadataPolicy::PreserveSupported
            && let Ok(metadata) = prepared.parent_directory.symlink_metadata(&prepared.destination_name)
        {
            temporary_file
                .set_permissions(metadata.permissions())
                .and_then(|()| temporary_file.sync_all())
                .map_err(|source| io_error(&self.relative_path.0, source))?;
        }

        Ok(prepared)
    }
}

impl PreparedAtomicWrite {
    pub fn start_commit(mut self) -> Result<AtomicCommitHandle, FilesystemError> {
        let operation_identifier = next_atomic_commit_identifier()?;
        let (completion_sender, completion) = CommitCompletion::channel("atomic commit task disconnected");

        spawn_blocking(move || {
            let status =
                match self
                    .parent_directory
                    .rename(&self.temporary_name, &self.parent_directory, &self.destination_name)
                {
                    Ok(()) => {
                        self.temporary_name.clear();

                        match self.parent_directory.open(".").and_then(|file| file.sync_all()) {
                            Ok(()) => AtomicCommitStatus::Succeeded,
                            Err(source) => AtomicCommitStatus::Failed(source.to_string()),
                        }
                    }
                    Err(source) => AtomicCommitStatus::Failed(io_error(&self.destination_path, source).to_string()),
                };

            completion_sender.send_replace(status);
        });

        Ok(AtomicCommitHandle {
            operation_identifier,
            completion,
        })
    }
}

impl Drop for PreparedAtomicWrite {
    fn drop(&mut self) {
        if !self.temporary_name.is_empty() {
            let _ = self.parent_directory.remove_file(&self.temporary_name);
        }
    }
}

impl AtomicCommitHandle {
    pub fn operation_identifier(&self) -> AtomicCommitIdentifier {
        self.operation_identifier
    }

    pub fn status(&self) -> AtomicCommitStatus {
        self.completion.status()
    }

    pub async fn wait(self) -> AtomicCommitStatus {
        self.completion.wait().await
    }
}

fn next_atomic_commit_identifier() -> Result<AtomicCommitIdentifier, FilesystemError> {
    allocate_monotonic_identifier(&NEXT_ATOMIC_COMMIT_IDENTIFIER)
        .map(AtomicCommitIdentifier)
        .ok_or(FilesystemError::AtomicCommitIdentifierExhausted)
}
