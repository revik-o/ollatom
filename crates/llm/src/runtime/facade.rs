use super::LlmRuntime;
use crate::{IntoProviderId, LlmError, MissingUserMessage, RequestBuilder};
use std::sync::{Arc, OnceLock};

static GLOBAL_RUNTIME: OnceLock<LlmRuntime> = OnceLock::new();

pub struct Llm;

impl Llm {
    pub fn install_global(runtime: impl Into<Arc<LlmRuntime>>) -> Result<(), LlmError> {
        GLOBAL_RUNTIME
            .set(runtime.into().as_ref().clone())
            .map_err(|_| LlmError::GlobalRuntimeAlreadyInstalled)
    }

    pub fn init<P: IntoProviderId>(provider: P) -> RequestBuilder<MissingUserMessage> {
        RequestBuilder::new(GLOBAL_RUNTIME.get().cloned(), provider)
    }
}
