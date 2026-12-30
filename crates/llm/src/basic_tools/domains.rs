use crate::LlmError;
use std::{
    array::IntoIter as ArrayIntoIter,
    iter::Flatten,
    ops::{BitOr, BitOrAssign},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FilesystemBasicTool {
    ListFiles,
    ReadFile,
    WriteFile,
    EditFile,
    SearchFiles,
    CreateDirectory,
    RenamePath,
    DeletePath,
}

impl FilesystemBasicTool {
    pub const ALL: [Self; 8] = [
        Self::ListFiles,
        Self::ReadFile,
        Self::WriteFile,
        Self::EditFile,
        Self::SearchFiles,
        Self::CreateDirectory,
        Self::RenamePath,
        Self::DeletePath,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ListFiles => "list_files",
            Self::ReadFile => "read_file",
            Self::WriteFile => "write_file",
            Self::EditFile => "edit_file",
            Self::SearchFiles => "search_files",
            Self::CreateDirectory => "create_directory",
            Self::RenamePath => "rename_path",
            Self::DeletePath => "delete_path",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandBasicTool {
    ExecuteCommand,
    StartBackgroundCommand,
    StopBackgroundCommand,
    ReadBackgroundCommandOutput,
    InspectLocalUrl,
}

impl CommandBasicTool {
    pub const ALL: [Self; 5] = [
        Self::ExecuteCommand,
        Self::StartBackgroundCommand,
        Self::StopBackgroundCommand,
        Self::ReadBackgroundCommandOutput,
        Self::InspectLocalUrl,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExecuteCommand => "execute_command",
            Self::StartBackgroundCommand => "start_background_command",
            Self::StopBackgroundCommand => "stop_background_command",
            Self::ReadBackgroundCommandOutput => "read_background_command_output",
            Self::InspectLocalUrl => "inspect_local_url",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WebBasicTool {
    WebSearch,
}

impl WebBasicTool {
    pub const ALL: [Self; 1] = [Self::WebSearch];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WebSearch => "web_search",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BasicTool {
    Filesystem(FilesystemBasicTool),
    Command(CommandBasicTool),
    Web(WebBasicTool),
}

impl BasicTool {
    pub const ALL: [Self; 14] = [
        Self::Filesystem(FilesystemBasicTool::ListFiles),
        Self::Filesystem(FilesystemBasicTool::ReadFile),
        Self::Filesystem(FilesystemBasicTool::WriteFile),
        Self::Filesystem(FilesystemBasicTool::EditFile),
        Self::Filesystem(FilesystemBasicTool::SearchFiles),
        Self::Filesystem(FilesystemBasicTool::CreateDirectory),
        Self::Filesystem(FilesystemBasicTool::RenamePath),
        Self::Filesystem(FilesystemBasicTool::DeletePath),
        Self::Command(CommandBasicTool::ExecuteCommand),
        Self::Command(CommandBasicTool::StartBackgroundCommand),
        Self::Command(CommandBasicTool::StopBackgroundCommand),
        Self::Command(CommandBasicTool::ReadBackgroundCommandOutput),
        Self::Command(CommandBasicTool::InspectLocalUrl),
        Self::Web(WebBasicTool::WebSearch),
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Filesystem(tool) => tool.as_str(),
            Self::Command(tool) => tool.as_str(),
            Self::Web(tool) => tool.as_str(),
        }
    }

    pub const fn domain(self) -> BasicToolDomains {
        match self {
            Self::Filesystem(_) => BasicToolDomains::FILESYSTEM,
            Self::Command(_) => BasicToolDomains::COMMAND,
            Self::Web(_) => BasicToolDomains::WEB,
        }
    }
}

impl TryFrom<&str> for BasicTool {
    type Error = LlmError;

    fn try_from(name: &str) -> Result<Self, Self::Error> {
        Self::ALL
            .into_iter()
            .find(|tool| tool.as_str() == name)
            .ok_or_else(|| LlmError::InvalidRequest(format!("unknown basic tool: {name}")))
    }
}

impl From<BasicTool> for String {
    fn from(tool: BasicTool) -> Self {
        tool.as_str().into()
    }
}

macro_rules! domain_conversion {
    ($domain:ty, $variant:ident) => {
        impl From<$domain> for BasicTool {
            fn from(tool: $domain) -> Self {
                Self::$variant(tool)
            }
        }
        impl From<$domain> for String {
            fn from(tool: $domain) -> Self {
                tool.as_str().into()
            }
        }
    };
}

domain_conversion!(FilesystemBasicTool, Filesystem);
domain_conversion!(CommandBasicTool, Command);
domain_conversion!(WebBasicTool, Web);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BasicToolDomains(u8);

impl BasicToolDomains {
    pub const NONE: Self = Self(0);
    pub const FILESYSTEM: Self = Self(1);
    pub const COMMAND: Self = Self(2);
    pub const WEB: Self = Self(4);
    pub const LOCAL: Self = Self(Self::FILESYSTEM.0 | Self::COMMAND.0);
    pub const ALL: Self = Self(Self::LOCAL.0 | Self::WEB.0);

    pub const fn contains(self, domain: Self) -> bool {
        (self.0 & domain.0) == domain.0
    }
}

impl BitOr for BasicToolDomains {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for BasicToolDomains {
    fn bitor_assign(&mut self, other: Self) {
        *self = *self | other;
    }
}

impl IntoIterator for BasicToolDomains {
    type Item = BasicTool;
    type IntoIter = Flatten<ArrayIntoIter<Option<BasicTool>, 14>>;

    fn into_iter(self) -> Self::IntoIter {
        BasicTool::ALL
            .map(|tool| self.contains(tool.domain()).then_some(tool))
            .into_iter()
            .flatten()
    }
}
